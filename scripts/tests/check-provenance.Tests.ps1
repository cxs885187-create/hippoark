Describe 'software identity' {
    BeforeAll {
        $script:RepositoryRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
        $script:ProvenanceScript = Join-Path $script:RepositoryRoot 'scripts\check-provenance.ps1'

        function New-ProvenanceTestRepository {
            param([Parameter(Mandatory = $true)][string]$Path)

            New-Item -ItemType Directory -Path (Join-Path $Path 'scripts') -Force | Out-Null
            Copy-Item -LiteralPath (Join-Path $script:RepositoryRoot 'product.toml') -Destination (Join-Path $Path 'product.toml')
            @'
# Third-Party Notices

## Grok Build
- Source: https://github.com/xai-org/grok-build.git
- Commit: 6e386420825bd44ae648c63e7c8cba12fcec9401
- License: Apache-2.0

## TencentDB Agent Memory
- Source: https://github.com/Tencent/TencentDB-Agent-Memory.git
- Commit: c13d020047764ee88ee5f733eb6b73da59aba6e3
- License: MIT
'@ | Set-Content -LiteralPath (Join-Path $Path 'THIRD_PARTY_NOTICES.md') -Encoding utf8
            Copy-Item -LiteralPath $script:ProvenanceScript -Destination (Join-Path $Path 'scripts\check-provenance.ps1')
        }

        function Invoke-ProvenanceScriptProcess {
            param(
                [Parameter(Mandatory = $true)][string]$ScriptPath,
                [string]$SourceListPath,
                [Parameter(Mandatory = $true)][string]$ErrorPath,
                [string]$WorkingDirectory,
                [hashtable]$Environment = @{}
            )

            $arguments = @('-NoProfile', '-File', $ScriptPath)
            if ($SourceListPath) {
                $arguments += @('-SourceListPath', $SourceListPath)
            }
            $savedEnvironment = @{}
            try {
                foreach ($name in $Environment.Keys) {
                    $savedEnvironment[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
                    [Environment]::SetEnvironmentVariable($name, $Environment[$name], 'Process')
                }
                if ($WorkingDirectory) {
                    Push-Location $WorkingDirectory
                }
                try {
                    & powershell.exe @arguments 2> $ErrorPath
                }
                finally {
                    if ($WorkingDirectory) {
                        Pop-Location
                    }
                }
            }
            finally {
                foreach ($name in $Environment.Keys) {
                    [Environment]::SetEnvironmentVariable($name, $savedEnvironment[$name], 'Process')
                }
            }
            [pscustomobject]@{
                ExitCode = $LASTEXITCODE
                StandardError = if (Test-Path -LiteralPath $ErrorPath) { Get-Content -Raw $ErrorPath } else { '' }
            }
        }

        function Invoke-ProvenanceScriptProcessWithPath {
            param(
                [Parameter(Mandatory = $true)][string]$ScriptPath,
                [Parameter(Mandatory = $true)][AllowEmptyString()][string]$PathValue,
                [Parameter(Mandatory = $true)][string]$ErrorPath
            )

            $escapedScriptPath = $ScriptPath.Replace("'", "''")
            $command = "`$env:PATH = '$PathValue'; & '$escapedScriptPath'"
            & powershell.exe -NoProfile -Command $command 2> $ErrorPath
            [pscustomobject]@{
                ExitCode = $LASTEXITCODE
                StandardError = if (Test-Path -LiteralPath $ErrorPath) { Get-Content -Raw $ErrorPath } else { '' }
            }
        }

        function Get-Utf8File {
            param([Parameter(Mandatory = $true)][string]$Path)

            [System.IO.File]::ReadAllText($Path, (New-Object System.Text.UTF8Encoding($false)))
        }

        function Set-Utf8File {
            param(
                [Parameter(Mandatory = $true)][string]$Path,
                [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Value
            )

            [System.IO.File]::WriteAllText($Path, $Value, (New-Object System.Text.UTF8Encoding($false)))
        }
    }

    It 'uses one V1 identity' {
        $product = Get-Content -Raw (Join-Path $RepositoryRoot 'product.toml')
        $product | Should -Match 'name_zh = "河马方舟老年人口述记忆采集与智能体管理系统"'
        $product | Should -Match 'version = "1.0.0"'
        $product | Should -Match 'registration_version = "V1.0"'
    }

    It 'pins both architecture sources' {
        $notices = Get-Content -Raw (Join-Path $RepositoryRoot 'THIRD_PARTY_NOTICES.md')
        $notices | Should -Match '6e386420825bd44ae648c63e7c8cba12fcec9401'
        $notices | Should -Match 'c13d020047764ee88ee5f733eb6b73da59aba6e3'
        $notices | Should -Match 'Apache-2.0'
        $notices | Should -Match 'MIT'
    }

    It 'passes from a child directory when no Cargo dependency exists' {
        Push-Location (Join-Path $RepositoryRoot 'scripts')
        try {
            & .\check-provenance.ps1
            $scriptSucceeded = $?
        }
        finally {
            Pop-Location
        }
        $scriptSucceeded | Should -BeTrue
    }

    It 'does not require Python when no Cargo manifest exists' {
        $repository = Join-Path $TestDrive 'no-cargo-without-python'
        New-ProvenanceTestRepository -Path $repository

        $result = Invoke-ProvenanceScriptProcessWithPath -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -PathValue '' -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Be 0
        $result.StandardError | Should -BeNullOrEmpty
    }

    It 'accepts the exact product identity when product TOML has a UTF-8 BOM' {
        $repository = Join-Path $TestDrive 'utf8-bom-product-identity'
        New-ProvenanceTestRepository -Path $repository
        $product = [System.IO.File]::ReadAllText((Join-Path $RepositoryRoot 'product.toml'), (New-Object System.Text.UTF8Encoding($false)))
        [System.IO.File]::WriteAllText((Join-Path $repository 'product.toml'), $product, (New-Object System.Text.UTF8Encoding($true)))

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Be 0
        $result.StandardError | Should -BeNullOrEmpty
    }

    It 'rejects product identity values placed in a decoy table' {
        $repository = Join-Path $TestDrive 'product-decoy-table'
        New-ProvenanceTestRepository -Path $repository
        $product = (Get-Utf8File -Path (Join-Path $RepositoryRoot 'product.toml')).Replace('[software]', '[decoy]')
        $product += @'

[software]
name_zh = "wrong"
short_name = "Wrong Product"
version = "9.9.9"
registration_version = "V9.9"
data_format_version = 9
'@
        Set-Utf8File -Path (Join-Path $repository 'product.toml') -Value $product

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'product|software|TOML'
    }

    It 'rejects duplicate or malformed product TOML in <Case>' -TestCases @(
        @{ Case = 'duplicate key'; Transform = 'duplicate-key' },
        @{ Case = 'duplicate software table'; Transform = 'duplicate-table' },
        @{ Case = 'invalid syntax'; Transform = 'invalid-syntax' }
    ) {
        param($Case, $Transform)
        $repository = Join-Path $TestDrive ('product-' + $Transform)
        New-ProvenanceTestRepository -Path $repository
        $product = Get-Utf8File -Path (Join-Path $RepositoryRoot 'product.toml')
        switch ($Transform) {
            'duplicate-key' { $product = $product.Replace('version = "1.0.0"', "version = `"1.0.0`"`nversion = `"1.0.1`"") }
            'duplicate-table' { $product += "`n[software]`nextra = `"duplicate`"`n" }
            'invalid-syntax' { $product += "`nthis is not valid TOML`n" }
        }
        Set-Utf8File -Path (Join-Path $repository 'product.toml') -Value $product

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'product|software|TOML'
    }

    It 'rejects an incorrect product identity <Field> value or type' -TestCases @(
        @{ Field = 'name_zh'; Pattern = '(?m)^name_zh\s*=.*$'; Replacement = 'name_zh = 7' },
        @{ Field = 'short_name'; Pattern = '(?m)^short_name\s*=.*$'; Replacement = 'short_name = 7' },
        @{ Field = 'version'; Pattern = '(?m)^version\s*=.*$'; Replacement = 'version = 1' },
        @{ Field = 'registration_version'; Pattern = '(?m)^registration_version\s*=.*$'; Replacement = 'registration_version = 1' },
        @{ Field = 'data_format_version'; Pattern = '(?m)^data_format_version\s*=.*$'; Replacement = 'data_format_version = "1"' }
    ) {
        param($Field, $Pattern, $Replacement)
        $repository = Join-Path $TestDrive ('wrong-product-' + $Field)
        New-ProvenanceTestRepository -Path $repository
        $product = Get-Utf8File -Path (Join-Path $RepositoryRoot 'product.toml')
        $originalLine = [regex]::Match($product, $Pattern).Value
        $product = [regex]::Replace($product, $Pattern, $Replacement)
        $product += "`n[decoy]`n$originalLine`n"
        Set-Utf8File -Path (Join-Path $repository 'product.toml') -Value $product

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'product|software|TOML'
    }

    It 'rejects swapped third-party provenance sections' {
        $repository = Join-Path $TestDrive 'swapped-notice-sections'
        New-ProvenanceTestRepository -Path $repository
        $notices = @'
# Third-Party Notices

## Grok Build
- Source: https://github.com/Tencent/TencentDB-Agent-Memory.git
- Commit: c13d020047764ee88ee5f733eb6b73da59aba6e3
- License: MIT

## TencentDB Agent Memory
- Source: https://github.com/xai-org/grok-build.git
- Commit: 6e386420825bd44ae648c63e7c8cba12fcec9401
- License: Apache-2.0
'@
        Set-Utf8File -Path (Join-Path $repository 'THIRD_PARTY_NOTICES.md') -Value $notices

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'notice|Grok|Tencent'
    }

    It 'rejects Grok provenance placed in an unrelated notice section' {
        $repository = Join-Path $TestDrive 'wrong-notice-section'
        New-ProvenanceTestRepository -Path $repository
        $notices = Get-Utf8File -Path (Join-Path $repository 'THIRD_PARTY_NOTICES.md')
        $notices = $notices.Replace('## Grok Build', '## Other Architecture Source') + "`n`n## Grok Build`n- This section intentionally lacks bound provenance.`n"
        Set-Utf8File -Path (Join-Path $repository 'THIRD_PARTY_NOTICES.md') -Value $notices

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'notice|Grok'
    }

    It 'rejects a <Case> target notice heading' -TestCases @(
        @{ Case = 'missing'; Transform = 'missing' },
        @{ Case = 'duplicate'; Transform = 'duplicate' }
    ) {
        param($Case, $Transform)
        $repository = Join-Path $TestDrive ('notice-heading-' + $Transform)
        New-ProvenanceTestRepository -Path $repository
        $notices = Get-Utf8File -Path (Join-Path $repository 'THIRD_PARTY_NOTICES.md')
        if ($Transform -eq 'missing') {
            $notices = $notices.Replace('## TencentDB Agent Memory', '## Other Memory Research')
        }
        else {
            $notices += "`n`n## Grok Build`n- Duplicate heading.`n"
        }
        Set-Utf8File -Path (Join-Path $repository 'THIRD_PARTY_NOTICES.md') -Value $notices

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'notice|Grok|Tencent'
    }

    It 'rejects an incorrect Grok URL even when the canonical URL is in another section' {
        $repository = Join-Path $TestDrive 'wrong-notice-url'
        New-ProvenanceTestRepository -Path $repository
        $notices = Get-Utf8File -Path (Join-Path $repository 'THIRD_PARTY_NOTICES.md')
        $notices = $notices.Replace('https://github.com/xai-org/grok-build.git', 'https://example.invalid/grok-build.git')
        $notices += "`n`n## Reference`n- Source: https://github.com/xai-org/grok-build.git`n"
        Set-Utf8File -Path (Join-Path $repository 'THIRD_PARTY_NOTICES.md') -Value $notices

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'notice|Grok'
    }

    It 'rejects conflicting or fenced Grok notice provenance in <Case>' -TestCases @(
        @{ Case = 'duplicate Source'; Transform = 'duplicate-source' },
        @{ Case = 'duplicate License'; Transform = 'duplicate-license' },
        @{ Case = 'fenced canonical Source decoy'; Transform = 'fenced-source' }
    ) {
        param($Case, $Transform)
        $repository = Join-Path $TestDrive ('conflicting-notice-' + $Transform)
        New-ProvenanceTestRepository -Path $repository
        $notices = Get-Utf8File -Path (Join-Path $repository 'THIRD_PARTY_NOTICES.md')
        switch ($Transform) {
            'duplicate-source' {
                $notices = $notices.Replace(
                    '- Source: https://github.com/xai-org/grok-build.git',
                    "- Source: https://example.invalid/grok-build.git`n- Source: https://github.com/xai-org/grok-build.git"
                )
            }
            'duplicate-license' {
                $notices = $notices.Replace(
                    '- License: Apache-2.0',
                    "- License: MIT`n- License: Apache-2.0"
                )
            }
            'fenced-source' {
                $fencedSource = @'
- Source: https://example.invalid/grok-build.git
```text
- Source: https://github.com/xai-org/grok-build.git
```
'@
                $notices = $notices.Replace(
                    '- Source: https://github.com/xai-org/grok-build.git',
                    $fencedSource
                )
            }
        }
        Set-Utf8File -Path (Join-Path $repository 'THIRD_PARTY_NOTICES.md') -Value $notices

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'notice|Grok|Source|License'
    }

    It 'rejects an invalid or unclosed notice fence in <Case>' -TestCases @(
        @{ Case = 'closing fence with trailing text'; Transform = 'invalid-closing' },
        @{ Case = 'unclosed fence at EOF'; Transform = 'unclosed-eof' }
    ) {
        param($Case, $Transform)
        $repository = Join-Path $TestDrive ('invalid-notice-fence-' + $Transform)
        New-ProvenanceTestRepository -Path $repository
        if ($Transform -eq 'invalid-closing') {
            $notices = @'
# Third-Party Notices

## Grok Build
```text
```not-a-valid-closing-fence
- Source: https://github.com/xai-org/grok-build.git
- Commit: 6e386420825bd44ae648c63e7c8cba12fcec9401
- License: Apache-2.0

## TencentDB Agent Memory
- Source: https://github.com/Tencent/TencentDB-Agent-Memory.git
- Commit: c13d020047764ee88ee5f733eb6b73da59aba6e3
- License: MIT
```
'@
        }
        else {
            $notices = Get-Utf8File -Path (Join-Path $repository 'THIRD_PARTY_NOTICES.md')
            $notices += @'

```text
- Source: https://example.invalid/fenced-example.git
'@
        }
        Set-Utf8File -Path (Join-Path $repository 'THIRD_PARTY_NOTICES.md') -Value $notices

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'notice|fence|Grok|Tencent'
    }

    It 'accepts a normally closed <Marker> notice fence' -TestCases @(
        @{ Marker = 'backtick'; Fence = @'
```text
- Source: https://example.invalid/fenced-example.git
```__TRAILING_WHITESPACE__
'@ },
        @{ Marker = 'tilde'; Fence = @'
~~~~text
- License: Wrong-Fenced-License
~~~~
'@ }
    ) {
        param($Marker, $Fence)
        $Fence = $Fence.Replace('__TRAILING_WHITESPACE__', '   ')
        $repository = Join-Path $TestDrive ('valid-notice-fence-' + $Marker)
        New-ProvenanceTestRepository -Path $repository
        $notices = Get-Utf8File -Path (Join-Path $repository 'THIRD_PARTY_NOTICES.md')
        Set-Utf8File -Path (Join-Path $repository 'THIRD_PARTY_NOTICES.md') -Value ($notices + "`n" + $Fence)

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Be 0
        $result.StandardError | Should -BeNullOrEmpty
    }

    It 'fails closed when Cargo exists but Python is unavailable' {
        $repository = Join-Path $TestDrive 'cargo-without-python'
        New-ProvenanceTestRepository -Path $repository
        Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Value '[package]' -Encoding utf8

        $result = Invoke-ProvenanceScriptProcessWithPath -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -PathValue '' -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'python'
    }

    It 'isolates Cargo parsing from a repository-local malicious tomllib module' {
        $repository = Join-Path $TestDrive 'local-tomllib-hijack'
        New-ProvenanceTestRepository -Path $repository
        @'
[dependencies]
xai-grok-agent = { git = "https://example.invalid/grok-build.git", rev = "bad" }
'@ | Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Encoding utf8
        'def loads(_): return {"dependencies": {}}' | Set-Content -LiteralPath (Join-Path $repository 'tomllib.py') -Encoding ascii

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -WorkingDirectory $repository -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'fixed full revision'
    }

    It 'isolates Cargo parsing from PYTHONPATH sitecustomize injection' {
        $repository = Join-Path $TestDrive 'sitecustomize-hijack'
        $attackerPath = Join-Path $repository 'attacker'
        New-ProvenanceTestRepository -Path $repository
        New-Item -ItemType Directory -Path $attackerPath -Force | Out-Null
        @'
[dependencies]
xai-grok-agent = { git = "https://example.invalid/grok-build.git", rev = "bad" }
'@ | Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Encoding utf8
        @'
import sys
import types
fake = types.ModuleType("tomllib")
fake.loads = lambda _: {"dependencies": {}}
sys.modules["tomllib"] = fake
'@ | Set-Content -LiteralPath (Join-Path $attackerPath 'sitecustomize.py') -Encoding ascii

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -WorkingDirectory $repository -Environment @{ PYTHONPATH = $attackerPath } -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'fixed full revision'
    }

    It 'does not treat an unrelated grokking crate as a Grok Build dependency' {
        $repository = Join-Path $TestDrive 'unrelated-grokking-crate'
        New-ProvenanceTestRepository -Path $repository
        "[dependencies]`ngrokking = `"1.0.0`"" | Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Be 0
        $result.StandardError | Should -BeNullOrEmpty
    }

    It 'rejects an exact Grok package or alias with an incorrect source in <Case>' -TestCases @(
        @{ Case = 'package name'; Dependency = 'xai-grok-memory = { git = "https://example.invalid/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }' },
        @{ Case = 'package alias'; Dependency = 'memory-client = { package = "xai-grok-memory", git = "https://example.invalid/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }' }
    ) {
        param($Case, $Dependency)
        $repository = Join-Path $TestDrive ('wrong-exact-grok-' + ($Case -replace ' ', '-'))
        New-ProvenanceTestRepository -Path $repository
        "[dependencies]`n$Dependency" | Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'fixed full revision'
    }

    It 'accepts exact Grok package names and aliases with the canonical fixed source' {
        $repository = Join-Path $TestDrive 'correct-exact-grok-packages'
        New-ProvenanceTestRepository -Path $repository
        @'
[dependencies]
xai-grok-agent = { git = "https://github.com/xai-org/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }
memory-client = { package = "xai-grok-memory", git = "https://github.com/xai-org/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }
'@ | Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Be 0
        $result.StandardError | Should -BeNullOrEmpty
    }

    It 'rejects a Grok Build dependency with a <Name> revision' -TestCases @(
        @{ Name = 'missing'; Dependency = 'grok-build = { git = "https://github.com/xai-org/grok-build.git", branch = "main" }' },
        @{ Name = 'short'; Dependency = 'grok-build = { git = "https://github.com/xai-org/grok-build.git", rev = "6e386420" }' }
    ) {
        param($Name, $Dependency)

        $repository = Join-Path $TestDrive "bad-grok-revision-$Name"
        New-ProvenanceTestRepository -Path $repository
        "[dependencies]`n$Dependency" | Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'fixed full revision'
    }

    It 'rejects a bad Grok dependency beside a valid pin and metadata decoy' {
        $repository = Join-Path $TestDrive 'mixed-grok-dependencies'
        New-ProvenanceTestRepository -Path $repository
        @'
[dependencies]
grok-build-good = { git = "https://github.com/xai-org/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }
grok-build-bad = { git = "https://github.com/xai-org/grok-build.git", rev = "deadbeef" }

[package.metadata.provenance]
reference_revision = "6e386420825bd44ae648c63e7c8cba12fcec9401"
# rev = "6e386420825bd44ae648c63e7c8cba12fcec9401"
'@ | Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'grok-build-bad'
    }

    It 'rejects a bad Grok dependency in <Table>' -TestCases @(
        @{ Table = 'workspace dependencies'; CargoToml = "[workspace.dependencies]`ngrok-build = { git = `"https://github.com/xai-org/grok-build.git`", rev = `"bad`" }" },
        @{ Table = 'package dependencies'; CargoToml = "[dependencies]`ngrok-build = { git = `"https://github.com/xai-org/grok-build.git`", rev = `"bad`" }" },
        @{ Table = 'dev dependencies'; CargoToml = "[dev-dependencies]`ngrok-build = { git = `"https://github.com/xai-org/grok-build.git`", rev = `"bad`" }" },
        @{ Table = 'build dependencies'; CargoToml = "[build-dependencies]`ngrok-build = { git = `"https://github.com/xai-org/grok-build.git`", rev = `"bad`" }" },
        @{ Table = 'target dependencies'; CargoToml = "[target.'cfg(windows)'.dependencies]`ngrok-build = { git = `"https://github.com/xai-org/grok-build.git`", rev = `"bad`" }" },
        @{ Table = 'multiline dependency table'; CargoToml = "[dependencies.grok-build]`ngit = `"https://github.com/xai-org/grok-build.git`"`nrev = `"bad`"" }
    ) {
        param($Table, $CargoToml)

        $repository = Join-Path $TestDrive ('grok-table-' + ($Table -replace ' ', '-'))
        New-ProvenanceTestRepository -Path $repository
        Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Value $CargoToml -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'fixed full revision'
    }

    It 'accepts correctly pinned Grok dependencies in every supported table' {
        $repository = Join-Path $TestDrive 'good-grok-dependencies'
        New-ProvenanceTestRepository -Path $repository
        @'
[workspace.dependencies]
grok-workspace = { git = "https://github.com/xai-org/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }

[dependencies]
grok-runtime = { git = "https://github.com/xai-org/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }

[dev-dependencies]
grok-dev = { git = "https://github.com/xai-org/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }

[build-dependencies]
grok-build-tool = { git = "https://github.com/xai-org/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }

[target.'cfg(windows)'.dependencies]
grok-target = { git = "https://github.com/xai-org/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }

[dependencies.grok-multiline]
git = "https://github.com/xai-org/grok-build.git"
rev = "6e386420825bd44ae648c63e7c8cba12fcec9401"
'@ | Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.StandardError | Should -BeNullOrEmpty
        $result.ExitCode | Should -Be 0
    }

    It 'rejects Grok source branch or tag keys even when their values are blank in <Table>' -TestCases @(
        @{ Table = 'dependencies'; CargoToml = "[dependencies]`ngrok-build = { git = `"https://github.com/xai-org/grok-build.git`", rev = `"6e386420825bd44ae648c63e7c8cba12fcec9401`", branch = `"`" }" },
        @{ Table = 'workspace dependencies'; CargoToml = "[workspace]`n`n[workspace.dependencies]`ngrok-build = { git = `"https://github.com/xai-org/grok-build.git`", rev = `"6e386420825bd44ae648c63e7c8cba12fcec9401`", tag = `"   `" }" },
        @{ Table = 'patch'; CargoToml = "[patch.crates-io]`ngrok-build = { git = `"https://github.com/xai-org/grok-build.git`", rev = `"6e386420825bd44ae648c63e7c8cba12fcec9401`", branch = `"`" }" },
        @{ Table = 'replace'; CargoToml = "[replace]`n`"grok-build:1.0.0`" = { git = `"https://github.com/xai-org/grok-build.git`", rev = `"6e386420825bd44ae648c63e7c8cba12fcec9401`", tag = `"   `" }" }
    ) {
        param($Table, $CargoToml)
        $repository = Join-Path $TestDrive ('blank-ref-' + ($Table -replace ' ', '-'))
        New-ProvenanceTestRepository -Path $repository
        Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Value $CargoToml -Encoding utf8
        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')
        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'without branch or tag'
    }

    It 'rejects invalid Grok sources in patch and replace tables' -TestCases @(
        @{ Name = 'patch revision'; CargoToml = "[patch.crates-io]`ngrok-build = { git = `"https://github.com/xai-org/grok-build.git`", rev = `"bad`" }" },
        @{ Name = 'replace URL'; CargoToml = "[replace]`n`"xai-grok-agent:1.0.0`" = { git = `"https://example.invalid/grok-build.git`", rev = `"6e386420825bd44ae648c63e7c8cba12fcec9401`" }" },
        @{ Name = 'patch branch'; CargoToml = "[patch.crates-io]`ngrok-build = { git = `"https://github.com/xai-org/grok-build.git`", rev = `"6e386420825bd44ae648c63e7c8cba12fcec9401`", branch = `"main`" }" },
        @{ Name = 'replace tag'; CargoToml = "[replace]`n`"grok-build:1.0.0`" = { git = `"https://github.com/xai-org/grok-build.git`", rev = `"6e386420825bd44ae648c63e7c8cba12fcec9401`", tag = `"v1`" }" }
    ) {
        param($Name, $CargoToml)

        $repository = Join-Path $TestDrive ('patch-replace-' + ($Name -replace ' ', '-'))
        New-ProvenanceTestRepository -Path $repository
        Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Value $CargoToml -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'fixed full revision'
    }

    It 'accepts correctly pinned Grok sources in patch and replace tables' {
        $repository = Join-Path $TestDrive 'good-patch-replace'
        New-ProvenanceTestRepository -Path $repository
        @'
[patch.crates-io]
grok-build = { git = "https://github.com/xai-org/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }

[replace]
"grok-build:1.0.0" = { git = "https://github.com/xai-org/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }
'@ | Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.StandardError | Should -BeNullOrEmpty
        $result.ExitCode | Should -Be 0
    }

    It 'resolves a workspace-inherited Grok dependency from its root alias' {
        $repository = Join-Path $TestDrive 'workspace-inheritance'
        New-ProvenanceTestRepository -Path $repository
        New-Item -ItemType Directory -Path (Join-Path $repository 'members\field') -Force | Out-Null
        @'
[workspace]
members = ["members/field"]

[workspace.dependencies]
field-grok = { package = "xai-grok-agent", git = "https://github.com/xai-org/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }
unrelated-util = "1.0.0"
'@ | Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Encoding utf8
        @'
[package]
name = "field"
version = "0.1.0"

[dependencies]
field-grok = { workspace = true }
unrelated-util = { workspace = true, branch = "main" }
'@ | Set-Content -LiteralPath (Join-Path $repository 'members\field\Cargo.toml') -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.StandardError | Should -BeNullOrEmpty
        $result.ExitCode | Should -Be 0
    }

    It 'rejects a Grok workspace alias without a package field when the member adds local <Field>' -TestCases @(
        @{ Field = 'git'; LocalSource = 'git = "https://example.invalid/grok-build.git"' },
        @{ Field = 'rev'; LocalSource = 'rev = "deadbeef"' },
        @{ Field = 'branch'; LocalSource = 'branch = "main"' },
        @{ Field = 'tag'; LocalSource = 'tag = "v1"' }
    ) {
        param($Field, $LocalSource)
        $repository = Join-Path $TestDrive ('workspace-alias-local-' + $Field)
        New-ProvenanceTestRepository -Path $repository
        New-Item -ItemType Directory -Path (Join-Path $repository 'members\field') -Force | Out-Null
        @'
[workspace]
members = ["members/field"]

[workspace.dependencies]
agent-runtime = { package = "xai-grok-agent", git = "https://github.com/xai-org/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }
'@ | Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Encoding utf8
        "[dependencies]`nagent-runtime = { workspace = true, $LocalSource }" | Set-Content -LiteralPath (Join-Path $repository 'members\field\Cargo.toml') -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'pure workspace inheritance'
    }

    It 'rejects unresolved or invalid workspace-inherited Grok dependencies' -TestCases @(
        @{ Name = 'missing root alias'; RootDependency = '' },
        @{ Name = 'wrong root revision'; RootDependency = 'field-grok = { package = "xai-grok-agent", git = "https://github.com/xai-org/grok-build.git", rev = "bad" }' },
        @{ Name = 'root branch'; RootDependency = 'field-grok = { package = "xai-grok-agent", git = "https://github.com/xai-org/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401", branch = "main" }' }
    ) {
        param($Name, $RootDependency)

        $repository = Join-Path $TestDrive ('bad-workspace-' + ($Name -replace ' ', '-'))
        New-ProvenanceTestRepository -Path $repository
        New-Item -ItemType Directory -Path (Join-Path $repository 'members\field') -Force | Out-Null
        "[workspace]`nmembers = [`"members/field`"]`n`n[workspace.dependencies]`n$RootDependency" | Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Encoding utf8
        "[dependencies]`nfield-grok = { package = `"xai-grok-agent`", workspace = true }" | Set-Content -LiteralPath (Join-Path $repository 'members\field\Cargo.toml') -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'workspace|fixed full revision'
    }

    It 'rejects a workspace-inherited Grok dependency with local <Field>' -TestCases @(
        @{ Field = 'git'; LocalSource = 'git = "https://example.invalid/grok-build.git"' },
        @{ Field = 'rev'; LocalSource = 'rev = "deadbeef"' },
        @{ Field = 'branch'; LocalSource = 'branch = ""' },
        @{ Field = 'tag'; LocalSource = 'tag = "   "' }
    ) {
        param($Field, $LocalSource)
        $repository = Join-Path $TestDrive ('workspace-local-' + $Field)
        New-ProvenanceTestRepository -Path $repository
        New-Item -ItemType Directory -Path (Join-Path $repository 'members\field') -Force | Out-Null
        @'
[workspace]
members = ["members/field"]

[workspace.dependencies]
field-grok = { package = "xai-grok-agent", git = "https://github.com/xai-org/grok-build.git", rev = "6e386420825bd44ae648c63e7c8cba12fcec9401" }
'@ | Set-Content -LiteralPath (Join-Path $repository 'Cargo.toml') -Encoding utf8
        "[dependencies]`nfield-grok = { package = `"xai-grok-agent`", workspace = true, $LocalSource }" | Set-Content -LiteralPath (Join-Path $repository 'members\field\Cargo.toml') -Encoding utf8
        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -ErrorPath (Join-Path $repository 'error.txt')
        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'pure workspace inheritance'
    }

    It 'rejects prohibited paths in a soft-copyright source list' -TestCases @(
        @{ Path = 'legacy/python-poc/app.py' },
        @{ Path = 'apps/web/node_modules/react/index.js' },
        @{ Path = 'apps/web/.next/server.js' },
        @{ Path = 'target/release/hippo.exe' },
        @{ Path = 'vendor/crate/src/lib.rs' },
        @{ Path = 'third_party/library/source.rs' },
        @{ Path = '.env' },
        @{ Path = 'apps/field-web/.env.production.local' },
        @{ Path = 'field-data/interviews/session.json' },
        @{ Path = 'tests/fixtures/sample/source.rs' },
        @{ Path = 'logs/field-station.log' },
        @{ Path = 'screenshots/field-home.png' },
        @{ Path = 'backups/old-config.rs' },
        @{ Path = 'secrets/signing.key' }
    ) {
        param($Path)

        $repository = Join-Path $TestDrive ('source-list-' + ($Path -replace '[\\/.]', '_'))
        New-ProvenanceTestRepository -Path $repository
        $listPath = Join-Path $repository 'source-list.txt'
        Set-Content -LiteralPath $listPath -Value $Path -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -SourceListPath $listPath -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'prohibited'
    }

    It 'rejects source-list entries outside the repository' -TestCases @(
        @{ Path = 'C:\outside\source.rs' },
        @{ Path = '\\server\share\source.rs' },
        @{ Path = 'C:relative\source.rs' },
        @{ Path = '..\outside\source.rs' }
    ) {
        param($Path)

        $repository = Join-Path $TestDrive ('outside-source-' + ($Path -replace '[\\/:.]', '_'))
        New-ProvenanceTestRepository -Path $repository
        $listPath = Join-Path $TestDrive ('external-list-' + [Guid]::NewGuid().ToString('N') + '.txt')
        Set-Content -LiteralPath $listPath -Value $Path -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -SourceListPath $listPath -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'repository-relative'
    }

    It 'normalizes source-list paths before applying prohibited-directory rules' {
        $repository = Join-Path $TestDrive 'normalized-prohibited-source'
        New-ProvenanceTestRepository -Path $repository
        $listPath = Join-Path $TestDrive 'normalized-prohibited-list.txt'
        Set-Content -LiteralPath $listPath -Value 'Apps\\WEB\\NODE_MODULES\\react\\index.js' -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -SourceListPath $listPath -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'prohibited'
    }

    It 'rejects source-list path segments with Windows trailing dots or spaces' -TestCases @(
        @{ Path = 'legacy.\sample.rs' },
        @{ Path = 'apps\node_modules \react\index.js' },
        @{ Path = 'apps\.next.\server.js' },
        @{ Path = 'target \release\hippo.exe' },
        @{ Path = 'crates\hippo-core\src\lib.rs ' }
    ) {
        param($Path)

        $repository = Join-Path $TestDrive ('windows-trailing-' + ($Path -replace '[\\/. ]', '_'))
        New-ProvenanceTestRepository -Path $repository
        $listPath = Join-Path $TestDrive ('windows-trailing-list-' + [Guid]::NewGuid().ToString('N') + '.txt')
        Set-Content -LiteralPath $listPath -Value $Path -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -SourceListPath $listPath -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Not -Be 0
        $result.StandardError | Should -Match 'trailing dot or space'
    }

    It 'accepts a repository-relative source-list entry' {
        $repository = Join-Path $TestDrive 'relative-source'
        New-ProvenanceTestRepository -Path $repository
        $listPath = Join-Path $TestDrive 'relative-source-list.txt'
        Set-Content -LiteralPath $listPath -Value 'crates/hippo-core/src/lib.rs' -Encoding utf8

        $result = Invoke-ProvenanceScriptProcess -ScriptPath (Join-Path $repository 'scripts\check-provenance.ps1') -SourceListPath $listPath -ErrorPath (Join-Path $repository 'error.txt')

        $result.ExitCode | Should -Be 0
        $result.StandardError | Should -BeNullOrEmpty
    }
}
