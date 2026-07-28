# Third-Party Notices

This file records third-party architecture and dependency provenance. Third-party code is not represented as self-developed source code.

## Grok Build

- Source: https://github.com/xai-org/grok-build.git
- Fixed commit: `6e386420825bd44ae648c63e7c8cba12fcec9401`
- License: Apache-2.0
- Pinned workspace dependencies: `xai-chat-state`, `xai-grok-agent`, `xai-grok-memory`, `xai-tool-runtime`, and `xai-tool-types` are pinned to this exact commit in `Cargo.toml`.
- Adopted in V1 source: `crates/hippo-agent-runtime` uses `xai-tool-types` for Grok-compatible tool-description projection while keeping the final HippoArk tool schema under local control.
- Safety boundary: V1 does not instantiate Grok Build's full `AgentBuilder`, local filesystem backend, local terminal backend, MCP tooling, shell tools, web tools, or code-editing tools inside the elder interview runtime.
- Not adopted: source code is not copied into this repository, and no unpinned branch, tag, or revision is allowed. If later tasks adopt additional Grok Build crates at runtime, this notice must be updated with the exact crate names and scope.

## TencentDB Agent Memory

- Source: https://github.com/Tencent/TencentDB-Agent-Memory.git
- Fixed research baseline: `c13d020047764ee88ee5f733eb6b73da59aba6e3`
- License: MIT
- Adopted scope: data-model and memory-algorithm ideas are independently implemented and documented.
- Not adopted: OpenClaw/Hermes adapter code and generic Persona Prompts are not copied, adapted, or included in the V1 production source.
