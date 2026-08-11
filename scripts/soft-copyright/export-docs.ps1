param(
    [string]$OutputPath = 'dist\soft-copyright\docs'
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

    $json = $Value | ConvertTo-Json -Depth 8
    [System.IO.File]::WriteAllText($Path, ($json + "`n"), (Get-Utf8Encoding))
}

$repositoryRoot = Get-RepositoryRoot
$outputDirectory = Resolve-OutputDirectory -RepositoryRoot $repositoryRoot -Path $OutputPath
$sourceDirectory = Join-Path $repositoryRoot 'docs\soft-copyright'
$identity = Read-ProductIdentity -ProductPath (Join-Path $repositoryRoot 'product.toml')

$requiredDocuments = @(
    'software-description.md',
    'user-manual.md',
    'design-description.md',
    'test-report.md',
    'release-checklist.md',
    'ownership-decision-record.md',
    'source-boundary.md'
)

Reset-Directory -Path $outputDirectory

$documentEntries = @()
foreach ($documentName in $requiredDocuments) {
    $sourcePath = Join-Path $sourceDirectory $documentName
    if (-not (Test-Path -LiteralPath $sourcePath -PathType Leaf)) {
        throw "Required soft-copyright document is missing: $documentName"
    }

    $destinationPath = Join-Path $outputDirectory $documentName
    Copy-Item -LiteralPath $sourcePath -Destination $destinationPath -Force
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $destinationPath).Hash.ToLowerInvariant()
    $fileInfo = Get-Item -LiteralPath $destinationPath
    $documentEntries += [ordered]@{
        relative_path = $documentName
        sha256 = $hash
        bytes = $fileInfo.Length
    }
}

Write-JsonFile -Path (Join-Path $outputDirectory 'docs-manifest.json') -Value ([ordered]@{
    schema_version = 1
    generated_at_utc = [DateTime]::UtcNow.ToString('o')
    product = $identity
    documents = $documentEntries
    source_rule_references = @(
        'https://banshi.beijing.gov.cn/pubtask/task/1/110000000000/3e283672-76be-4c8c-98e8-0bebe9bd06bf.html?locationCode=110000000000',
        'https://www.wipo.int/wipolex/zh/legislation/details/6477'
    )
})

Write-Host "Soft-copyright documents exported to: $outputDirectory"
