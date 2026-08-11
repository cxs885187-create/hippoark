# Task 25 handoff：授权导出、整站撤回、备份与恢复

日期：2026-08-11  
分支：`codex/field-station-v1`  
工作区：`C:\Users\Cxs07\.config\superpowers\worktrees\hippo_ark_poc\field-station-v1`

## 最终提交

- Task 25 功能提交：`90785ddaced0b288ebeeb7e7f697421f9002c40b`
- 原始 Task 25 提交 `7aac8985e10b7640d8a92b9593a9624650b76e73` 已被 amend；amend 内容为备份归档 AES-GCM nonce 从 manifest 派生改为每次随机生成。

提交信息：

```text
feat: add authorized export and recovery
```

## 已完成范围

- 新增 `crates/hippo-export`：
  - 按用途授权导出 allowlist；
  - family / competition 导出排除原始音频、内部 prompt、内部日志和未授权第三方材料；
  - 整站撤回编排，失败时保持 subject 不可见并进入人工补救；
  - 加密备份归档；
  - 恢复前校验 hash，Memory 以重建方式恢复，完整性通过后才切换 active data pointer。
- Field Web `/data` 从静态页面升级为数据治理操作页：
  - `ExportPanel`
  - `BackupPanel`
- `.gitignore` 已在本任务中修正：从宽泛 `data/` 改为 `/data/`，保证 `apps/field-web/src/features/data` 可被跟踪，同时继续忽略根目录真实数据。

## 关键安全决策

备份归档使用 AES-GCM。原实现曾从 manifest 派生 nonce；这会导致同一 manifest 在重复备份时复用 nonce。最终实现改为通过 `getrandom::fill` 生成 12 字节随机 nonce，并将 nonce 写入备份归档元数据。

这项修改只影响 Rust 备份逻辑和依赖声明，不影响前端行为。

## 门禁结果

- `rustfmt.exe --check crates\hippo-export\src\lib.rs crates\hippo-export\src\export.rs crates\hippo-export\src\withdrawal.rs crates\hippo-export\src\backup.rs crates\hippo-export\src\restore.rs`：通过
- `cargo test -p hippo-export -p legacy-migrator -p hippo-assets -p hippo-analytics`：通过
  - `hippo-export` 授权导出测试：4/4 通过
  - `hippo-export` 备份恢复测试：2/2 通过
  - `legacy-migrator` 迁移核对测试：4/4 通过
  - `hippo-assets` 证据规则测试：5/5 通过
  - `hippo-analytics` 语言观察测试：4/4 通过
- `npm --prefix apps/field-web test`：38/38 通过
- `npm --prefix apps/field-web run lint`：通过
- `npm --prefix apps/field-web run build`：通过
- `git diff --check`：通过
- Task 25 路径敏感数据扫描：通过
  - 扫描路径：`crates/hippo-export`、`apps/field-web/src/app/data`、`apps/field-web/src/features/data`
  - 扫描项：个人身份字段、真实采集标记、私钥、OpenAI 风格密钥模式

## 未解决 Minor

- 暂无阻断项。
- 全仓库完整门禁尚未在 Task 25 后单独运行；这会作为 Task 26 的核心交付，由 `scripts/verify-v1.ps1` 统一收敛。

## Task 26 准确计划起点

下一步进入 `docs/superpowers/plans/2026-07-25-hippoark-field-station-v1-development-plan.md` 的 Task 26：

> 完成端到端、安全、耐久和发行验证。

Task 26 需要补齐：

- Playwright 完整旅程：
  - `apps/field-web/e2e/field-session.spec.ts`
  - `apps/field-web/e2e/offline-recovery.spec.ts`
- Rust 安全与耐久测试：
  - `apps/field-server/tests/cross_subject_security.rs`
  - `apps/field-server/tests/prompt_injection_security.rs`
  - `crates/hippo-evidence/tests/recording_crash.rs`
  - `crates/hippo-agent-runtime/tests/interaction_eval.rs`
- 统一验证、发行构建和比赛演示脚本：
  - `scripts/verify-v1.ps1`
  - `scripts/build-release.ps1`
  - `scripts/run-competition-demo.ps1`
- 单进程发行启动入口：
  - `apps/field-server/src/launcher.rs`
- 合成比赛演示数据：
  - `fixtures/synthetic/demo-session.json`
- 操作文档：
  - `docs/operations/installation.md`
  - `docs/operations/backup-and-restore.md`
  - `docs/operations/field-checklist.md`
  - `docs/operations/competition-demo.md`
- CI：
  - `.github/workflows/ci.yml`

Task 26 预期提交信息：

```text
test: add V1 release verification gate
```

## 数据与软著边界提醒

- 不提交真实采集数据、真实音频、个人身份字段、真实采集截图或含真实信息的日志。
- 真实 POC 数据库和真实音频继续留在 Git 外。
- 允许进入 Git 的测试数据仅限精确合成例外：
  - `fixtures/synthetic/legacy-poc.db`
  - `fixtures/synthetic/audio/legacy-turn-1.wav`
  - Task 26 即将新增的 `fixtures/synthetic/demo-session.json`
