Describe 'soft copyright package' {
    BeforeAll {
        $script:RepositoryRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
        $script:ExportSourceScript = Join-Path $script:RepositoryRoot 'scripts\soft-copyright\export-source.ps1'
        $script:ExportDocsScript = Join-Path $script:RepositoryRoot 'scripts\soft-copyright\export-docs.ps1'
        $script:VerifyPackageScript = Join-Path $script:RepositoryRoot 'scripts\soft-copyright\verify-package.ps1'
        $script:ProductName = [System.Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('5rKz6ams5pa56Iif6ICB5bm05Lq65Y+j6L+w6K6w5b+G6YeH6ZuG5LiO5pm66IO95L2T566h55CG57O757uf'))
        $script:Version = 'V1.0'

        function Get-RelativePackagePaths {
            param([Parameter(Mandatory = $true)][string]$Root)

            $resolvedRoot = (Resolve-Path -LiteralPath $Root).Path
            $prefix = $resolvedRoot.TrimEnd('\', '/') + [System.IO.Path]::DirectorySeparatorChar
            Get-ChildItem -LiteralPath $Root -Recurse -File |
                ForEach-Object {
                    if (-not $_.FullName.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) {
                        throw "Path escaped package root: $($_.FullName)"
                    }
                    $_.FullName.Substring($prefix.Length).Replace('\', '/')
                }
        }

        function Invoke-ScriptProcess {
            param(
                [Parameter(Mandatory = $true)][string]$ScriptPath,
                [Parameter(Mandatory = $true)][string[]]$Arguments,
                [Parameter(Mandatory = $true)][string]$ErrorPath
            )

            & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $ScriptPath @Arguments 2> $ErrorPath
            [pscustomobject]@{
                ExitCode = $LASTEXITCODE
                StandardError = if (Test-Path -LiteralPath $ErrorPath) { Get-Content -Raw -LiteralPath $ErrorPath } else { '' }
            }
        }

        function Get-Utf8File {
            param([Parameter(Mandatory = $true)][string]$Path)

            [System.IO.File]::ReadAllText($Path, (New-Object System.Text.UTF8Encoding($false)))
        }
    }

    It 'contains one product name and version in generated documents' {
        $docsPath = Join-Path $TestDrive 'docs'

        & $ExportDocsScript -OutputPath $docsPath

        $expectedFiles = @(
            'software-description.md',
            'user-manual.md',
            'design-description.md',
            'test-report.md',
            'release-checklist.md',
            'ownership-decision-record.md',
            'source-boundary.md',
            'docs-manifest.json'
        )
        foreach ($expectedFile in $expectedFiles) {
            Test-Path -LiteralPath (Join-Path $docsPath $expectedFile) -PathType Leaf | Should -BeTrue
        }

        $content = Get-ChildItem -LiteralPath $docsPath -Filter *.md -File | ForEach-Object { Get-Utf8File -Path $_.FullName }
        $joined = $content -join "`n"
        $joined | Should -Match $ProductName
        $joined | Should -Match $Version
        $joined | Should -Not -Match '(?i)\b(TODO|TBD)\b|BEGIN .*PRIVATE KEY|sk-[A-Za-z0-9_-]{20,}'
    }

    It 'exports only self-developed source paths with stable manifests and pages' {
        $sourcePath = Join-Path $TestDrive 'source'

        & $ExportSourceScript -OutputPath $sourcePath

        $relativePaths = @(Get-RelativePackagePaths -Root $sourcePath)
        $relativePaths | Should -Contain 'source-list.txt'
        $relativePaths | Should -Contain 'source-manifest.json'
        $relativePaths | Should -Contain 'identification-materials/source-page-001.txt'
        $relativePaths | Should -Not -Match '(?i)(^|/)(legacy|node_modules|target|third_party|third-party|vendor|\.next|out|dist|field-data|test-results|fixtures|logs|screenshots|backups|secrets|keys)(/|$)|(^|/)\.env'

        $manifest = Get-Utf8File -Path (Join-Path $sourcePath 'source-manifest.json') | ConvertFrom-Json
        $manifest.product.name_zh | Should -Be $ProductName
        $manifest.product.registration_version | Should -Be $Version
        @($manifest.source_files).Count | Should -BeGreaterThan 10
        @($manifest.pages).Count | Should -BeGreaterThan 0
        foreach ($entry in @($manifest.source_files)) {
            $entry.relative_path | Should -Match '^[^\\]+'
            $entry.relative_path | Should -Not -Match '(?i)(^|/)(legacy|node_modules|target|third_party|third-party|vendor|\.next|out|dist|field-data|test-results|fixtures|logs|screenshots|backups|secrets|keys)(/|$)|(^|/)\.env'
            $entry.sha256 | Should -Match '^[a-f0-9]{64}$'
            $entry.bytes | Should -BeGreaterThan 0
        }

        & (Join-Path $RepositoryRoot 'scripts\check-provenance.ps1') -SourceListPath (Join-Path $sourcePath 'source-list.txt')
    }

    It 'verifies generated source and document packages' {
        $packageRoot = Join-Path $TestDrive 'package'
        & $ExportSourceScript -OutputPath (Join-Path $packageRoot 'source')
        & $ExportDocsScript -OutputPath (Join-Path $packageRoot 'docs')

        & $VerifyPackageScript -PackageRoot $packageRoot

        $reportPath = Join-Path $packageRoot 'soft-copyright-verification.json'
        Test-Path -LiteralPath $reportPath -PathType Leaf | Should -BeTrue
        $report = Get-Utf8File -Path $reportPath | ConvertFrom-Json
        $report.status | Should -Be 'passed'
        $report.product.name_zh | Should -Be $ProductName
    }

    It 'rejects prohibited injected files in a generated package' {
        $packageRoot = Join-Path $TestDrive 'tampered-package'
        & $ExportSourceScript -OutputPath (Join-Path $packageRoot 'source')
        & $ExportDocsScript -OutputPath (Join-Path $packageRoot 'docs')

        $leakDirectory = Join-Path $packageRoot 'source\field-data'
        New-Item -ItemType Directory -Path $leakDirectory -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $leakDirectory 'real-session.rs') -Value 'fn leaked() {}' -Encoding utf8

        $result = Invoke-ScriptProcess -ScriptPath $VerifyPackageScript -Arguments @('-PackageRoot', $packageRoot) -ErrorPath (Join-Path $TestDrive 'tampered-error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'prohibited|sensitive|field-data'
    }
}
