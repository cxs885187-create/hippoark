param(
    [string]$OutputRoot = 'dist',
    [string]$RuntimeIdentifier = 'win-x64'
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

function Resolve-Tool {
    param(
        [Parameter(Mandatory = $true)][string]$EnvironmentVariable,
        [Parameter(Mandatory = $true)][string[]]$CommandNames
    )

    $configured = [Environment]::GetEnvironmentVariable($EnvironmentVariable)
    if (-not [string]::IsNullOrWhiteSpace($configured)) {
        if (Test-Path -LiteralPath $configured -PathType Leaf) {
            return (Resolve-Path -LiteralPath $configured).Path
        }

        $configuredCommand = Get-Command $configured -ErrorAction SilentlyContinue
        if ($configuredCommand) {
            return $configuredCommand.Source
        }

        throw "Configured tool $EnvironmentVariable was not found: $configured"
    }

    foreach ($commandName in $CommandNames) {
        $command = Get-Command $commandName -ErrorAction SilentlyContinue
        if ($command) {
            return $command.Source
        }
    }

    $fallbackPaths = switch ($EnvironmentVariable) {
        'HIPPO_CARGO' {
            @(
                (Join-Path $env:USERPROFILE '.rustup\toolchains\1.88.0-x86_64-pc-windows-msvc\bin\cargo.exe'),
                (Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe')
            )
        }
        'HIPPO_NPM' {
            @(
                'C:\Program Files\nodejs\npm.cmd',
                'C:\Program Files (x86)\nodejs\npm.cmd'
            )
        }
        default { @() }
    }

    foreach ($fallbackPath in $fallbackPaths) {
        if (Test-Path -LiteralPath $fallbackPath -PathType Leaf) {
            return (Resolve-Path -LiteralPath $fallbackPath).Path
        }
    }

    throw "Unable to find required tool. Set $EnvironmentVariable."
}

function Read-ProductVersion {
    param([Parameter(Mandatory = $true)][string]$ProductPath)

    $content = [System.IO.File]::ReadAllText($ProductPath, (New-Object System.Text.UTF8Encoding($false)))
    $match = [regex]::Match($content, '(?m)^\s*version\s*=\s*"(?<version>[^"]+)"\s*$')
    if (-not $match.Success) {
        throw 'Unable to read software version from product.toml.'
    }

    return $match.Groups['version'].Value
}

function Set-OpenSslPerlFallback {
    if (-not [string]::IsNullOrWhiteSpace($env:OPENSSL_SRC_PERL)) {
        return
    }

    $candidate = Join-Path $env:USERPROFILE '.cache\hippoark-tools\strawberry-perl-5.42.2.1-64bit-portable\perl\bin\perl.exe'
    if (Test-Path -LiteralPath $candidate -PathType Leaf) {
        $env:OPENSSL_SRC_PERL = (Resolve-Path -LiteralPath $candidate).Path
        Write-Host "Using vendored Perl for OpenSSL builds: $($env:OPENSSL_SRC_PERL)"
    }
}

function Add-CargoToolchainToPath {
    param([Parameter(Mandatory = $true)][string]$Cargo)

    $cargoDirectory = Split-Path -Parent $Cargo
    $rustcSibling = Join-Path $cargoDirectory 'rustc.exe'
    if (Test-Path -LiteralPath $rustcSibling -PathType Leaf) {
        $separator = [System.IO.Path]::PathSeparator
        $currentPath = if ($null -eq $env:PATH) { '' } else { $env:PATH }
        $pathEntries = @($currentPath -split [regex]::Escape([string]$separator))
        if ($pathEntries -notcontains $cargoDirectory) {
            $env:PATH = if ([string]::IsNullOrWhiteSpace($currentPath)) {
                $cargoDirectory
            }
            else {
                "$cargoDirectory$separator$currentPath"
            }
        }

        return
    }

    if (-not (Get-Command rustc -ErrorAction SilentlyContinue)) {
        throw "Unable to find rustc beside cargo or on PATH. Cargo: $Cargo"
    }
}

function Copy-RequiredItem {
    param(
        [Parameter(Mandatory = $true)][string]$Source,
        [Parameter(Mandatory = $true)][string]$Destination
    )

    if (-not (Test-Path -LiteralPath $Source)) {
        throw "Release source is missing: $Source"
    }

    New-Item -ItemType Directory -Path (Split-Path -Parent $Destination) -Force | Out-Null
    Copy-Item -LiteralPath $Source -Destination $Destination -Recurse -Force
}

function Write-Sha256Manifest {
    param([Parameter(Mandatory = $true)][string]$PackageDirectory)

    $manifestPath = Join-Path $PackageDirectory 'SHA256SUMS.txt'
    $packageRoot = (Resolve-Path -LiteralPath $PackageDirectory).Path
    $trimChars = [char[]]@([System.IO.Path]::DirectorySeparatorChar, [System.IO.Path]::AltDirectorySeparatorChar)
    $packageRootPrefix = $packageRoot.TrimEnd($trimChars) + [System.IO.Path]::DirectorySeparatorChar
    $lines = Get-ChildItem -LiteralPath $PackageDirectory -File -Recurse |
        Where-Object { $_.FullName -ne $manifestPath } |
        Sort-Object FullName |
        ForEach-Object {
            if (-not $_.FullName.StartsWith($packageRootPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
                throw "Manifest entry is outside the package directory: $($_.FullName)"
            }

            $relative = $_.FullName.Substring($packageRootPrefix.Length).Replace('\', '/')
            $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $_.FullName).Hash.ToLowerInvariant()
            "$hash  $relative"
        }

    [System.IO.File]::WriteAllText($manifestPath, (($lines -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding($false)))
}

$repositoryRoot = Get-RepositoryRoot
$cargo = Resolve-Tool -EnvironmentVariable 'HIPPO_CARGO' -CommandNames @('cargo.exe', 'cargo')
$npm = Resolve-Tool -EnvironmentVariable 'HIPPO_NPM' -CommandNames @('npm.cmd', 'npm')
Add-CargoToolchainToPath -Cargo $cargo
Set-OpenSslPerlFallback
$version = Read-ProductVersion -ProductPath (Join-Path $repositoryRoot 'product.toml')
$packageName = "HippoArk-Field-Station-V$version-$RuntimeIdentifier"
$outputDirectory = Join-Path $repositoryRoot $OutputRoot
$packageDirectory = Join-Path $outputDirectory $packageName
$zipPath = Join-Path $outputDirectory "$packageName.zip"

Push-Location $repositoryRoot
try {
    & $npm --prefix apps/field-web run build
    if ($LASTEXITCODE -ne 0) {
        throw 'Field Web static build failed.'
    }

    & $cargo build --release -p hippo-field-server
    if ($LASTEXITCODE -ne 0) {
        throw 'Field Server release build failed.'
    }

    if (Test-Path -LiteralPath $packageDirectory) {
        Remove-Item -LiteralPath $packageDirectory -Recurse -Force
    }
    if (Test-Path -LiteralPath $zipPath) {
        Remove-Item -LiteralPath $zipPath -Force
    }

    New-Item -ItemType Directory -Path $packageDirectory -Force | Out-Null

    Copy-RequiredItem -Source (Join-Path $repositoryRoot 'target\release\hippo-field-server.exe') -Destination (Join-Path $packageDirectory 'hippo-field-server.exe')
    Copy-RequiredItem -Source (Join-Path $repositoryRoot 'apps\field-web\out') -Destination (Join-Path $packageDirectory 'field-web')
    Copy-RequiredItem -Source (Join-Path $repositoryRoot 'product.toml') -Destination (Join-Path $packageDirectory 'product.toml')
    Copy-RequiredItem -Source (Join-Path $repositoryRoot 'THIRD_PARTY_NOTICES.md') -Destination (Join-Path $packageDirectory 'THIRD_PARTY_NOTICES.md')
    Copy-RequiredItem -Source (Join-Path $repositoryRoot 'fixtures\synthetic\demo-session.json') -Destination (Join-Path $packageDirectory 'fixtures\synthetic\demo-session.json')
    Copy-RequiredItem -Source (Join-Path $repositoryRoot 'scripts\run-competition-demo.ps1') -Destination (Join-Path $packageDirectory 'scripts\run-competition-demo.ps1')

    if (Test-Path -LiteralPath (Join-Path $repositoryRoot 'docs\operations')) {
        Copy-RequiredItem -Source (Join-Path $repositoryRoot 'docs\operations') -Destination (Join-Path $packageDirectory 'docs\operations')
    }
    if (Test-Path -LiteralPath (Join-Path $repositoryRoot 'docs\migration')) {
        Copy-RequiredItem -Source (Join-Path $repositoryRoot 'docs\migration') -Destination (Join-Path $packageDirectory 'docs\migration')
    }
    if (Test-Path -LiteralPath (Join-Path $repositoryRoot 'docs\soft-copyright\source-boundary.md')) {
        Copy-RequiredItem -Source (Join-Path $repositoryRoot 'docs\soft-copyright\source-boundary.md') -Destination (Join-Path $packageDirectory 'docs\soft-copyright\source-boundary.md')
    }

    Write-Sha256Manifest -PackageDirectory $packageDirectory
    Compress-Archive -LiteralPath $packageDirectory -DestinationPath $zipPath -Force
}
finally {
    Pop-Location
}

Write-Host "Release package created: $zipPath"
