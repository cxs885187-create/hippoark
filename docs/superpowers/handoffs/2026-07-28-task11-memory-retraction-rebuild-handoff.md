# HippoArk Task 11 交接摘要：Memory 撤回与确定性重建

日期：2026-07-28  
工作区：`C:\Users\Cxs07\.config\superpowers\worktrees\hippo_ark_poc\field-station-v1`  
分支：`codex/field-station-v1`

## 一句话结论

Task 11 已完成 `hippo-memory` 的 source-segment 级撤回、无正文墓碑、残留扫描、L2/L3 `ready` 读取门，以及外部计划驱动的确定性重建。

## 最终提交

- Task 11 实现提交：`19485b34ebbeaf4226c3b74ed967a2c98f4e485b`
- 提交信息：`feat: add memory retraction and rebuild`

## 已通过门禁

- `cargo test -p hippo-memory --test retraction --test rebuild`：通过。
- `cargo test -p hippo-memory`：通过。

备注：SQLCipher 错误密钥测试会输出 `hmac check failed`，这是预期负向测试日志，不代表门禁失败。

## 已落地能力

- schema v4。
- 按 `source_segment_id` 撤回 source segment。
- 撤回后写入无正文 tombstone，避免保留被撤回正文。
- 撤回残留扫描，防止被撤回内容仍存在于派生层。
- L2/L3 新增并使用 `rebuild_status`。
- 新增 `memory_rebuild_targets`，记录 source 到待重建目标的映射。
- 引入外部 `MemoryRebuildPlan`，用确定性计划驱动 L2/L3 重建。
- L0 查询过滤 tombstone。
- L2/L3 读取侧只暴露 `rebuild_status = 'ready'` 的派生记忆。

## 架构决策

- 撤回边界采用 `source_segment_id`，不是 `l0_id`。
- `memory.db` 被视为可重建派生库；重建不从旧 `memory.db` 自举。
- 重建输入来自外部 `MemoryRebuildPlan`，应由已批准 turns 和固定模型输出组成。
- 撤回后相关 L2/L3 投影标记为 `rebuilding`，读取侧只暴露 `ready`。
- 真实 ledger adapter 后续必须保证 rebuild plan 只包含已批准、未撤回的 turns。

## 未解决 Minor / 后续注意

- `clear_subject_projection()` 当前按 subject 清空投影再重建，符合 V1 “Memory 可重建”原则；如果后续需要局部重建，要另开窄范围重建设计。
- worktree 内有未跟踪构建产物 `target/`，不要 stage。
- 本机 SQLCipher/OpenSSL 构建需要完整 Perl；Git 自带 Perl 不完整，当前使用 Strawberry Perl portable。

本机测试前建议设置：

```powershell
$env:OPENSSL_SRC_PERL='C:\Users\Cxs07\.cache\hippoark-tools\strawberry-perl-5.42.2.1-64bit-portable\perl\bin\perl.exe'
```

## 下一步：Task 12 准确计划段落

进入 `docs/superpowers/plans/2026-07-25-hippoark-field-station-v1-development-plan.md` 的 Task 12：

> 建立 Grok Build 兼容性门和安全适配层。

Task 12 需要创建：

- `crates/hippo-agent-runtime/Cargo.toml`
- `crates/hippo-agent-runtime/src/lib.rs`
- `crates/hippo-agent-runtime/src/grok_adapter.rs`
- `crates/hippo-agent-runtime/src/deny_io.rs`
- `crates/hippo-agent-runtime/src/chat_state.rs`
- `crates/hippo-agent-runtime/tests/grok_compatibility.rs`
- `crates/hippo-agent-runtime/tests/forbidden_capabilities.rs`

Task 12 要点：

- 根 `Cargo.toml` 已固定 Grok Build rev：`6e386420825bd44ae648c63e7c8cba12fcec9401`。
- Interview Agent 定义必须满足：
  - `prompt_mode = full`
  - `inject_default_tools = false`
  - `discover_skills = false`
  - `agents_md = false`
  - `mcp_inheritance = none`
- 实现 Deny-All I/O：
  - `DenyAllFileSystem`
  - `DenyAllTerminalBackend`
  - 所有方法返回 permission denied
  - 不得使用 `LocalFs` 或 `LocalTerminalBackend`
- 最终 Tool Definition 名称只允许 `hippo.` 前缀。
- 显式禁止工具名包含：
  - `bash`
  - `shell`
  - `read_file`
  - `write_file`
  - `grep`
  - `web_search`
  - `web_fetch`
  - `task`
  - `apply_patch`
  - `git`
  - `lsp`
  - `mcp`
- 如果固定 Grok commit 无法构建完整 `AgentBuilder`，只允许在 `hippo-agent-runtime` 内回退到同一 Grok Build commit 的窄 crate，并在 `THIRD_PARTY_NOTICES.md` 记录实际使用。

Task 12 验证命令：

```powershell
$env:OPENSSL_SRC_PERL='C:\Users\Cxs07\.cache\hippoark-tools\strawberry-perl-5.42.2.1-64bit-portable\perl\bin\perl.exe'
C:\Users\Cxs07\.local\share\hippoark-rust\cargo\bin\cargo.exe test -p hippo-agent-runtime --test grok_compatibility --test forbidden_capabilities
```

Task 12 预期提交信息：

```text
feat: add hardened Grok runtime adapter
```
