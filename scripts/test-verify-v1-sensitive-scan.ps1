Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$scriptRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
$repositoryRoot = (Resolve-Path (Join-Path $scriptRoot '..')).Path
$verifyScript = Join-Path $scriptRoot 'verify-v1.ps1'

$tokens = $null
$parseErrors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile($verifyScript, [ref]$tokens, [ref]$parseErrors)
if ($parseErrors.Count -gt 0) {
    throw "Unable to parse verify-v1.ps1:`n$($parseErrors -join "`n")"
}

$sensitiveScanFunction = $ast.Find({
        param($node)
        $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and
        $node.Name -eq 'Assert-NoSensitiveTrackedArtifacts'
    }, $true)
if ($null -eq $sensitiveScanFunction) {
    throw 'Assert-NoSensitiveTrackedArtifacts was not found in verify-v1.ps1.'
}

. ([scriptblock]::Create($sensitiveScanFunction.Extent.Text))

$tempParent = [System.IO.Path]::GetTempPath()
$tempRepository = Join-Path $tempParent "hippoark-sensitive-scan-test-$([System.Guid]::NewGuid().ToString('N'))"
New-Item -ItemType Directory -Path $tempRepository | Out-Null

try {
    Push-Location $tempRepository
    try {
        git init | Out-Null
        git config user.email 'hippoark-test@example.invalid'
        git config user.name 'HippoArk Test'
        git config core.autocrlf false

        @'
# Example configuration

# SILICONFLOW_API_KEY=sk-your-actual-key-here
'@ | Set-Content -LiteralPath 'README.md' -NoNewline -Encoding UTF8
        git add README.md

        Assert-NoSensitiveTrackedArtifacts -RepositoryRoot $tempRepository

        $realLookingSecret = 'sk-' + 'abcdefghijklmnopqrstuvwxyz123456'
        @"
# Accidental real-looking token

SILICONFLOW_API_KEY=$realLookingSecret
"@ | Set-Content -LiteralPath 'README.md' -NoNewline -Encoding UTF8
        git add README.md

        $blockedRealToken = $false
        try {
            Assert-NoSensitiveTrackedArtifacts -RepositoryRoot $tempRepository
        }
        catch {
            if ($_.Exception.Message -match 'Potential secret-like token') {
                $blockedRealToken = $true
            }
            else {
                throw
            }
        }

        if (-not $blockedRealToken) {
            throw 'Sensitive scan failed to block a real-looking sk token.'
        }
    }
    finally {
        Pop-Location
    }
}
finally {
    $resolvedTempRepository = Resolve-Path -LiteralPath $tempRepository -ErrorAction SilentlyContinue
    if ($resolvedTempRepository -and $resolvedTempRepository.Path.StartsWith($tempParent, [System.StringComparison]::OrdinalIgnoreCase)) {
        Remove-Item -LiteralPath $resolvedTempRepository.Path -Recurse -Force
    }
}

Write-Host 'verify-v1 sensitive scan tests passed.'
