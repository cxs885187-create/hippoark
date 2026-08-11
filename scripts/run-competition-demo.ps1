param(
    [string]$Bind = '127.0.0.1:3210',
    [string]$DataDir,
    [switch]$NoBrowser
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Get-RepositoryRootFromScript {
    $candidate = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
    if (Test-Path -LiteralPath (Join-Path $candidate 'Cargo.toml') -PathType Leaf) {
        return $candidate
    }

    $gitRoot = git rev-parse --show-toplevel 2>$null
    if ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace($gitRoot)) {
        return (Resolve-Path $gitRoot.Trim()).Path
    }

    return $candidate
}

function Resolve-Cargo {
    if (-not [string]::IsNullOrWhiteSpace($env:HIPPO_CARGO)) {
        if (Test-Path -LiteralPath $env:HIPPO_CARGO -PathType Leaf) {
            return (Resolve-Path -LiteralPath $env:HIPPO_CARGO).Path
        }

        throw "HIPPO_CARGO was not found: $($env:HIPPO_CARGO)"
    }

    $cargo = Get-Command cargo.exe -ErrorAction SilentlyContinue
    if ($cargo) {
        return $cargo.Source
    }

    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if ($cargo) {
        return $cargo.Source
    }

    foreach ($fallbackPath in @(
        (Join-Path $env:USERPROFILE '.rustup\toolchains\1.88.0-x86_64-pc-windows-msvc\bin\cargo.exe'),
        (Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe')
    )) {
        if (Test-Path -LiteralPath $fallbackPath -PathType Leaf) {
            return (Resolve-Path -LiteralPath $fallbackPath).Path
        }
    }

    throw 'Unable to find cargo. Set HIPPO_CARGO or run a packaged release with hippo-field-server.exe.'
}

function Resolve-FieldServerCommand {
    param([Parameter(Mandatory = $true)][string]$RepositoryRoot)

    $packagedServer = Join-Path (Resolve-Path (Join-Path $PSScriptRoot '..')).Path 'hippo-field-server.exe'
    if (Test-Path -LiteralPath $packagedServer -PathType Leaf) {
        return @{
            Executable = $packagedServer
            Arguments = @()
            FieldWebDir = Join-Path (Resolve-Path (Join-Path $PSScriptRoot '..')).Path 'field-web'
        }
    }

    $builtServer = Join-Path $RepositoryRoot 'target\release\hippo-field-server.exe'
    if (Test-Path -LiteralPath $builtServer -PathType Leaf) {
        return @{
            Executable = $builtServer
            Arguments = @()
            FieldWebDir = Join-Path $RepositoryRoot 'apps\field-web\out'
        }
    }

    $cargo = Resolve-Cargo
    return @{
        Executable = $cargo
        Arguments = @('run', '-p', 'hippo-field-server', '--')
        FieldWebDir = Join-Path $RepositoryRoot 'apps\field-web\out'
    }
}

function Set-OpenSslPerlFallback {
    if (-not [string]::IsNullOrWhiteSpace($env:OPENSSL_SRC_PERL)) {
        return
    }

    $candidate = Join-Path $env:USERPROFILE '.cache\hippoark-tools\strawberry-perl-5.42.2.1-64bit-portable\perl\bin\perl.exe'
    if (Test-Path -LiteralPath $candidate -PathType Leaf) {
        $env:OPENSSL_SRC_PERL = (Resolve-Path -LiteralPath $candidate).Path
    }
}

function Write-DemoReport {
    param(
        [Parameter(Mandatory = $true)][string]$ReportPath,
        [Parameter(Mandatory = $true)][string]$FixturePath,
        [Parameter(Mandatory = $true)][string]$DataDirectory,
        [Parameter(Mandatory = $true)][string]$StartedAtUtc,
        [Parameter(Mandatory = $true)][string]$EndedAtUtc
    )

    $report = [ordered]@{
        mode = 'synthetic-demo'
        fixture = $FixturePath
        data_dir = $DataDirectory
        started_at_utc = $StartedAtUtc
        ended_at_utc = $EndedAtUtc
        cloud_database = 'disabled'
        real_elder_data = 'not_loaded'
        note = 'Competition demo uses fixtures/synthetic/demo-session.json only.'
    }

    [System.IO.File]::WriteAllText($ReportPath, ($report | ConvertTo-Json -Depth 6), (New-Object System.Text.UTF8Encoding($false)))
}

$repositoryRoot = Get-RepositoryRootFromScript
$fixturePath = Join-Path $repositoryRoot 'fixtures\synthetic\demo-session.json'
if (-not (Test-Path -LiteralPath $fixturePath -PathType Leaf)) {
    $packagedFixture = Join-Path (Resolve-Path (Join-Path $PSScriptRoot '..')).Path 'fixtures\synthetic\demo-session.json'
    if (Test-Path -LiteralPath $packagedFixture -PathType Leaf) {
        $fixturePath = $packagedFixture
    }
    else {
        throw 'Synthetic competition fixture is missing: fixtures/synthetic/demo-session.json'
    }
}

$resolvedDataDir = if ([string]::IsNullOrWhiteSpace($DataDir)) {
    Join-Path ([System.IO.Path]::GetTempPath()) ("hippoark-competition-demo-" + [Guid]::NewGuid().ToString('N'))
}
else {
    $DataDir
}
New-Item -ItemType Directory -Path $resolvedDataDir -Force | Out-Null
$reportDirectory = Join-Path $resolvedDataDir 'demo-report'
New-Item -ItemType Directory -Path $reportDirectory -Force | Out-Null

$server = Resolve-FieldServerCommand -RepositoryRoot $repositoryRoot
Set-OpenSslPerlFallback
if (-not (Test-Path -LiteralPath $server.FieldWebDir -PathType Container)) {
    throw "Field Web static output is missing: $($server.FieldWebDir). Run scripts/build-release.ps1 or npm --prefix apps/field-web run build first."
}

$previousEnvironment = @{
    HIPPO_FIELD_MODE = $env:HIPPO_FIELD_MODE
    HIPPO_FIELD_BIND = $env:HIPPO_FIELD_BIND
    HIPPO_FIELD_DATA_DIR = $env:HIPPO_FIELD_DATA_DIR
    HIPPO_FIELD_WEB_DIR = $env:HIPPO_FIELD_WEB_DIR
    DATABASE_URL = $env:DATABASE_URL
    HIPPO_CLOUD_DATABASE_URL = $env:HIPPO_CLOUD_DATABASE_URL
}

$startedAtUtc = [DateTime]::UtcNow.ToString('o')
try {
    $env:HIPPO_FIELD_MODE = 'synthetic-demo'
    $env:HIPPO_FIELD_BIND = $Bind
    $env:HIPPO_FIELD_DATA_DIR = (Resolve-Path -LiteralPath $resolvedDataDir).Path
    $env:HIPPO_FIELD_WEB_DIR = (Resolve-Path -LiteralPath $server.FieldWebDir).Path
    Remove-Item Env:DATABASE_URL -ErrorAction SilentlyContinue
    Remove-Item Env:HIPPO_CLOUD_DATABASE_URL -ErrorAction SilentlyContinue

    $url = "http://$Bind/login"
    Write-Host "Starting HippoArk competition demo at $url"
    Write-Host "Synthetic fixture: $fixturePath"
    Write-Host "Demo data directory: $resolvedDataDir"
    Write-Host 'Press Ctrl+C in this terminal to stop the demo.'

    if (-not $NoBrowser) {
        Start-Process $url | Out-Null
    }

    & $server.Executable @($server.Arguments)
}
finally {
    $endedAtUtc = [DateTime]::UtcNow.ToString('o')
    $reportPath = Join-Path $reportDirectory 'competition-demo-report.json'
    Write-DemoReport -ReportPath $reportPath -FixturePath (Resolve-Path -LiteralPath $fixturePath).Path -DataDirectory (Resolve-Path -LiteralPath $resolvedDataDir).Path -StartedAtUtc $startedAtUtc -EndedAtUtc $endedAtUtc

    foreach ($entry in $previousEnvironment.GetEnumerator()) {
        if ($null -eq $entry.Value) {
            Remove-Item "Env:$($entry.Key)" -ErrorAction SilentlyContinue
        }
        else {
            [Environment]::SetEnvironmentVariable($entry.Key, $entry.Value, 'Process')
        }
    }

    Write-Host "Demo audit report preserved at: $reportPath"
}
