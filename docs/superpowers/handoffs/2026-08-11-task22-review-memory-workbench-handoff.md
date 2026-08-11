# HippoArk Task 22 交接摘要：转录复核、Memory 下钻与撤回工作台

日期：2026-08-11  
工作区：`C:\Users\Cxs07\.config\superpowers\worktrees\hippo_ark_poc\field-station-v1`  
分支：`codex/field-station-v1`

## 一句话结论

Task 22 已完成研究员端的转录复核工作台、PII 脱敏复核、Memory L0/L1/L2/L3 下钻、证据抽屉和撤回重建工作台。实现只使用合成演示数据，保留真实老人语言采集所需的“可追溯、可复核、可撤回”边界。

## 实现提交

- Task 22 实现提交：`d887a853373219e21d94b343be871c5517e2a6ac`
- 提交信息：`feat: add review and evidence workbench`

## 已通过门禁

- TDD 红灯：
  - `node --test --experimental-strip-types apps/field-web/src/features/review/audio-transcript-review.test.ts`
  - 初始失败原因：`audio-transcript-review-model.ts` 尚不存在。
- 目标模型测试：
  - `npm --prefix apps/field-web test -- audio-transcript-review.test.ts`
  - 结果：34/34 通过，其中 Task 22 新增 7 个行为测试。
- 撤回 E2E：
  - `$env:PLAYWRIGHT_EXECUTABLE_PATH='C:\Program Files\Google\Chrome\Application\chrome.exe'; npm --prefix apps/field-web exec -- playwright test --config apps/field-web/playwright.config.ts apps/field-web/e2e/memory-retraction.spec.ts`
  - 结果：1/1 通过。
- 全量前端测试：
  - `npm --prefix apps/field-web test`
  - 结果：34/34 通过。
- Lint：
  - `npm --prefix apps/field-web run lint`
  - 结果：通过。
- Build：
  - `npm --prefix apps/field-web run build`
  - 结果：通过，包含 `/review` 与 `/subjects/memory` 静态页面。

## 已落地能力

- `/review` 从静态占位页升级为研究员转录复核工作台。
- 点击 transcript segment 会定位音频时间。
- 人工修订创建 revision，不覆盖机器原文。
- PII Finding 支持确认、调整范围、误报和新增人工 Finding。
- 未完成全部 segment 复核或仍有 PII pending 时，阻止“批准进入 Memory”。
- `/subjects/memory` 从静态占位页升级为 Memory 分层浏览器。
- Subject → L0 evidence → L1 atom → L2 scene → L3 persona claim 可视化展示。
- Persona claim “偏好慢节奏交流”可下钻到：
  - `Scene：织网经历`
  - `Atom：交流节奏偏慢`
  - `00:01:18 - 00:01:34`
- 缺少证据的 Persona claim 显示“不可发布”，并阻止导出。
- 高敏感证据正文默认遮蔽，显式查看会写入审计事件。
- 撤回工作台支持按 claim 搜索、确认范围、展示受影响 artifacts、推进重建、生成无敏感正文 tombstone。
- 撤回完成后，原 Persona claim 不再出现在搜索结果中。

## 数据安全与软著边界

- 新增代码和测试只使用 `Synthetic` / `合成样例` 数据。
- 未写入真实老人姓名、真实对话、音频路径、身份证、电话、住址或个人资料。
- 新增能力集中在自研前端页面、模型状态机和交互测试，第三方依赖仍保持外部依赖边界。
- 代码结构拆分为模型、组件、页面和 E2E，便于后续软著材料说明“源代码模块边界”和“核心业务流程”。

## 审查记录

- 协作子代理规格审查在本轮出现消息传输异常，已中断，未作为有效双审结果采纳。
- 主任务已按 Task 22 计划清单做本地规格审查：
  - 文件清单完整。
  - 转录复核、PII 操作、Memory 下钻、缺证据阻断、撤回 tombstone 均有模型测试或 E2E 覆盖。
  - `git show --check` / `git diff --check` 无补丁错误，只有 Windows 换行提示。
  - 数据安全扫描只命中合成数据说明。
- 代码质量以 `test + lint + build + E2E` 作为本轮实际门禁。

## 未解决 Minor / 后续注意

- Task 21 迟到规格评审指出 live console 的真实 SSE 订阅、服务器确认关联和 component-level takeover 测试仍有疑点；这不属于 Task 22 改动范围，后续应另开修复任务或在 live control 相关任务中处理。
- Task 22 当前仍是前端/模型层演示实现，尚未接入真实后端 API、真实音频对象存储或真实撤回 job runner。
- `features/review/audio-transcript-review.tsx` 与 `features/memory/memory-browser.tsx` 后续接 API 时，应继续保持“机器原文不可覆盖”“tombstone 不含敏感正文”“导出必须有证据链”三个不变量。

## 下一步：Task 23 准确计划段落

进入 `docs/superpowers/plans/2026-07-25-hippoark-field-station-v1-development-plan.md` 的 Task 23：

> 实现一源双流资产和非诊断性语言观察。

Task 23 需要创建：

- `crates/hippo-assets/Cargo.toml`
- `crates/hippo-assets/src/lib.rs`
- `crates/hippo-assets/src/claims.rs`
- `crates/hippo-assets/src/review.rs`
- `crates/hippo-analytics/Cargo.toml`
- `crates/hippo-analytics/src/lib.rs`
- `crates/hippo-analytics/src/features.rs`
- `crates/hippo-analytics/src/baseline.rs`
- `apps/field-web/src/app/subjects/analysis/page.tsx`
- `apps/field-web/src/app/subjects/family-preview/page.tsx`
- `apps/field-web/src/features/assets/asset-review.tsx`
- `apps/field-web/src/features/analysis/personal-trend.tsx`
- `apps/field-web/src/features/family/family-preview.tsx`
- `crates/hippo-assets/tests/evidence_rules.rs`
- `crates/hippo-analytics/tests/non_diagnostic.rs`
- `crates/hippo-analytics/tests/experimental_condition_integrity.rs`

Task 23 要点：

- 事实层必须至少有一个已审核 source span。
- 归因层必须标记 `model_interpretation` 并需要人工审核。
- 智慧层优先保存原句与音频时间段。
- 禁止从 L3 Persona 反向制造无来源事实。
- 语言观察必须是非诊断性的，拒绝医学诊断语言。
- 语言指标只消费已批准 source segment，不消费反馈事件、界面展示进度、未批准转录或 Agent 自己的话术。
- 低质量样本不进入个人基线。
- 个人基线只比较同一受试者在可比研究条件下的本人历史，不展示人群医学阈值。
- Family Preview 只读取 `approved_for_family` 资产，不读取原始转录、Memory Persona 或研究内部标签。

Task 23 验证命令：

```powershell
cargo test -p hippo-assets -p hippo-analytics
```

如果系统 PATH 没有 cargo，可使用：

```powershell
C:\Users\Cxs07\.rustup\toolchains\1.88.0-x86_64-pc-windows-msvc\bin\cargo.exe test -p hippo-assets -p hippo-analytics
```

Task 23 预期提交信息：

```text
feat: add evidence assets and language observations
```
