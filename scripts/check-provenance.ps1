param(
    [string]$SourceListPath
)

$ErrorActionPreference = 'Stop'
$repositoryRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$productPath = Join-Path $repositoryRoot 'product.toml'
$noticesPath = Join-Path $repositoryRoot 'THIRD_PARTY_NOTICES.md'
$grokCommit = '6e386420825bd44ae648c63e7c8cba12fcec9401'
$tencentCommit = 'c13d020047764ee88ee5f733eb6b73da59aba6e3'
$grokRepository = 'https://github.com/xai-org/grok-build.git'
$utf8 = New-Object System.Text.UTF8Encoding($false)
$expectedNameZh = [System.Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('5rKz6ams5pa56Iif6ICB5bm05Lq65Y+j6L+w6K6w5b+G6YeH6ZuG5LiO5pm66IO95L2T566h55CG57O757uf'))

foreach ($requiredFile in @($productPath, $noticesPath)) {
    if (-not (Test-Path -LiteralPath $requiredFile -PathType Leaf)) {
        throw "Required provenance file is missing: $requiredFile"
    }
}

$product = [System.IO.File]::ReadAllText($productPath, $utf8)
$seenProductTables = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::Ordinal)
$softwareValues = New-Object 'System.Collections.Generic.Dictionary[string,object]' ([System.StringComparer]::Ordinal)
$softwareTableCount = 0
$currentProductTable = $null
$currentProductKeys = $null
$lineNumber = 0
foreach ($line in [regex]::Split($product, "`r`n|`n")) {
    $lineNumber += 1
    if ($line -match '^\s*(?:#.*)?$') {
        continue
    }
    $tableMatch = [regex]::Match($line, '^\s*\[([A-Za-z0-9_-]+)\]\s*$')
    if ($tableMatch.Success) {
        $currentProductTable = $tableMatch.Groups[1].Value
        if (-not $seenProductTables.Add($currentProductTable)) {
            throw "Product TOML contains duplicate table [$currentProductTable] at line $lineNumber."
        }
        $currentProductKeys = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::Ordinal)
        if ($currentProductTable -ceq 'software') {
            $softwareTableCount += 1
        }
        continue
    }
    if ($null -eq $currentProductTable) {
        throw "Product TOML contains a value outside a table at line $lineNumber."
    }
    $entryMatch = [regex]::Match($line, '^\s*([A-Za-z0-9_-]+)\s*=\s*(.*?)\s*$')
    if (-not $entryMatch.Success) {
        throw "Product TOML contains invalid syntax at line $lineNumber."
    }
    $key = $entryMatch.Groups[1].Value
    if (-not $currentProductKeys.Add($key)) {
        throw "Product TOML contains duplicate key $key in [$currentProductTable] at line $lineNumber."
    }
    $rawValue = $entryMatch.Groups[2].Value
    $stringMatch = [regex]::Match($rawValue, '^"([^"\\]*)"$')
    if ($stringMatch.Success) {
        $value = $stringMatch.Groups[1].Value
    }
    elseif ($rawValue -match '^-?(?:0|[1-9][0-9]*)$') {
        $value = [long]::Parse($rawValue, [System.Globalization.CultureInfo]::InvariantCulture)
    }
    else {
        throw "Product TOML contains an unsupported or invalid value for $key at line $lineNumber."
    }
    if ($currentProductTable -ceq 'software') {
        $softwareValues.Add($key, $value)
    }
}

if ($softwareTableCount -ne 1) {
    throw "Product TOML must contain exactly one [software] table; found $softwareTableCount."
}
$expectedSoftwareValues = New-Object 'System.Collections.Generic.Dictionary[string,object]' ([System.StringComparer]::Ordinal)
$expectedSoftwareValues.Add('name_zh', $expectedNameZh)
$expectedSoftwareValues.Add('short_name', 'HippoArk Field Station')
$expectedSoftwareValues.Add('version', '1.0.0')
$expectedSoftwareValues.Add('registration_version', 'V1.0')
$expectedSoftwareValues.Add('data_format_version', [long]1)
foreach ($expectedEntry in $expectedSoftwareValues.GetEnumerator()) {
    if (-not $softwareValues.ContainsKey($expectedEntry.Key) -or
        $softwareValues[$expectedEntry.Key].GetType() -ne $expectedEntry.Value.GetType() -or
        $softwareValues[$expectedEntry.Key] -cne $expectedEntry.Value) {
        throw "Product identity field $($expectedEntry.Key) is missing, has the wrong type, or has an inconsistent value."
    }
}

