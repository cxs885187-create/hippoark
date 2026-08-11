# Task 26 handoff：V1 发布验证门禁

日期：2026-08-11  
分支：`codex/field-station-v1`  
工作区：`C:\Users\Cxs07\.config\superpowers\worktrees\hippo_ark_poc\field-station-v1`

## 最终提交

- Task 26 功能提交：`d8fa982ce12c3e909eec31fa344bd90030305aeb`
- 提交信息：

```text
test: add V1 release verification gate
```

## 已完成范围

- 新增 V1 统一验证门禁：
  - `scripts/verify-v1.ps1`
  - `.github/workflows/ci.yml`
- 新增发布与演示脚本：
  - `scripts/build-release.ps1`
  - `scripts/run-competition-demo.ps1`
  - `scripts/test-release-package-smoke.ps1`
  - `scripts/test-verify-v1-sensitive-scan.ps1`
- 新增比赛演示合成数据：
  - `fixtures/synthetic/demo-session.json`
- 新增端到端覆盖：
  - `apps/field-web/e2e/field-session.spec.ts`
  - `apps/field-web/e2e/offline-recovery.spec.ts`
- 新增安全、耐久与行为评测：
  - `apps/field-server/tests/cross_subject_security.rs`
  - `apps/field-server/tests/prompt_injection_security.rs`
  - `crates/hippo-evidence/tests/recording_crash.rs`
  - `crates/hippo-agent-runtime/tests/interaction_eval.rs`
- 新增运维文档：
  - `docs/operations/installation.md`
  - `docs/operations/backup-and-restore.md`
  - `docs/operations/field-checklist.md`
  - `docs/operations/competition-demo.md`

## 关键修复

- 发布包中的 Field Web 静态文件按 `HIPPO_FIELD_WEB_DIR`、相邻 `field-web`、源码回退顺序解析。
- Next 静态导出路由支持 `/login` 访问并解析到 `login.html`。
- 敏感信息扫描允许 README 中的说明性 API Key 占位符，但继续拒绝真实形态的 OpenAI 风格 token。
- Windows 发布构建脚本会将 Cargo 所在 toolchain 目录加入 `PATH`，以便 OpenSSL 等构建脚本找到 `rustc`。
- 发布脚本避免依赖 Windows PowerShell 5.1 不可用的新版 `.NET` API。
- `.gitignore` 新增 `dist/`，防止发布产物进入 Git。

## 门禁结果

已通过的关键验证：

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\verify-v1.ps1 -SkipPlaywright -SkipShowcase
```

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\verify-v1.ps1 -SkipShowcase -PlaywrightExecutablePath "C:\Program Files\Google\Chrome\Application\chrome.exe"
```

Playwright：7/7 passed。

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build-release.ps1
```

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\test-release-package-smoke.ps1
```

发布包已生成但被 Git 忽略：

```text
dist/HippoArk-Field-Station-V1.0.0-win-x64.zip
```

## 未解决 Minor

- 暂无阻断项。
- `dist/` 为本地构建产物，不进入 Git。
- Task 26 交接摘要本身作为文档提交，不改变运行时代码。

## Task 27 准确计划起点

下一步进入 `docs/superpowers/plans/2026-07-25-hippoark-field-station-v1-development-plan.md` 的 Task 27：

> 冻结 V1.0 并生成软件著作权材料包。

Task 27 需要补齐：

- 软著导出脚本：
  - `scripts/soft-copyright/export-source.ps1`
  - `scripts/soft-copyright/export-docs.ps1`
  - `scripts/soft-copyright/verify-package.ps1`
- 软著材料文档：
  - `docs/soft-copyright/software-description.md`
  - `docs/soft-copyright/user-manual.md`
  - `docs/soft-copyright/design-description.md`
  - `docs/soft-copyright/test-report.md`
  - `docs/soft-copyright/release-checklist.md`
  - `docs/soft-copyright/ownership-decision-record.md`
- Pester 验收测试：
  - `scripts/tests/soft-copyright-package.Tests.ps1`

预期提交信息：

```text
docs: add V1 software copyright package
```

## 数据与合规边界

- 不提交真实老人数据、真实音频、手机号、地址、身份证号、真实截图、真实日志、API Key、私钥、真实 Field 数据库或真实采集音频。
- 允许的合成测试例外仅限：
  - `fixtures/synthetic/legacy-poc.db`
  - `fixtures/synthetic/audio/legacy-turn-1.wav`
  - `fixtures/synthetic/demo-session.json`
- V1 比赛包保持本地优先与合成演示边界，不引入云数据库假设。
