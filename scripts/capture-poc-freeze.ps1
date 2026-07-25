param([Parameter(Mandatory = $true)][string]$OutputPath)

$ErrorActionPreference = 'Stop'
$allowlist = @('backend', 'core', 'apps/web', 'app_elder.py', 'app_family.py', 'app_researcher.py', 'transcribe_service.py')
$repositoryRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$gitRoot = git -C $repositoryRoot rev-parse --show-toplevel
if ($LASTEXITCODE -ne 0) {
    throw 'Unable to resolve the Git repository root for the POC freeze.'
}
$repositoryRoot = $gitRoot.Trim()

git -C $repositoryRoot diff --quiet -- $allowlist
if ($LASTEXITCODE -eq 1) {
    throw 'Tracked POC files in the freeze allowlist must have a clean working tree relative to the index.'
}
if ($LASTEXITCODE -ne 0) {
    throw 'Unable to verify that tracked POC files have a clean working tree for the freeze.'
}

git -C $repositoryRoot diff --cached --quiet HEAD -- $allowlist
if ($LASTEXITCODE -eq 1) {
    throw 'Tracked POC files in the freeze allowlist must have a clean index relative to HEAD.'
}
if ($LASTEXITCODE -ne 0) {
    throw 'Unable to verify that tracked POC files have a clean index for the freeze.'
}

$tracked = git -C $repositoryRoot ls-files -- $allowlist
if ($LASTEXITCODE -ne 0) {
    throw 'Unable to enumerate tracked POC files for the freeze.'
}

$fileHashes = [ordered]@{}
foreach ($relativePath in $tracked) {
    $filePath = Join-Path $repositoryRoot $relativePath
    if (-not (Test-Path -LiteralPath $filePath -PathType Leaf)) {
        throw "Tracked POC file is missing or not a regular file: $relativePath"
    }
    $fileHashes[$relativePath] = (Get-FileHash -Algorithm SHA256 -LiteralPath $filePath).Hash.ToLowerInvariant()
}

$gitCommit = git -C $repositoryRoot rev-parse HEAD
if ($LASTEXITCODE -ne 0) {
    throw 'Unable to resolve the Git commit for the POC freeze.'
}
$gitCommit = $gitCommit.Trim()

$manifest = [ordered]@{
    git_commit = $gitCommit
    captured_at_utc = [DateTime]::UtcNow.ToString('o')
    files = $fileHashes
}

$outputDirectory = Split-Path -Path $OutputPath -Parent
if ([string]::IsNullOrWhiteSpace($outputDirectory)) {
    $outputDirectory = (Get-Location).Path
}
if (-not (Test-Path -LiteralPath $outputDirectory -PathType Container)) {
    throw "Output directory does not exist: $outputDirectory"
}
if (Test-Path -LiteralPath $OutputPath -PathType Container) {
    throw "Output path must not be an existing directory: $OutputPath"
}

$temporaryOutputPath = Join-Path $outputDirectory ".poc-freeze-$([Guid]::NewGuid().ToString('N')).tmp"
try {
    $manifest | ConvertTo-Json -Depth 8 | Set-Content -Encoding utf8 -LiteralPath $temporaryOutputPath -ErrorAction Stop
    Move-Item -LiteralPath $temporaryOutputPath -Destination $OutputPath -Force -ErrorAction Stop
}
finally {
    if (Test-Path -LiteralPath $temporaryOutputPath) {
        Remove-Item -LiteralPath $temporaryOutputPath -Force -ErrorAction SilentlyContinue
    }
}