$notices = [System.IO.File]::ReadAllText($noticesPath, $utf8)
$grokNoticeLines = @()
$tencentNoticeLines = @()
$grokHeadingCount = 0
$tencentHeadingCount = 0
$currentNoticeSection = $null
$noticeFenceCharacter = $null
$noticeFenceLength = 0
foreach ($line in [regex]::Split($notices, "`r`n|`n")) {
    if ($null -ne $noticeFenceCharacter) {
        $closingFence = $line.Trim()
        $closingPattern = '^' + [regex]::Escape($noticeFenceCharacter) + '{' + $noticeFenceLength + ',}$'
        if ([regex]::IsMatch($closingFence, $closingPattern)) {
            $noticeFenceCharacter = $null
            $noticeFenceLength = 0
        }
        continue
    }
    $openingFenceMatch = [regex]::Match($line, '^[ \t]*(?<fence>`{3,}|~{3,})')
    if ($openingFenceMatch.Success) {
        $openingFence = $openingFenceMatch.Groups['fence'].Value
        $noticeFenceCharacter = $openingFence.Substring(0, 1)
        $noticeFenceLength = $openingFence.Length
        continue
    }
    $headingMatch = [regex]::Match($line, '^##[ \t]+(.+?)[ \t]*$')
    if ($headingMatch.Success) {
        $heading = $headingMatch.Groups[1].Value
        if ($heading -ceq 'Grok Build') {
            $grokHeadingCount += 1
            $currentNoticeSection = 'Grok Build'
        }
        elseif ($heading -ceq 'TencentDB Agent Memory') {
            $tencentHeadingCount += 1
            $currentNoticeSection = 'TencentDB Agent Memory'
        }
        else {
            $currentNoticeSection = $null
        }
        continue
    }
    if ($currentNoticeSection -ceq 'Grok Build') {
        $grokNoticeLines += $line
    }
    elseif ($currentNoticeSection -ceq 'TencentDB Agent Memory') {
        $tencentNoticeLines += $line
    }
}
if ($null -ne $noticeFenceCharacter) {
    throw "Third-party notices contain an unclosed fenced code block."
}
if ($grokHeadingCount -ne 1 -or $tencentHeadingCount -ne 1) {
    throw "Third-party notices must contain exactly one Grok Build heading and exactly one TencentDB Agent Memory heading."
}

function Assert-NoticeField {
    param(
        [Parameter(Mandatory = $true)][string]$Section,
        [Parameter(Mandatory = $true)][string]$Pattern,
        [Parameter(Mandatory = $true)][string]$Identity,
        [Parameter(Mandatory = $true)][string]$Field,
        [Parameter(Mandatory = $true)][string]$Expected,
        [switch]$AllowCodeSpan
    )

    $fieldMatches = [regex]::Matches($Section, $Pattern, [System.Text.RegularExpressions.RegexOptions]::Multiline)
    if ($fieldMatches.Count -ne 1) {
        throw "Third-party notice section $Identity is missing or has inconsistent $Field provenance."
    }
    $actual = $fieldMatches[0].Groups['value'].Value.Trim()
    if ($AllowCodeSpan) {
        $codeSpanMatch = [regex]::Match($actual, '^`([^`]*)`$')
        if ($codeSpanMatch.Success) {
            $actual = $codeSpanMatch.Groups[1].Value
        }
    }
    if ($actual -cne $Expected) {
        throw "Third-party notice section $Identity is missing or has inconsistent $Field provenance."
    }
}

$grokNotice = $grokNoticeLines -join "`n"
$tencentNotice = $tencentNoticeLines -join "`n"
Assert-NoticeField -Section $grokNotice -Identity 'Grok Build' -Field 'source' -Expected $grokRepository -Pattern '^[ \t]*-[ \t]+Source:[ \t]*(?<value>[^\r\n]*?)[ \t]*$'
Assert-NoticeField -Section $grokNotice -Identity 'Grok Build' -Field 'commit' -Expected $grokCommit -AllowCodeSpan -Pattern '^[ \t]*-[ \t]+(?:Fixed commit|Commit):[ \t]*(?<value>[^\r\n]*?)[ \t]*$'
Assert-NoticeField -Section $grokNotice -Identity 'Grok Build' -Field 'license' -Expected 'Apache-2.0' -Pattern '^[ \t]*-[ \t]+License:[ \t]*(?<value>[^\r\n]*?)[ \t]*$'
Assert-NoticeField -Section $tencentNotice -Identity 'TencentDB Agent Memory' -Field 'source' -Expected 'https://github.com/Tencent/TencentDB-Agent-Memory.git' -Pattern '^[ \t]*-[ \t]+Source:[ \t]*(?<value>[^\r\n]*?)[ \t]*$'
Assert-NoticeField -Section $tencentNotice -Identity 'TencentDB Agent Memory' -Field 'commit' -Expected $tencentCommit -AllowCodeSpan -Pattern '^[ \t]*-[ \t]+(?:Fixed research baseline|Commit):[ \t]*(?<value>[^\r\n]*?)[ \t]*$'
Assert-NoticeField -Section $tencentNotice -Identity 'TencentDB Agent Memory' -Field 'license' -Expected 'MIT' -Pattern '^[ \t]*-[ \t]+License:[ \t]*(?<value>[^\r\n]*?)[ \t]*$'

