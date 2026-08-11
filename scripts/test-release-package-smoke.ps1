param(
    [string]$PackageDirectory,
    [string]$Bind
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Resolve-ReleasePackageDirectory {
    param([string]$RequestedPackageDirectory)

    if (-not [string]::IsNullOrWhiteSpace($RequestedPackageDirectory)) {
        if (-not (Test-Path -LiteralPath $RequestedPackageDirectory -PathType Container)) {
            throw "Release package directory was not found: $RequestedPackageDirectory"
        }

        return (Resolve-Path -LiteralPath $RequestedPackageDirectory).Path
    }

    $scriptRoot = Split-Path -Parent $MyInvocation.ScriptName
    $repositoryRoot = (Resolve-Path (Join-Path $scriptRoot '..')).Path
    $distRoot = Join-Path $repositoryRoot 'dist'
    if (-not (Test-Path -LiteralPath $distRoot -PathType Container)) {
        throw 'Release dist directory was not found. Run scripts/build-release.ps1 first.'
    }

    $package = Get-ChildItem -LiteralPath $distRoot -Directory |
        Where-Object { $_.Name -like 'HippoArk-Field-Station-V*-win-x64' } |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if ($null -eq $package) {
        throw 'Release package directory was not found under dist.'
    }

    return $package.FullName
}

function Get-LocalBind {
    param([string]$RequestedBind)

    if (-not [string]::IsNullOrWhiteSpace($RequestedBind)) {
        return $RequestedBind
    }

    $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Parse('127.0.0.1'), 0)
    try {
        $listener.Start()
        return "127.0.0.1:$($listener.LocalEndpoint.Port)"
    }
    finally {
        $listener.Stop()
    }
}

$resolvedPackageDirectory = Resolve-ReleasePackageDirectory -RequestedPackageDirectory $PackageDirectory
$resolvedBind = Get-LocalBind -RequestedBind $Bind
$exe = Join-Path $resolvedPackageDirectory 'hippo-field-server.exe'
$fieldWeb = Join-Path $resolvedPackageDirectory 'field-web'
$dataDir = Join-Path $resolvedPackageDirectory 'release-smoke-data'

if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    throw "Missing release executable: $exe"
}
if (-not (Test-Path -LiteralPath $fieldWeb -PathType Container)) {
    throw "Missing packaged Field Web static directory: $fieldWeb"
}
New-Item -ItemType Directory -Path $dataDir -Force | Out-Null

$previousEnvironment = @{
    HIPPO_FIELD_MODE = $env:HIPPO_FIELD_MODE
    HIPPO_FIELD_BIND = $env:HIPPO_FIELD_BIND
    HIPPO_FIELD_DATA_DIR = $env:HIPPO_FIELD_DATA_DIR
    HIPPO_FIELD_WEB_DIR = $env:HIPPO_FIELD_WEB_DIR
    DATABASE_URL = $env:DATABASE_URL
    HIPPO_CLOUD_DATABASE_URL = $env:HIPPO_CLOUD_DATABASE_URL
}

$serverProcess = $null
try {
    $env:HIPPO_FIELD_MODE = 'synthetic-demo'
    $env:HIPPO_FIELD_BIND = $resolvedBind
    $env:HIPPO_FIELD_DATA_DIR = (Resolve-Path -LiteralPath $dataDir).Path
    $env:HIPPO_FIELD_WEB_DIR = (Resolve-Path -LiteralPath $fieldWeb).Path
    Remove-Item Env:DATABASE_URL -ErrorAction SilentlyContinue
    Remove-Item Env:HIPPO_CLOUD_DATABASE_URL -ErrorAction SilentlyContinue

    $serverProcess = Start-Process -FilePath $exe -WorkingDirectory $resolvedPackageDirectory -PassThru -WindowStyle Hidden
    $health = $null
    foreach ($attempt in 1..40) {
        if ($serverProcess.HasExited) {
            throw "Release server exited early with code $($serverProcess.ExitCode)."
        }

        try {
            $health = Invoke-WebRequest -UseBasicParsing -Uri "http://$resolvedBind/api/v1/health" -TimeoutSec 2
            if ($health.StatusCode -eq 200) {
                break
            }
        }
        catch {
            Start-Sleep -Milliseconds 500
        }
    }

    if ($null -eq $health -or $health.StatusCode -ne 200) {
        throw "Release server health check did not return 200 on http://$resolvedBind/api/v1/health."
    }

    $login = Invoke-WebRequest -UseBasicParsing -Uri "http://$resolvedBind/login" -TimeoutSec 5
    if ($login.StatusCode -ne 200 -or $login.Content -notmatch 'HippoArk|河马方舟|__next') {
        throw 'Packaged static login page did not load expected content.'
    }
}
finally {
    if ($serverProcess -and -not $serverProcess.HasExited) {
        Stop-Process -Id $serverProcess.Id -Force
        $serverProcess.WaitForExit(5000) | Out-Null
    }

    foreach ($entry in $previousEnvironment.GetEnumerator()) {
        if ($null -eq $entry.Value) {
            Remove-Item "Env:$($entry.Key)" -ErrorAction SilentlyContinue
        }
        else {
            [Environment]::SetEnvironmentVariable($entry.Key, $entry.Value, 'Process')
        }
    }
}

Write-Host "Release package smoke passed: $resolvedPackageDirectory"
Write-Host "Synthetic smoke data directory: $dataDir"
