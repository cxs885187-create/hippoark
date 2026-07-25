# Third-Party Notices

This file records third-party architecture and dependency provenance. Third-party code is not represented as self-developed source code.

## Grok Build

- Source: https://github.com/xai-org/grok-build.git
- Fixed commit: `6e386420825bd44ae648c63e7c8cba12fcec9401`
- License: Apache-2.0
- Intended use: a future Rust dependency for constrained agent orchestration, only when the Cargo dependency is pinned to this exact commit.
- Not adopted: source code is not copied into this repository, and no unpinned branch, tag, or revision is allowed.

## TencentDB Agent Memory

- Source: https://github.com/Tencent/TencentDB-Agent-Memory.git
- Fixed research baseline: `c13d020047764ee88ee5f733eb6b73da59aba6e3`
- License: MIT
- Adopted scope: data-model and memory-algorithm ideas are independently implemented and documented.
- Not adopted: OpenClaw/Hermes adapter code and generic Persona Prompts are not copied, adapted, or included in the V1 production source.