$cargoFiles = Get-ChildItem -LiteralPath $repositoryRoot -Filter Cargo.toml -File -Recurse |
    Where-Object { $_.FullName -notmatch '[\\/](legacy|node_modules|\.next|target)[\\/]' }
$tomlDependencyScanner = @'
import json
import sys
import tomllib

dependency_sections = ('dependencies', 'dev-dependencies', 'build-dependencies')
grok_repository = 'https://github.com/xai-org/grok-build.git'
grok_packages = {
    'xai-grok-agent',
    'xai-chat-state',
    'xai-grok-memory',
    'xai-tool-runtime',
    'xai-tool-types',
}
dependencies = []

def scan_specs(specs, path, scope):
    if not isinstance(specs, dict):
        return
    for name, spec in specs.items():
        if isinstance(spec, dict):
            git = spec.get('git')
            package = spec.get('package')
        else:
            git = None
            package = None
            spec = {}
        package_name = name.split(':', 1)[0]
        is_grok = (
            git == grok_repository
            or package_name in grok_packages
            or package in grok_packages
        )
        if is_grok or spec.get('workspace') is True or scope == 'workspace':
            dependencies.append({
                'location': '.'.join(path + [name]),
                'scope': scope,
                'name': name,
                'is_grok': is_grok,
                'workspace': spec.get('workspace') is True,
                'has_git': 'git' in spec,
                'has_rev': 'rev' in spec,
                'has_branch': 'branch' in spec,
                'has_tag': 'tag' in spec,
                'git': git,
                'rev': spec.get('rev'),
                'branch': spec.get('branch'),
                'tag': spec.get('tag'),
            })

def scan_dependency_sections(container, path, scope):
    for section in dependency_sections:
        scan_specs(container.get(section), path + [section], scope)

with open(sys.argv[1], 'rb') as source:
    document = tomllib.loads(source.read().decode('utf-8-sig'))

scan_dependency_sections(document, [], 'root')
workspace = document.get('workspace')
if isinstance(workspace, dict):
    scan_dependency_sections(workspace, ['workspace'], 'workspace')

targets = document.get('target')
if isinstance(targets, dict):
    for target_name, target in targets.items():
        if isinstance(target, dict):
            scan_dependency_sections(target, ['target', target_name], 'target')

patches = document.get('patch')
if isinstance(patches, dict):
    for registry, specs in patches.items():
        scan_specs(specs, ['patch', registry], 'patch')

scan_specs(document.get('replace'), ['replace'], 'replace')

