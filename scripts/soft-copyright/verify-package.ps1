param(
    [string]$PackageRoot = 'dist\soft-copyright',
    [string]$SourcePath,
    [string]$DocsPath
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

function Get-Utf8Encoding {
    New-Object System.Text.UTF8Encoding($false)
}

function Read-ProductIdentity {
    param([Parameter(Mandatory = $true)][string]$ProductPath)

    $content = [System.IO.File]::ReadAllText($ProductPath, (Get-Utf8Encoding))
    $identity = [ordered]@{}
    foreach ($field in @('name_zh', 'short_name', 'version', 'registration_version')) {
        $match = [regex]::Match($content, "(?m)^\s*$field\s*=\s*`"(?<value>[^`"]+)`"\s*$")
        if (-not $match.Success) {
            throw "Missing product identity field: $field"
        }
        $identity[$field] = $match.Groups['value'].Value
    }

    return $identity
}

function Resolve-PathForPackage {
    param(
        [Parameter(Mandatory = $true)][string]$RepositoryRoot,
        [Parameter(Mandatory = $true)][string]$Path
    )

    if ([System.IO.Path]::IsPathRooted($Path)) {
        return [System.IO.Path]::GetFullPath($Path)
    }

    return [System.IO.Path]::GetFullPath((Join-Path $RepositoryRoot $Path))
}

function Get-RelativePath {
    param(
        [Parameter(Mandatory = $true)][string]$Root,
        [Parameter(Mandatory = $true)][string]$Path
    )

    $rootPath = [System.IO.Path]::GetFullPath($Root).TrimEnd('\', '/') + [System.IO.Path]::DirectorySeparatorChar
    $fullPath = [System.IO.Path]::GetFullPath($Path)
    if (-not $fullPath.StartsWith($rootPath, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Path escaped package root: $fullPath"
    }

    return $fullPath.Substring($rootPath.Length).Replace('\', '/')
}

function Assert-NoProhibitedPackagePath {
    param([Parameter(Mandatory = $true)][string]$RelativePath)

    if ($RelativePath -match '(?i)(^|/)(legacy|node_modules|target|third_party|third-party|vendor|\.next|out|dist|field-data|test-results|fixtures|logs|screenshots?|backups?|secrets?|keys)(/|$)|(^|/)\.env') {
        throw "Package contains a prohibited path: $RelativePath"
    }
}

function Assert-NoSensitiveContent {
    param(
        [Parameter(Mandatory = $true)][string]$RelativePath,
        [Parameter(Mandatory = $true)][string]$Content
    )

    $patterns = @(
        'BEGIN [A-Z ]*PRIVATE KEY',
        'sk-[A-Za-z0-9_-]{20,}',
        '(?<![A-Za-z0-9])(?:[1-9]\d{5})(?:19|20)\d{2}(?:0[1-9]|1[0-2])(?:0[1-9]|[12]\d|3[01])\d{3}[0-9Xx](?![A-Za-z0-9])',
        '(?<!\d)1[3-9]\d{9}(?!\d)'
    )
    foreach ($pattern in $patterns) {
        if ([regex]::IsMatch($Content, $pattern)) {
            throw "Package contains sensitive-looking content in: $RelativePath"
        }
    }
}

function Write-JsonFile {
    param(
        [Parameter(Mandatory = $true)]$Value,
        [Parameter(Mandatory = $true)][string]$Path
    )

    $json = $Value | ConvertTo-Json -Depth 10
    [System.IO.File]::WriteAllText($Path, ($json + "`n"), (Get-Utf8Encoding))
}

$repositoryRoot = Get-RepositoryRoot
$packageDirectory = Resolve-PathForPackage -RepositoryRoot $repositoryRoot -Path $PackageRoot
if (-not $SourcePath) {
    $SourcePath = Join-Path $packageDirectory 'source'
}
if (-not $DocsPath) {
    $DocsPath = Join-Path $packageDirectory 'docs'
}
$sourceDirectory = Resolve-PathForPackage -RepositoryRoot $repositoryRoot -Path $SourcePath
$docsDirectory = Resolve-PathForPackage -RepositoryRoot $repositoryRoot -Path $DocsPath
$identity = Read-ProductIdentity -ProductPath (Join-Path $repositoryRoot 'product.toml')

foreach ($requiredDirectory in @($sourceDirectory, $docsDirectory)) {
    if (-not (Test-Path -LiteralPath $requiredDirectory -PathType Container)) {
        throw "Required package directory is missing: $requiredDirectory"
    }
}

$requiredDocuments = @(
    'software-description.md',
    'user-manual.md',
    'design-description.md',
    'test-report.md',
    'release-checklist.md',
    'ownership-decision-record.md',
    'source-boundary.md',
    'docs-manifest.json'
)
foreach ($documentName in $requiredDocuments) {
    $documentPath = Join-Path $docsDirectory $documentName
    if (-not (Test-Path -LiteralPath $documentPath -PathType Leaf)) {
        throw "Required document is missing: $documentName"
    }
}

foreach ($packageFile in @(Get-ChildItem -LiteralPath $sourceDirectory, $docsDirectory -Recurse -File)) {
    $relativeToSourceOrDocs = if ($packageFile.FullName.StartsWith($sourceDirectory, [System.StringComparison]::OrdinalIgnoreCase)) {
        'source/' + (Get-RelativePath -Root $sourceDirectory -Path $packageFile.FullName)
    }
    else {
        'docs/' + (Get-RelativePath -Root $docsDirectory -Path $packageFile.FullName)
    }
    Assert-NoProhibitedPackagePath -RelativePath $relativeToSourceOrDocs

    $extension = [System.IO.Path]::GetExtension($packageFile.FullName).ToLowerInvariant()
    if (@('.md', '.txt', '.json', '.rs', '.toml', '.lock', '.ts', '.tsx', '.js', '.css', '.ps1') -contains $extension) {
        $content = [System.IO.File]::ReadAllText($packageFile.FullName, (Get-Utf8Encoding))
        Assert-NoSensitiveContent -RelativePath $relativeToSourceOrDocs -Content $content
    }
}

$documentText = @(Get-ChildItem -LiteralPath $docsDirectory -Filter *.md -File | ForEach-Object {
        [System.IO.File]::ReadAllText($_.FullName, (Get-Utf8Encoding))
    }) -join "`n"
if ($documentText -notmatch [regex]::Escape($identity['name_zh']) -or $documentText -notmatch [regex]::Escape($identity['registration_version'])) {
    throw 'Soft-copyright documents do not contain the product name and registration version.'
}
if ($documentText -match '(?i)\b(TODO|TBD)\b|BEGIN [A-Z ]*PRIVATE KEY|sk-[A-Za-z0-9_-]{20,}') {
    throw 'Soft-copyright documents contain placeholders or sensitive-looking tokens.'
}

$sourceListPath = Join-Path $sourceDirectory 'source-list.txt'
$sourceManifestPath = Join-Path $sourceDirectory 'source-manifest.json'
if (-not (Test-Path -LiteralPath $sourceListPath -PathType Leaf) -or -not (Test-Path -LiteralPath $sourceManifestPath -PathType Leaf)) {
    throw 'Source list or source manifest is missing.'
}

& (Join-Path $repositoryRoot 'scripts\check-provenance.ps1') -SourceListPath $sourceListPath

$manifest = [System.IO.File]::ReadAllText($sourceManifestPath, (Get-Utf8Encoding)) | ConvertFrom-Json
if ($manifest.product.name_zh -cne $identity['name_zh'] -or $manifest.product.registration_version -cne $identity['registration_version']) {
    throw 'Source manifest product identity does not match product.toml.'
}
foreach ($entry in @($manifest.source_files)) {
    $copiedPath = Join-Path (Join-Path $sourceDirectory 'files') ($entry.relative_path -replace '/', '\')
    if (-not (Test-Path -LiteralPath $copiedPath -PathType Leaf)) {
        throw "Manifest source file is missing from package: $($entry.relative_path)"
    }
    $actualHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $copiedPath).Hash.ToLowerInvariant()
    if ($actualHash -cne $entry.sha256) {
        throw "Manifest source hash mismatch: $($entry.relative_path)"
    }
}
foreach ($page in @($manifest.pages)) {
    $pagePath = Join-Path $sourceDirectory ($page.relative_path -replace '/', '\')
    if (-not (Test-Path -LiteralPath $pagePath -PathType Leaf)) {
        throw "Source identification page is missing: $($page.relative_path)"
    }
    if ([int]$page.effective_source_lines -le 0) {
        throw "Source identification page contains no effective source lines: $($page.relative_path)"
    }
}

New-Item -ItemType Directory -Path $packageDirectory -Force | Out-Null
Write-JsonFile -Path (Join-Path $packageDirectory 'soft-copyright-verification.json') -Value ([ordered]@{
    status = 'passed'
    verified_at_utc = [DateTime]::UtcNow.ToString('o')
    product = $identity
    source_files = @($manifest.source_files).Count
    source_pages = @($manifest.pages).Count
    documents = $requiredDocuments.Count
})

Write-Host "Soft-copyright package verified: $packageDirectory"
