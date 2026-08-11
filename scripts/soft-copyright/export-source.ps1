param(
    [string]$OutputPath = 'dist\soft-copyright\source'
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

function Resolve-OutputDirectory {
    param(
        [Parameter(Mandatory = $true)][string]$RepositoryRoot,
        [Parameter(Mandatory = $true)][string]$Path
    )

    if ([System.IO.Path]::IsPathRooted($Path)) {
        $fullPath = [System.IO.Path]::GetFullPath($Path)
    }
    else {
        $fullPath = [System.IO.Path]::GetFullPath((Join-Path $RepositoryRoot $Path))
    }

    $rootPath = [System.IO.Path]::GetFullPath($RepositoryRoot).TrimEnd('\', '/')
    $userProfile = if ($env:USERPROFILE) { [System.IO.Path]::GetFullPath($env:USERPROFILE).TrimEnd('\', '/') } else { $null }
    $trimmed = $fullPath.TrimEnd('\', '/')
    if ($trimmed -eq $rootPath -or ($userProfile -and $trimmed -eq $userProfile)) {
        throw "Refusing to use a broad output directory: $fullPath"
    }

    return $fullPath
}

function Reset-Directory {
    param([Parameter(Mandatory = $true)][string]$Path)

    if (Test-Path -LiteralPath $Path) {
        Remove-Item -LiteralPath $Path -Recurse -Force
    }
    New-Item -ItemType Directory -Path $Path -Force | Out-Null
}

function Write-JsonFile {
    param(
        [Parameter(Mandatory = $true)]$Value,
        [Parameter(Mandatory = $true)][string]$Path
    )

    $json = $Value | ConvertTo-Json -Depth 10
    [System.IO.File]::WriteAllText($Path, ($json + "`n"), (Get-Utf8Encoding))
}

function Test-CandidateSourcePath {
    param([Parameter(Mandatory = $true)][string]$RelativePath)

    $normalized = $RelativePath.Replace('\', '/')
    $allowedExact = @(
        'Cargo.toml',
        'Cargo.lock',
        'rust-toolchain.toml',
        'product.toml',
        'apps/field-server/Cargo.toml',
        'apps/field-web/package.json',
        'apps/field-web/next.config.ts',
        'apps/field-web/tsconfig.json',
        'apps/showcase/package.json',
        'apps/showcase/next.config.ts',
        'apps/showcase/tsconfig.json'
    )
    $allowedPrefixes = @(
        'crates/',
        'apps/field-server/src/',
        'apps/field-web/src/',
        'apps/showcase/src/'
    )
    $allowedExtensions = @('.rs', '.toml', '.lock', '.ts', '.tsx', '.js', '.json', '.css', '.ps1', '.md')
    $extension = [System.IO.Path]::GetExtension($normalized).ToLowerInvariant()

    if ($allowedExtensions -notcontains $extension) {
        return $false
    }
    if ($normalized -match '(?i)(^|/)(legacy|node_modules|target|third_party|third-party|vendor|\.next|out|dist|field-data|test-results|fixtures|logs|screenshots?|backups?|secrets?|keys)(/|$)|(^|/)\.env') {
        return $false
    }
    if ($normalized -match '(?i)(^|/)(tests?|__tests__|e2e|test)(/|$)' -or $normalized -match '(?i)(\.test|\.spec)\.(rs|ts|tsx|js)$') {
        return $false
    }
    if ($allowedExact -contains $normalized) {
        return $true
    }
    foreach ($prefix in $allowedPrefixes) {
        if ($normalized.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) {
            return $true
        }
    }

    return $false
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
            throw "Sensitive-looking content found in source file: $RelativePath"
        }
    }
}

function Remove-RustInlineTestModules {
    param([Parameter(Mandatory = $true)][string]$Content)

    $lines = [regex]::Split($Content, "`r`n|`n")
    $kept = New-Object 'System.Collections.Generic.List[string]'
    $pendingTestCfg = $false
    $skipDepth = $null

    foreach ($line in $lines) {
        if ($null -ne $skipDepth) {
            $opens = ([regex]::Matches($line, '\{')).Count
            $closes = ([regex]::Matches($line, '\}')).Count
            $skipDepth += $opens - $closes
            if ($skipDepth -le 0) {
                $skipDepth = $null
            }
            continue
        }

        if ($pendingTestCfg) {
            if ($line -match '^\s*mod\s+[A-Za-z0-9_]+\s*\{') {
                $skipDepth = ([regex]::Matches($line, '\{')).Count - ([regex]::Matches($line, '\}')).Count
                if ($skipDepth -le 0) {
                    $skipDepth = $null
                }
                $pendingTestCfg = $false
                continue
            }
            if ($line -match '^\s*(#\s*\[|//|$)') {
                continue
            }
            $pendingTestCfg = $false
        }

        if ($line -match '^\s*#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]\s*$') {
            $pendingTestCfg = $true
            continue
        }

        $kept.Add($line)
    }

    return ($kept -join "`n")
}

function Get-SourceTextForExport {
    param(
        [Parameter(Mandatory = $true)][string]$RelativePath,
        [Parameter(Mandatory = $true)][string]$FullPath
    )

    $content = [System.IO.File]::ReadAllText($FullPath, (Get-Utf8Encoding))
    if ([System.IO.Path]::GetExtension($RelativePath).ToLowerInvariant() -eq '.rs') {
        return Remove-RustInlineTestModules -Content $content
    }

    return $content
}

function Get-EffectiveSourceLines {
    param(
        [Parameter(Mandatory = $true)][string]$RelativePath,
        [Parameter(Mandatory = $true)][string]$Content
    )

    $lines = [regex]::Split($Content, "`r`n|`n")
    $effective = New-Object 'System.Collections.Generic.List[string]'
    for ($index = 0; $index -lt $lines.Count; $index += 1) {
        $line = $lines[$index]
        $trimmed = $line.Trim()
        if ([string]::IsNullOrWhiteSpace($trimmed)) {
            continue
        }
        if ($trimmed -match '^(//|#|/\*|\*|\*/|<!--|-->|;)\s*') {
            continue
        }
        $sourceLine = $line.TrimEnd()
        if ($sourceLine.Length -gt 220) {
            $sourceLine = $sourceLine.Substring(0, 220) + ' ...'
        }
        $effective.Add(('{0}:{1} | {2}' -f $RelativePath.Replace('\', '/'), ($index + 1), $sourceLine))
    }

    return $effective
}

function Select-IdentificationLines {
    param([Parameter(Mandatory = $true)]$Lines)

    $allLines = @($Lines)
    $maxLines = 3000
    if ($allLines.Count -le $maxLines) {
        return $allLines
    }

    $frontCount = 1500
    $backCount = 1500
    return @($allLines[0..($frontCount - 1)] + $allLines[($allLines.Count - $backCount)..($allLines.Count - 1)])
}

$repositoryRoot = Get-RepositoryRoot
$outputDirectory = Resolve-OutputDirectory -RepositoryRoot $repositoryRoot -Path $OutputPath
$identity = Read-ProductIdentity -ProductPath (Join-Path $repositoryRoot 'product.toml')
$filesDirectory = Join-Path $outputDirectory 'files'
$pagesDirectory = Join-Path $outputDirectory 'identification-materials'

Push-Location $repositoryRoot
try {
    $trackedFiles = @(& git ls-files)
    if ($LASTEXITCODE -ne 0) {
        throw 'Unable to list tracked source files.'
    }
}
finally {
    Pop-Location
}

$sourceFiles = $trackedFiles |
    Where-Object { Test-CandidateSourcePath -RelativePath $_ } |
    Sort-Object

if (@($sourceFiles).Count -eq 0) {
    throw 'No self-developed production source files were selected.'
}

Reset-Directory -Path $outputDirectory
New-Item -ItemType Directory -Path $filesDirectory -Force | Out-Null
New-Item -ItemType Directory -Path $pagesDirectory -Force | Out-Null

$manifestEntries = @()
$sourceStream = New-Object 'System.Collections.Generic.List[string]'
foreach ($relativePath in $sourceFiles) {
    $sourcePath = Join-Path $repositoryRoot ($relativePath -replace '/', '\')
    if (-not (Test-Path -LiteralPath $sourcePath -PathType Leaf)) {
        throw "Tracked source file is missing: $relativePath"
    }

    $content = Get-SourceTextForExport -RelativePath $relativePath -FullPath $sourcePath
    Assert-NoSensitiveContent -RelativePath $relativePath -Content $content

    $destinationPath = Join-Path $filesDirectory ($relativePath -replace '/', '\')
    New-Item -ItemType Directory -Path (Split-Path -Parent $destinationPath) -Force | Out-Null
    [System.IO.File]::WriteAllText($destinationPath, $content, (Get-Utf8Encoding))

    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $destinationPath).Hash.ToLowerInvariant()
    $fileInfo = Get-Item -LiteralPath $destinationPath
    $sourceLines = @(Get-EffectiveSourceLines -RelativePath $relativePath -Content $content)
    foreach ($line in $sourceLines) {
        $sourceStream.Add($line)
    }
    $manifestEntries += [ordered]@{
        relative_path = $relativePath.Replace('\', '/')
        sha256 = $hash
        bytes = $fileInfo.Length
        effective_lines = $sourceLines.Count
    }
}

[System.IO.File]::WriteAllText((Join-Path $outputDirectory 'source-list.txt'), (($sourceFiles -join "`n") + "`n"), (Get-Utf8Encoding))

$selectedLines = @(Select-IdentificationLines -Lines $sourceStream)
$pageSize = 50
$pageCount = [Math]::Ceiling($selectedLines.Count / $pageSize)
$pageEntries = @()
for ($pageIndex = 0; $pageIndex -lt $pageCount; $pageIndex += 1) {
    $start = $pageIndex * $pageSize
    $end = [Math]::Min($start + $pageSize - 1, $selectedLines.Count - 1)
    $pageLines = @($selectedLines[$start..$end])
    $pageName = 'source-page-{0:000}.txt' -f ($pageIndex + 1)
    $pageRelativePath = 'identification-materials/{0}' -f $pageName
    $pagePath = Join-Path $pagesDirectory $pageName
    $header = @(
        ('Product: {0}' -f $identity['name_zh']),
        ('Version: {0}' -f $identity['registration_version']),
        ('Page: {0} / {1}' -f ($pageIndex + 1), $pageCount),
        'Rule note: 50 effective source lines per page; when total source exceeds 3000 lines, export the front 30 and back 30 pages.',
        '---'
    )
    [System.IO.File]::WriteAllText($pagePath, (($header + $pageLines) -join "`n") + "`n", (Get-Utf8Encoding))
    $pageEntries += [ordered]@{
        page = $pageIndex + 1
        relative_path = $pageRelativePath
        effective_source_lines = $pageLines.Count
    }
}

Write-JsonFile -Path (Join-Path $outputDirectory 'source-manifest.json') -Value ([ordered]@{
    schema_version = 1
    generated_at_utc = [DateTime]::UtcNow.ToString('o')
    product = $identity
    source_files = $manifestEntries
    pages = $pageEntries
    selection_policy = [ordered]@{
        source_roots = @('crates', 'apps/field-server/src', 'apps/field-web/src', 'apps/showcase/src')
        excluded = @('legacy', 'node_modules', 'target', '.next', 'out', 'dist', 'field-data', 'fixtures', 'tests', 'e2e', 'logs', 'screenshots', 'backups', 'secrets')
        page_rule = 'front 30 and back 30 pages at 50 effective lines per page when total source exceeds 3000 lines'
    }
})

Write-Host "Soft-copyright source exported to: $outputDirectory"
