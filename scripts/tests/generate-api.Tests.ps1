Describe 'generate-api.ps1' {
    BeforeAll {
        $script:RepositoryRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
        $script:GenerateApiScript = Join-Path $script:RepositoryRoot 'scripts\generate-api.ps1'
    }

    It 'pins openapi-typescript to a fixed version' {
        $scriptSource = Get-Content -Raw -LiteralPath $GenerateApiScript

        $scriptSource | Should -Match 'openapi-typescript@7\.6\.1'
        $scriptSource | Should -Not -Match 'openapi-typescript@latest'
    }

    It 'declares the committed OpenAPI and generated TypeScript targets' {
        $scriptSource = Get-Content -Raw -LiteralPath $GenerateApiScript

        $scriptSource | Should -Match 'docs[\\/]api[\\/]field-v1\.openapi\.json'
        $scriptSource | Should -Match 'apps[\\/]field-web[\\/]src[\\/]lib[\\/]generated[\\/]field-api\.ts'
    }
}