print(json.dumps({'dependencies': dependencies, 'is_workspace_root': isinstance(workspace, dict)}))
'@
$cargoFiles = @($cargoFiles)
if ($cargoFiles.Count -gt 0) {
    $pythonCommand = Get-Command python.exe -ErrorAction Stop
    $cargoManifests = @()
    foreach ($cargoFile in $cargoFiles) {
        $scanOutput = $tomlDependencyScanner | & $pythonCommand.Source -I -S -c 'import sys;exec(sys.stdin.read())' $cargoFile.FullName
        if ($LASTEXITCODE -ne 0) {
            throw "Unable to structurally parse Cargo manifest: $($cargoFile.FullName)"
        }
        $scanResult = $scanOutput | Out-String | ConvertFrom-Json -ErrorAction Stop
        $cargoManifests += [pscustomobject]@{
            Path = $cargoFile.FullName
            Directory = $cargoFile.DirectoryName
            Result = $scanResult
        }
    }

    $workspaceRoots = @{}
    foreach ($manifest in $cargoManifests) {
        if ($manifest.Result.is_workspace_root) {
            $workspaceRoots[$manifest.Directory] = $manifest
        }
    }

    function Find-WorkspaceRoot {
        param([Parameter(Mandatory = $true)]$Manifest)

        $directory = $Manifest.Directory
        while ($directory) {
            if ($workspaceRoots.ContainsKey($directory)) {
                return $workspaceRoots[$directory]
            }
            $parent = Split-Path -Path $directory -Parent
            if ($parent -eq $directory) {
                break
            }
            $directory = $parent
        }
        return $null
    }

    function Assert-GrokBuildPin {
        param(
            [Parameter(Mandatory = $true)]$Dependency,
            [Parameter(Mandatory = $true)][string]$ManifestPath
        )

        if ($dependency.git -ne $grokRepository -or
            $dependency.rev -cne $grokCommit -or
            $dependency.has_branch -eq $true -or
            $dependency.has_tag -eq $true) {
            throw "Grok Build dependency $($dependency.location) in $ManifestPath must use the fixed full revision $grokCommit without branch or tag."
        }
    }

    foreach ($manifest in $cargoManifests) {
        foreach ($dependency in @($manifest.Result.dependencies | Where-Object { $null -ne $_ })) {
            if ($dependency.workspace -eq $true) {
                $workspaceRoot = Find-WorkspaceRoot -Manifest $manifest
                $workspaceDependency = @()
                if ($workspaceRoot) {
                    $workspaceDependency = @($workspaceRoot.Result.dependencies | Where-Object { $_.scope -eq 'workspace' -and $_.name -ceq $dependency.name })
                }
                if ($workspaceDependency.Count -ne 1) {
                    if ($dependency.is_grok -eq $true) {
                        $resolution = if ($workspaceRoot) { "found $($workspaceDependency.Count) matching root aliases" } else { 'no workspace root found' }
                        throw "Unable to resolve workspace Grok Build dependency $($dependency.name) for $($manifest.Path): $resolution."
                    }
                    continue
                }
                $resolvedDependency = $workspaceDependency[0]
                if ($dependency.is_grok -ne $true -and $resolvedDependency.is_grok -ne $true) {
                    continue
                }
                if ($dependency.has_git -eq $true -or
                    $dependency.has_rev -eq $true -or
                    $dependency.has_branch -eq $true -or
                    $dependency.has_tag -eq $true) {
                    throw "Grok Build dependency $($dependency.location) in $($manifest.Path) must use pure workspace inheritance without local source fields."
                }
                Assert-GrokBuildPin -Dependency $resolvedDependency -ManifestPath $workspaceRoot.Path
            }
            elseif ($dependency.is_grok -eq $true) {
                Assert-GrokBuildPin -Dependency $dependency -ManifestPath $manifest.Path
            }
        }
    }
}

if ($SourceListPath) {
    if (-not (Test-Path -LiteralPath $SourceListPath -PathType Leaf)) {
        throw "Soft-copyright source list does not exist: $SourceListPath"
    }

    foreach ($listedPath in [System.IO.File]::ReadAllLines($SourceListPath, $utf8)) {
        if (-not $listedPath.Trim()) {
            continue
        }
        if ($listedPath -match '[. ]$') {
            throw "Soft-copyright source list path contains a trailing dot or space: $listedPath"
        }
        $candidatePath = $listedPath.Trim()
        if ([System.IO.Path]::IsPathRooted($candidatePath) -or $candidatePath -match '^[A-Za-z]:') {
            throw "Soft-copyright source list path must be repository-relative: $listedPath"
        }
        $normalizedPath = $candidatePath -replace '[\\/]+', '\'
        if (($normalizedPath -split '\\') -contains '..') {
            throw "Soft-copyright source list path must be repository-relative: $listedPath"
        }
        foreach ($segment in ($normalizedPath -split '\\')) {
            if ($segment -match '[. ]$') {
                throw "Soft-copyright source list path contains a trailing dot or space: $listedPath"
            }
        }
        $fullPath = [System.IO.Path]::GetFullPath((Join-Path $repositoryRoot $normalizedPath))
        $rootPath = [System.IO.Path]::GetFullPath($repositoryRoot).TrimEnd([System.IO.Path]::DirectorySeparatorChar, [System.IO.Path]::AltDirectorySeparatorChar)
        $rootPrefix = $rootPath + [System.IO.Path]::DirectorySeparatorChar
        if (-not $fullPath.StartsWith($rootPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
            throw "Soft-copyright source list path must be repository-relative: $listedPath"
        }
        $normalizedForPolicy = $normalizedPath -replace '\\', '/'
        if ($normalizedForPolicy -match '(?i)(^|/)(legacy|node_modules|\.next|target|vendor|third_party|third-party|field-data|logs|screenshots?|backups?|secrets?|keys)(/|$)' -or
            $normalizedForPolicy -match '(?i)(^|/)tests/fixtures(/|$)' -or
            $normalizedForPolicy -match '(?i)(^|/)\.env(?:\.[^/]+)?$' -or
            $normalizedForPolicy -match '(?i)\.(log|bak|key|pem|pfx|p12)$') {
            throw "Soft-copyright source list contains prohibited path: $listedPath"
        }
    }
}
