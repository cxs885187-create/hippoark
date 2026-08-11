param(
    [switch]$SkipPlaywright,
    [switch]$SkipShowcase,
    [switch]$OpenApiDriftCheck,
    [string]$PlaywrightExecutablePath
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
        'HIPPO_RUSTFMT' {
            @(
                (Join-Path $env:USERPROFILE '.rustup\toolchains\1.88.0-x86_64-pc-windows-msvc\bin\rustfmt.exe'),
                (Join-Path $env:USERPROFILE '.cargo\bin\rustfmt.exe')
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

function Invoke-Step {
    param(
        [Parameter(Mandatory = $true)][string]$Name,
        [Parameter(Mandatory = $true)][scriptblock]$Command
    )

    Write-Host "==> $Name"
    & $Command
    if ($LASTEXITCODE -ne 0) {
        throw "Step failed: $Name"
    }
}

function Set-OpenSslPerlFallback {
    if (-not [string]::IsNullOrWhiteSpace($env:OPENSSL_SRC_PERL)) {
        return
    }

    $candidates = @(
        (Join-Path $env:USERPROFILE '.cache\hippoark-tools\strawberry-perl-5.42.2.1-64bit-portable\perl\bin\perl.exe')
    )
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            $env:OPENSSL_SRC_PERL = (Resolve-Path -LiteralPath $candidate).Path
            Write-Host "Using vendored Perl for OpenSSL builds: $($env:OPENSSL_SRC_PERL)"
            return
        }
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

function Find-InstalledBrowser {
    param([string]$RequestedPath)

    if (-not [string]::IsNullOrWhiteSpace($RequestedPath)) {
        if (Test-Path -LiteralPath $RequestedPath -PathType Leaf) {
            return (Resolve-Path -LiteralPath $RequestedPath).Path
        }

        throw "Playwright executable path was not found: $RequestedPath"
    }

    if (-not [string]::IsNullOrWhiteSpace($env:HIPPO_PLAYWRIGHT_EXECUTABLE_PATH)) {
        if (Test-Path -LiteralPath $env:HIPPO_PLAYWRIGHT_EXECUTABLE_PATH -PathType Leaf) {
            return (Resolve-Path -LiteralPath $env:HIPPO_PLAYWRIGHT_EXECUTABLE_PATH).Path
        }

        throw "HIPPO_PLAYWRIGHT_EXECUTABLE_PATH was not found: $($env:HIPPO_PLAYWRIGHT_EXECUTABLE_PATH)"
    }

    if (-not [string]::IsNullOrWhiteSpace($env:PLAYWRIGHT_EXECUTABLE_PATH)) {
        return $env:PLAYWRIGHT_EXECUTABLE_PATH
    }

    $candidates = @(
        'C:\Program Files\Google\Chrome\Application\chrome.exe',
        'C:\Program Files (x86)\Google\Chrome\Application\chrome.exe',
        'C:\Program Files\Microsoft\Edge\Application\msedge.exe',
        'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
    )

    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return $candidate
        }
    }

    return $null
}

function Invoke-RustfmtCheck {
    param(
        [Parameter(Mandatory = $true)][string]$Cargo,
        [Parameter(Mandatory = $true)][string]$RepositoryRoot
    )

    $cargoCommands = (& $Cargo --list) -join "`n"
    if ($LASTEXITCODE -eq 0 -and $cargoCommands -match '(?m)^\s*fmt\s') {
        & $Cargo fmt --all --check
        return
    }

    $cargoSiblingRustfmt = Join-Path (Split-Path -Parent $Cargo) 'rustfmt.exe'
    $rustfmt = if (Test-Path -LiteralPath $cargoSiblingRustfmt -PathType Leaf) {
        $cargoSiblingRustfmt
    }
    else {
        Resolve-Tool -EnvironmentVariable 'HIPPO_RUSTFMT' -CommandNames @('rustfmt.exe', 'rustfmt')
    }
    $rustFiles = @(& git ls-files '*.rs')
    if ($LASTEXITCODE -ne 0 -or $rustFiles.Count -eq 0) {
        throw 'Unable to list Rust files for rustfmt check.'
    }

    & $rustfmt --edition 2024 --check @rustFiles
}

function Invoke-ClippyCheck {
    param([Parameter(Mandatory = $true)][string]$Cargo)

    $cargoCommands = (& $Cargo --list) -join "`n"
    if ($LASTEXITCODE -eq 0 -and $cargoCommands -match '(?m)^\s*clippy\s') {
        & $Cargo clippy --workspace --all-targets -- -D warnings
        return
    }

    $cargoClippy = Join-Path (Split-Path -Parent $Cargo) 'cargo-clippy.exe'
    if (Test-Path -LiteralPath $cargoClippy -PathType Leaf) {
        & $cargoClippy --workspace --all-targets -- -D warnings
        return
    }

    throw 'Unable to find cargo-clippy. Install the clippy component or set HIPPO_CARGO to a toolchain with clippy.'
}

function Assert-NoSensitiveTrackedArtifacts {
    param([Parameter(Mandatory = $true)][string]$RepositoryRoot)

    $allowedBinaryFixtures = @(
        'fixtures/synthetic/legacy-poc.db',
        'fixtures/synthetic/audio/legacy-turn-1.wav'
    )
    $tracked = @(& git ls-files)
    if ($LASTEXITCODE -ne 0) {
        throw 'Unable to list tracked files for sensitive artifact scan.'
    }

    $forbiddenBinaryFiles = @(
        $tracked |
            Where-Object { $_ -match '(?i)\.(db|sqlite|sqlite3|wav|mp3|m4a|flac)$' } |
            Where-Object { $allowedBinaryFixtures -notcontains ($_ -replace '\\', '/') }
    )
    if ($forbiddenBinaryFiles.Count -gt 0) {
        throw "Tracked raw database/audio artifact is not allowed:`n$($forbiddenBinaryFiles -join "`n")"
    }

    $textExtensions = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    foreach ($extension in @('.rs', '.ts', '.tsx', '.md', '.ps1', '.json', '.toml', '.yml', '.yaml', '.mjs', '.css', '.txt')) {
        [void]$textExtensions.Add($extension)
    }
    $secretPatterns = @(
        'sk-[A-Za-z0-9_-]{20,}',
        'AKIA[0-9A-Z]{16}',
        '-----BEGIN (?:RSA |OPENSSH |EC |DSA )?PRIVATE KEY-----'
    )
    $allowedSecretLikePlaceholders = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    foreach ($placeholder in @(
            'sk-your-actual-key-here',
            'sk-your-api-key-here',
            'sk-placeholder-api-key',
            'sk-example-api-key'
        )) {
        [void]$allowedSecretLikePlaceholders.Add($placeholder)
    }
    $utf8 = New-Object System.Text.UTF8Encoding($false)

    foreach ($relativePath in $tracked) {
        $extension = [System.IO.Path]::GetExtension($relativePath)
        if (-not $textExtensions.Contains($extension)) {
            continue
        }

        $fullPath = Join-Path $RepositoryRoot $relativePath
        if (-not (Test-Path -LiteralPath $fullPath -PathType Leaf)) {
            continue
        }

        $content = [System.IO.File]::ReadAllText($fullPath, $utf8)
        foreach ($pattern in $secretPatterns) {
            $matches = [regex]::Matches($content, $pattern)
            foreach ($match in $matches) {
                if ($allowedSecretLikePlaceholders.Contains($match.Value)) {
                    continue
                }

                throw "Potential secret-like token found in tracked file: $relativePath"
            }
        }
    }
}

$repositoryRoot = Get-RepositoryRoot
$cargo = Resolve-Tool -EnvironmentVariable 'HIPPO_CARGO' -CommandNames @('cargo.exe', 'cargo')
$npm = Resolve-Tool -EnvironmentVariable 'HIPPO_NPM' -CommandNames @('npm.cmd', 'npm')
Add-CargoToolchainToPath -Cargo $cargo
Set-OpenSslPerlFallback

Push-Location $repositoryRoot
try {
    Invoke-Step 'rustfmt check' { Invoke-RustfmtCheck -Cargo $cargo -RepositoryRoot $repositoryRoot }
    Invoke-Step 'cargo clippy --workspace --all-targets -- -D warnings' { Invoke-ClippyCheck -Cargo $cargo }
    Invoke-Step 'cargo test --workspace' { & $cargo test --workspace }

    if (-not $SkipShowcase -and (Test-Path -LiteralPath (Join-Path $repositoryRoot 'apps\showcase\package.json') -PathType Leaf)) {
        Invoke-Step 'showcase lint' { & $npm --prefix apps/showcase run lint }
        Invoke-Step 'showcase test' { & $npm --prefix apps/showcase test }
        Invoke-Step 'showcase build' { & $npm --prefix apps/showcase run build }
    }

    Invoke-Step 'field-web lint' { & $npm --prefix apps/field-web run lint }
    Invoke-Step 'field-web test' { & $npm --prefix apps/field-web test }
    Invoke-Step 'field-web build' { & $npm --prefix apps/field-web run build }

    if (-not $SkipPlaywright) {
        $previousExecutablePath = $env:PLAYWRIGHT_EXECUTABLE_PATH
        $browserPath = Find-InstalledBrowser -RequestedPath $PlaywrightExecutablePath
        if (-not [string]::IsNullOrWhiteSpace($browserPath)) {
            $env:PLAYWRIGHT_EXECUTABLE_PATH = $browserPath
            Write-Host "Using existing browser for Playwright: $browserPath"
        }

        Push-Location (Join-Path $repositoryRoot 'apps\field-web')
        try {
            Invoke-Step 'field-web Playwright' { & $npm exec playwright test }
        }
        finally {
            Pop-Location
            if ($null -eq $previousExecutablePath) {
                Remove-Item Env:PLAYWRIGHT_EXECUTABLE_PATH -ErrorAction SilentlyContinue
            }
            else {
                $env:PLAYWRIGHT_EXECUTABLE_PATH = $previousExecutablePath
            }
        }
    }

    Invoke-Step 'source provenance' { & (Join-Path $repositoryRoot 'scripts\check-provenance.ps1') }

    if ($OpenApiDriftCheck) {
        Invoke-Step 'OpenAPI regenerate' { & (Join-Path $repositoryRoot 'scripts\generate-api.ps1') }
        $openApiDiff = @(& git diff --name-only -- docs/api/field-v1.openapi.json apps/field-web/src/lib/generated/field-api.ts)
        if ($openApiDiff.Count -gt 0) {
            throw "OpenAPI generated artifacts are stale:`n$($openApiDiff -join "`n")"
        }
    }
    else {
        foreach ($generatedFile in @('docs\api\field-v1.openapi.json', 'apps\field-web\src\lib\generated\field-api.ts')) {
            if (-not (Test-Path -LiteralPath (Join-Path $repositoryRoot $generatedFile) -PathType Leaf)) {
                throw "Generated API artifact is missing: $generatedFile"
            }
        }
    }

    Invoke-Step 'verify-v1 sensitive scan tests' { & (Join-Path $repositoryRoot 'scripts\test-verify-v1-sensitive-scan.ps1') }
    Invoke-Step 'git diff --check' { git diff --check }
    Invoke-Step 'sensitive tracked artifact scan' { Assert-NoSensitiveTrackedArtifacts -RepositoryRoot $repositoryRoot }
}
finally {
    Pop-Location
}

Write-Host 'HippoArk Field Station V1 verification passed.'
