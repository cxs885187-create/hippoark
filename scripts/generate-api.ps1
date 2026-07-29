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

    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if ($cargo) {
        return $cargo.Source
    }

    throw 'Unable to find cargo. Set HIPPO_CARGO to the cargo executable.'
}

function Resolve-NpxCommand {
    if ($env:HIPPO_NPX -and (Get-Command $env:HIPPO_NPX -ErrorAction SilentlyContinue)) {
        return $env:HIPPO_NPX
    }

    $npx = Get-Command npx -ErrorAction SilentlyContinue
    if ($npx) {
        return $npx.Source
    }

    throw 'Unable to find npx. Install Node.js or set HIPPO_NPX.'
}

function Set-Utf8NoBomFile {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Content
    )

    $directory = Split-Path -Parent $Path
    New-Item -ItemType Directory -Path $directory -Force | Out-Null
    [System.IO.File]::WriteAllText($Path, $Content, (New-Object System.Text.UTF8Encoding($false)))
}

$repositoryRoot = Get-RepositoryRoot
$cargoCommand = Resolve-CargoCommand
$npxCommand = Resolve-NpxCommand

$openApiPath = Join-Path $repositoryRoot 'docs\api\field-v1.openapi.json'
$generatedTsPath = Join-Path $repositoryRoot 'apps\field-web\src\lib\generated\field-api.ts'
$generatedTsDirectory = Split-Path -Parent $generatedTsPath
New-Item -ItemType Directory -Path $generatedTsDirectory -Force | Out-Null

$vendoredPerl = Join-Path $env:USERPROFILE '.cache\hippoark-tools\strawberry-perl-5.42.2.1-64bit-portable\perl\bin\perl.exe'
if (-not $env:OPENSSL_SRC_PERL -and (Test-Path -LiteralPath $vendoredPerl)) {
    $env:OPENSSL_SRC_PERL = $vendoredPerl
}

Push-Location $repositoryRoot
try {
    $openApiJson = & $cargoCommand run --quiet -p hippo-field-server -- --print-openapi
    if ($LASTEXITCODE -ne 0) {
        throw 'OpenAPI export failed.'
    }
    Set-Utf8NoBomFile -Path $openApiPath -Content (($openApiJson -join "`n") + "`n")

    & $npxCommand --yes openapi-typescript@7.6.1 $openApiPath -o $generatedTsPath
    if ($LASTEXITCODE -ne 0) {
        throw 'openapi-typescript generation failed.'
    }
}
finally {
    Pop-Location
}
