param(
    [string]$DataDir = "",
    [string]$Bind = "127.0.0.1:3210",
    [string]$ResearcherId = "demo-researcher",
    [string]$ResearcherPassword = "hippoark-demo-local-only",
    [switch]$SkipWebBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Get-RepositoryRoot {
    $root = git rev-parse --show-toplevel
    if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($root)) {
        throw 'Unable to resolve repository root.'
    }
    return (Resolve-Path $root.Trim()).Path
}

function Resolve-CargoCommand {
    if ($env:HIPPO_CARGO -and (Test-Path -LiteralPath $env:HIPPO_CARGO)) {
        return (Resolve-Path -LiteralPath $env:HIPPO_CARGO).Path
    }

    $bundledCargo = Join-Path $env:USERPROFILE '.local\share\hippoark-rust\cargo\bin\cargo.exe'
    if (Test-Path -LiteralPath $bundledCargo) {
        return $bundledCargo
    }

    $rustupCargo = Join-Path $env:USERPROFILE '.rustup\toolchains\1.88.0-x86_64-pc-windows-msvc\bin\cargo.exe'
    if (Test-Path -LiteralPath $rustupCargo) {
        return $rustupCargo
    }

    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if ($cargo) {
        return $cargo.Source
    }

    throw 'Unable to find cargo. Set HIPPO_CARGO to the cargo executable.'
}

$repositoryRoot = Get-RepositoryRoot
$cargoCommand = Resolve-CargoCommand
$cargoBin = Split-Path -Parent $cargoCommand
$env:PATH = "$cargoBin;$env:PATH"

$vendoredPerl = Join-Path $env:USERPROFILE '.cache\hippoark-tools\strawberry-perl-5.42.2.1-64bit-portable\perl\bin\perl.exe'
if (-not $env:OPENSSL_SRC_PERL -and (Test-Path -LiteralPath $vendoredPerl)) {
    $env:OPENSSL_SRC_PERL = $vendoredPerl
}

if ([string]::IsNullOrWhiteSpace($DataDir)) {
    $DataDir = Join-Path $env:LOCALAPPDATA 'HippoArk\field-data-local-real-pilot'
}
$resolvedDataDir = [System.IO.Path]::GetFullPath($DataDir)
New-Item -ItemType Directory -Path $resolvedDataDir -Force | Out-Null

if (-not $SkipWebBuild) {
    & npm --prefix (Join-Path $repositoryRoot 'apps\field-web') run build
    if ($LASTEXITCODE -ne 0) {
        throw 'field-web build failed.'
    }
}

$env:HIPPO_FIELD_MODE = 'local-real-pilot'
$env:HIPPO_FIELD_BIND = $Bind
$env:HIPPO_FIELD_DATA_DIR = $resolvedDataDir
$env:HIPPO_RESEARCHER_ID = $ResearcherId
$env:HIPPO_RESEARCHER_PASSWORD = $ResearcherPassword
Remove-Item Env:DATABASE_URL -ErrorAction SilentlyContinue
Remove-Item Env:HIPPO_CLOUD_DATABASE_URL -ErrorAction SilentlyContinue

Write-Host "Starting HippoArk local real pilot"
Write-Host "URL: http://$Bind"
Write-Host "Data dir: $resolvedDataDir"
Write-Host "Researcher ID: $ResearcherId"
Write-Host "Password: $ResearcherPassword"

Push-Location $repositoryRoot
try {
    & $cargoCommand run -p hippo-field-server
}
finally {
    Pop-Location
}
