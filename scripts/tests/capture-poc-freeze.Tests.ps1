Describe 'capture-poc-freeze.ps1' {
    BeforeAll {
        function Invoke-FreezeScriptProcess {
            param(
                [Parameter(Mandatory = $true)][string]$ScriptPath,
                [Parameter(Mandatory = $true)][string]$OutputPath,
                [Parameter(Mandatory = $true)][string]$ErrorPath
            )

            & powershell.exe -NoProfile -File $ScriptPath -OutputPath $OutputPath 2> $ErrorPath
            [pscustomobject]@{
                ExitCode = $LASTEXITCODE
                StandardError = if (Test-Path -LiteralPath $ErrorPath) { Get-Content -Raw $ErrorPath } else { '' }
            }
        }

        function New-FreezeTestRepository {
            param([Parameter(Mandatory = $true)][string]$Path)

            New-Item -ItemType Directory -Path (Join-Path $Path 'scripts') -Force | Out-Null
            New-Item -ItemType Directory -Path (Join-Path $Path 'backend') -Force | Out-Null
            Copy-Item "$PSScriptRoot\..\capture-poc-freeze.ps1" (Join-Path $Path 'scripts\capture-poc-freeze.ps1')
            Set-Content -LiteralPath (Join-Path $Path 'backend\main.py') -Value 'print("baseline")' -Encoding utf8
            git -C $Path init -q
            git -C $Path config user.email 'freeze-test@example.invalid'
            git -C $Path config user.name 'Freeze Test'
            git -C $Path add scripts/capture-poc-freeze.ps1 backend/main.py
            git -C $Path commit -qm 'baseline'
        }

        function Get-MigrationDecisionRows {
            param([Parameter(Mandatory = $true)][string]$Content)

            $sectionName = -join @(0x8fc1, 0x79fb, 0x51b3, 0x7b56 | ForEach-Object { [char]$_ })
            $sectionStart = $Content.IndexOf("## $sectionName", [StringComparison]::Ordinal)
            if ($sectionStart -lt 0) {
                throw 'Migration decision section is missing.'
            }

            $section = $Content.Substring($sectionStart + ("## $sectionName").Length)
            $nextSection = [regex]::Match($section, '(?m)^##\s+')
            if ($nextSection.Success) {
                $section = $section.Substring(0, $nextSection.Index)
            }

            $headerSkipped = $false
            $rows = @()
            foreach ($line in $section -split "`r?`n") {
                if ($line -notmatch '^\s*\|') {
                    continue
                }
                if (-not $headerSkipped) {
                    $headerSkipped = $true
                    continue
                }
                if ($line -match '^\s*\|\s*-+\s*\|\s*-+\s*\|\s*-+\s*\|\s*$') {
                    continue
                }

                $match = [regex]::Match($line, '^\s*\|\s*(?<object>[^|]+?)\s*\|\s*(?<decision>[^|]+?)\s*\|\s*(?<rule>[^|]+?)\s*\|\s*$')
                if (-not $match.Success) {
                    throw "Invalid migration decision row: $line"
                }
                $rows += [pscustomobject]@{
                    Object = $match.Groups['object'].Value.Trim()
                    Decision = $match.Groups['decision'].Value.Trim()
                    Rule = $match.Groups['rule'].Value.Trim()
                }
            }
            return $rows
        }

        function Assert-MigrationDecisionContract {
            param(
                [Parameter(Mandatory = $true)][string]$Content,
                [Parameter(Mandatory = $true)][System.Collections.IDictionary]$ExpectedMap
            )

            $rows = @(Get-MigrationDecisionRows -Content $Content)
            if ($rows.Count -ne 12) {
                throw "Expected 12 migration rows, found $($rows.Count)."
            }
            $actualObjects = @($rows.Object)
            $uniqueObjects = @($actualObjects | Select-Object -Unique)
            if ($uniqueObjects.Count -ne 12) {
                throw 'Migration objects must be unique.'
            }
            $difference = Compare-Object @($ExpectedMap.Keys | Sort-Object) @($uniqueObjects | Sort-Object)
            if ($difference) {
                throw 'Migration object set does not match the required inventory.'
            }
            foreach ($object in $ExpectedMap.Keys) {
                $row = @($rows | Where-Object { $_.Object -eq $object })
                if ($row.Count -ne 1 -or $row[0].Decision -ne $ExpectedMap[$object]) {
                    throw "Migration decision does not match for $object."
                }
                if ([string]::IsNullOrWhiteSpace($row[0].Rule)) {
                    throw "Migration rule is missing for $object."
                }
            }
        }

        function New-SyntheticMigrationInventory {
            param([Parameter(Mandatory = $true)][System.Collections.IDictionary]$ExpectedMap)

            $sectionName = -join @(0x8fc1, 0x79fb, 0x51b3, 0x7b56 | ForEach-Object { [char]$_ })
            $lines = @("## $sectionName", '| object | decision | rule |', '| --- | --- | --- |')
            foreach ($object in $ExpectedMap.Keys) {
                $lines += "|$object|$($ExpectedMap[$object])|rule|"
            }
            return ($lines + '## next') -join "`n"
        }

        function New-ExpectedMigrationDecisionMap {
            $mobileReleaseRecords = -join @(0x79fb, 0x52a8, 0x7aef, 0x53d1, 0x5e03, 0x8bb0, 0x5f55 | ForEach-Object { [char]$_ })
            $audioObjects = -join @(0x97f3, 0x9891, 0x5bf9, 0x8c61 | ForEach-Object { [char]$_ })
            $migrate = -join @(0x8fc1, 0x79fb | ForEach-Object { [char]$_ })
            $rebuild = -join @(0x4ece, 0x539f, 0x59cb, 0x4e8b, 0x5b9e, 0x91cd, 0x5efa | ForEach-Object { [char]$_ })
            $exclude = (-join @(0x4e0d, 0x8fdb, 0x5165 | ForEach-Object { [char]$_ })) + ' V1.0'

            return [ordered]@{
                Subject = $migrate
                Interaction = $migrate
                RecordingUploadSession = $exclude
                AssetSnapshot = $migrate
                'Working Memory' = $rebuild
                'Episodic Memory' = $rebuild
                'Semantic Memory' = $rebuild
                AgentRun = $exclude
                RiskEvent = $migrate
                ProviderConfig = $exclude
                $mobileReleaseRecords = $exclude
                $audioObjects = $migrate
            }
        }
    }

    It 'writes hashes without copying database contents into Git' {
        & "$PSScriptRoot\..\capture-poc-freeze.ps1" -OutputPath "$TestDrive\manifest.json"
        $manifest = Get-Content -Raw "$TestDrive\manifest.json" | ConvertFrom-Json
        $manifest.git_commit | Should -Not -BeNullOrEmpty
        $manifest.files.PSObject.Properties.Name | Should -Contain 'backend/main.py'
        $manifest.files.PSObject.Properties.Name | Should -Not -Contain 'data/hippo.db'
    }

    It 'writes repository hashes when invoked from the scripts directory' {
        & "$PSScriptRoot\..\capture-poc-freeze.ps1" -OutputPath "$TestDrive\root-manifest.json"
        Push-Location "$PSScriptRoot\.."
        try {
            & .\capture-poc-freeze.ps1 -OutputPath "$TestDrive\scripts-manifest.json"
        }
        finally {
            Pop-Location
        }

        $rootManifest = Get-Content -Raw "$TestDrive\root-manifest.json" | ConvertFrom-Json
        $manifest = Get-Content -Raw "$TestDrive\scripts-manifest.json" | ConvertFrom-Json
        $manifest.files.PSObject.Properties.Name | Should -Contain 'backend/main.py'
        $manifest.files.PSObject.Properties.Name.Count | Should -BeGreaterThan 0
        Compare-Object ($rootManifest.files.PSObject.Properties.Name | Sort-Object) ($manifest.files.PSObject.Properties.Name | Sort-Object) | Should -BeNullOrEmpty
        foreach ($property in $rootManifest.files.PSObject.Properties) {
            $manifest.files.($property.Name) | Should -Be $property.Value
        }
    }

    It 'returns a nonzero exit code and writes no manifest outside a Git repository' {
        $nonGitDirectory = Join-Path $TestDrive 'not a repository'
        $copiedScript = Join-Path $nonGitDirectory 'capture-poc-freeze.ps1'
        $outputPath = Join-Path $TestDrive 'non-git-manifest.json'
        $errorPath = Join-Path $TestDrive 'non-git-error.txt'
        New-Item -ItemType Directory -Path $nonGitDirectory | Out-Null
        Copy-Item "$PSScriptRoot\..\capture-poc-freeze.ps1" $copiedScript

        $process = Invoke-FreezeScriptProcess -ScriptPath $copiedScript -OutputPath $outputPath -ErrorPath $errorPath

        $process.ExitCode | Should -Not -Be 0
        Test-Path -LiteralPath $outputPath | Should -BeFalse
        $process.StandardError | Should -Match 'Unable to resolve the Git repository root'
    }

    It 'returns a nonzero exit code without a partial manifest when output cannot be written' {
        $outputPath = Join-Path $TestDrive 'missing directory\manifest.json'
        $errorPath = Join-Path $TestDrive 'output-error.txt'

        $process = Invoke-FreezeScriptProcess -ScriptPath "$PSScriptRoot\..\capture-poc-freeze.ps1" -OutputPath $outputPath -ErrorPath $errorPath

        $process.ExitCode | Should -Not -Be 0
        Test-Path -LiteralPath $outputPath | Should -BeFalse
        $process.StandardError | Should -Not -BeNullOrEmpty
    }

    It 'rejects an existing directory as the manifest output path without leaving a temporary file' {
        $outputPath = Join-Path $TestDrive 'manifest directory'
        $errorPath = Join-Path $TestDrive 'directory-output-error.txt'
        New-Item -ItemType Directory -Path $outputPath | Out-Null

        $process = Invoke-FreezeScriptProcess -ScriptPath "$PSScriptRoot\..\capture-poc-freeze.ps1" -OutputPath $outputPath -ErrorPath $errorPath

        $process.ExitCode | Should -Not -Be 0
        (Get-ChildItem -LiteralPath $outputPath -Filter '.poc-freeze-*.tmp').Count | Should -Be 0
        $process.StandardError | Should -Match 'directory'
    }

    It 'writes a manifest for a clean isolated repository' {
        $repository = Join-Path $TestDrive 'clean repository with spaces'
        $outputPath = Join-Path $repository 'manifest.json'
        $errorPath = Join-Path $repository 'error.txt'
        New-FreezeTestRepository -Path $repository

        $process = Invoke-FreezeScriptProcess -ScriptPath (Join-Path $repository 'scripts\capture-poc-freeze.ps1') -OutputPath $outputPath -ErrorPath $errorPath

        $process.ExitCode | Should -Be 0
        Test-Path -LiteralPath $outputPath | Should -BeTrue
    }

    It 'rejects <Name> tracked allowlist files' -TestCases @(
        @{ Name = 'modified'; Mutate = { param($repository) Set-Content -LiteralPath (Join-Path $repository 'backend\main.py') -Value 'print("modified")' -Encoding utf8 } },
        @{ Name = 'staged'; Mutate = { param($repository) Set-Content -LiteralPath (Join-Path $repository 'backend\main.py') -Value 'print("staged")' -Encoding utf8; git -C $repository add backend/main.py } },
        @{ Name = 'staged-index-with-clean-working-tree'; Mutate = { param($repository) Set-Content -LiteralPath (Join-Path $repository 'backend\main.py') -Value 'print("staged")' -Encoding utf8; git -C $repository add backend/main.py; Set-Content -LiteralPath (Join-Path $repository 'backend\main.py') -Value 'print("baseline")' -Encoding utf8 } },
        @{ Name = 'deleted'; Mutate = { param($repository) Remove-Item -LiteralPath (Join-Path $repository 'backend\main.py'); git -C $repository add -u } }
    ) {
        param($Name, $Mutate)

        $repository = Join-Path $TestDrive "repository with spaces $Name"
        $outputPath = Join-Path $repository 'manifest.json'
        $errorPath = Join-Path $repository 'error.txt'
        New-FreezeTestRepository -Path $repository
        & $Mutate $repository

        $process = Invoke-FreezeScriptProcess -ScriptPath (Join-Path $repository 'scripts\capture-poc-freeze.ps1') -OutputPath $outputPath -ErrorPath $errorPath

        $process.ExitCode | Should -Not -Be 0
        Test-Path -LiteralPath $outputPath | Should -BeFalse
        $process.StandardError | Should -Match 'clean'
    }

    It 'preserves the pre-Task-1 legacy file hashes in the committed baseline' {
        & "$PSScriptRoot\..\capture-poc-freeze.ps1" -OutputPath "$TestDrive\current-manifest.json"
        $baseline = Get-Content -Raw "$PSScriptRoot\..\..\docs\migration\poc-freeze-manifest.json" | ConvertFrom-Json
        $current = Get-Content -Raw "$TestDrive\current-manifest.json" | ConvertFrom-Json

        $baseline.git_commit | Should -Be '245c9ad4f21efc6e92ba0dc649b34a0b2cd786bf'
        $baselineProperties = @($baseline.files.PSObject.Properties)
        $baselineProperties.Count | Should -Be 53
        foreach ($property in $baselineProperties) {
            $current.files.($property.Name) | Should -Be $property.Value
        }
    }

    It 'records all migration decisions and the legacy validation baseline in Chinese' {
        $inventory = Get-Content -Raw -Encoding utf8 "$PSScriptRoot\..\..\docs\migration\current-poc-inventory.md"
        $expectedMap = New-ExpectedMigrationDecisionMap
        $pass = -join @(0x901a, 0x8fc7 | ForEach-Object { [char]$_ })
        $fail = -join @(0x5931, 0x8d25 | ForEach-Object { [char]$_ })
        $fullWidthColon = [char]0xff1a
        $backtick = [char]0x60

        Assert-MigrationDecisionContract -Content $inventory -ExpectedMap $expectedMap
        $inventory | Should -Match ("Python $backtick" + "compileall$backtick$fullWidthColon$pass")
        $inventory | Should -Match ("Next.js lint$fullWidthColon$pass")
        $inventory | Should -Match ("Next.js.*build$fullWidthColon$fail")
        $inventory | Should -Match '@/lib/runtime'
    }

    It 'rejects migration inventory mapping mutations while parsing compact pipe rows' {
        $expectedMap = New-ExpectedMigrationDecisionMap
        $inventory = New-SyntheticMigrationInventory -ExpectedMap $expectedMap
        $compactRows = @(Get-MigrationDecisionRows -Content $inventory)

        $compactRows.Count | Should -Be 12
        $compactRows[0].Object | Should -Be 'Subject'
        { Assert-MigrationDecisionContract -Content $inventory -ExpectedMap $expectedMap } | Should -Not -Throw

        $wrongProviderConfig = $inventory.Replace("|ProviderConfig|$($expectedMap['ProviderConfig'])|rule|", "|ProviderConfig|$($expectedMap['Subject'])|rule|")
        { Assert-MigrationDecisionContract -Content $wrongProviderConfig -ExpectedMap $expectedMap } | Should -Throw

        $extraObject = $inventory.Replace('## next', "|Extra|$($expectedMap['Subject'])|rule|`n## next")
        { Assert-MigrationDecisionContract -Content $extraObject -ExpectedMap $expectedMap } | Should -Throw

        $duplicateObject = $inventory.Replace('## next', "|Subject|$($expectedMap['Subject'])|rule|`n## next")
        { Assert-MigrationDecisionContract -Content $duplicateObject -ExpectedMap $expectedMap } | Should -Throw
    }
}
