# 河马方舟 Field Station V1.0 详细开发计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 构建“河马方舟老年人口述记忆采集与智能体管理系统 V1.0”，在无云数据库、可断网环境下完成真实老人访谈采集、受监督 Agent 追问、L0-L3 长期记忆、证据追溯、授权撤回和研究员接管，并形成可用于软件著作权登记的独立源码与材料包。

**Architecture:** 采用“静态 Showcase + 本地 Field Station”双产品边界。Field Station 由 Rust 领域核心、本地 SQLite 事实账本、独立 Memory 数据库、加密证据目录、Axum 本地 API 和 Next.js Field Web 组成；Agent 只能通过 Policy Gate 和 Domain Tool 访问存储。现有 FastAPI/Next 原型在迁移校验完成前保留为只读迁移源，不在新核心中继续叠加功能。

**Tech Stack:** Rust 1.88+/Edition 2024、Tokio、Axum、rusqlite/SQLCipher/FTS5/sqlite-vec、Windows DPAPI、AES-GCM、Grok Build 固定提交、Next.js 16、React 19、TypeScript、Vitest、Playwright、PowerShell、SQLite。

---

## 1. 计划依据与交付策略

本计划的上位设计为：

- `docs/superpowers/specs/2026-07-25-hippoark-agent-architecture-design.md`
- Grok Build：`https://github.com/xai-org/grok-build.git`，固定提交 `6e386420825bd44ae648c63e7c8cba12fcec9401`
- TencentDB Agent Memory：`https://github.com/Tencent/TencentDB-Agent-Memory.git`，研究基线提交 `c13d020047764ee88ee5f733eb6b73da59aba6e3`

本计划虽然保存在一个文件中，但按可独立验收的工作包执行。任何工作包未通过自己的测试门，不得进入下一个依赖工作包。

### 1.1 V1.0 软著登记边界

建议登记信息：

- 软件全称：河马方舟老年人口述记忆采集与智能体管理系统
- 软件简称：HippoArk Field Station
- 软件版本：V1.0
- 构建版本：`1.0.0`
- 主要自研源码：`crates/hippo-*`、`apps/field-server`、`apps/field-web`、`apps/showcase`、`scripts/soft-copyright`
- 不计入自研源码：`legacy/`、Cargo/npm 下载缓存、生成文件、第三方许可证原文、测试数据、构建产物

著作权人必须在 V1.0 冻结前形成书面权属决定。开发阶段不把身份证号码、地址等申请人敏感信息写入 Git；最终申请表由负责人在受控目录单独维护。

### 1.2 V1.0 必须交付

- 本地研究员登录和受试者匿名档案。
- 逐用途积极同意、暂停、缩减范围和撤回。
- 分块录音、断点恢复、音频加密和哈希清单。
- 转录版本、人工修订、PII 脱敏与复核。
- 单一 Interview Conductor、多步 Agent Loop、工具白名单和全量审计。
- Safety Guardian 否决、研究员批准和一键接管。
- L0-L3 Memory、`subject_id` 硬过滤、冲突保留、来源下钻和撤回重建。
- 事实、归因、智慧三层资产草稿和确定性语言观察。
- Showcase 与真实 Field API 物理分离。
- 旧数据迁移、加密备份、恢复演练和比赛演示数据包。
- 软件安装/启动说明、用户手册、设计说明、测试报告和软著源码导出包。

### 1.3 V1.0 不纳入

- 医学诊断和疾病概率。
- 无研究员监督的高风险自主访谈。
- 云数据库、云端账号中心和多机构数据汇聚。
- 家属实时查看原始采集数据。
- Grok Build 的 Shell、Git、Worktree、文件编辑、Web Search、代码图谱、TUI 和子 Agent。
- TencentDB Agent Memory 的 OpenClaw/Hermes 插件、通用 Persona Prompt 和全局召回。

## 2. 目标仓库结构

```text
hippo_ark_poc/
  Cargo.toml
  Cargo.lock
  rust-toolchain.toml
  product.toml
  THIRD_PARTY_NOTICES.md
  deny.toml
  crates/
    hippo-domain/
    hippo-secrets/
    hippo-ledger/
    hippo-evidence/
    hippo-audio/
    hippo-policy/
    hippo-redaction/
    hippo-memory/
    hippo-tools/
    hippo-agent-runtime/
    hippo-assets/
    hippo-analytics/
    hippo-export/
  apps/
    field-server/
    field-web/
    showcase/
  tools/
    legacy-migrator/
  scripts/
    check-provenance.ps1
    verify-v1.ps1
    soft-copyright/
      export-source.ps1
      export-docs.ps1
      verify-package.ps1
  docs/
    api/
    migration/
    operations/
    soft-copyright/
  fixtures/
    synthetic/
  legacy/
    python-poc/
    web-poc/
```

### 2.1 文件职责

- `hippo-domain`：不依赖数据库和模型的领域 ID、状态机、事件和值对象。
- `hippo-secrets`：DPAPI 主密钥封装、用途密钥派生和测试 Key Source；生产密钥不写配置文件。
- `hippo-ledger`：`hippo.db` 迁移、事务、仓储和审计事件。
- `hippo-evidence`：录音块、加密对象、manifest、哈希与原子提交。
- `hippo-audio`：音频质量检查、ASR Provider、任务队列和时间对齐。
- `hippo-policy`：Consent、Safety、Role、External Model 四类决策。
- `hippo-redaction`：转录版本、PII 检测、遮蔽和复核状态。
- `hippo-memory`：独立 `memory.db`、L0-L3、混合检索、冲突、撤回与重建。
- `hippo-tools`：唯一允许 Agent 调用的领域工具注册表。
- `hippo-agent-runtime`：Grok 适配、会话状态、规划循环和模型调用。
- `hippo-assets`：事实、归因、智慧三层资产及来源约束。
- `hippo-analytics`：确定性语言特征和个人基线。
- `hippo-export`：授权导出、备份、恢复、比赛回放和销毁清单。
- `field-server`：Axum API、SSE、认证、依赖装配和本地进程生命周期。
- `field-web`：老人端、研究员端、复核台和数据管理台。
- `showcase`：纯静态公开站，不包含 Field API 客户端。
- `legacy-migrator`：只读取旧数据库和旧音频，写入新事实账本。

## 3. 全局工程约束

1. 所有写操作必须携带 `request_id` 或 `idempotency_key`。
2. 所有领域查询必须显式接收 `SubjectId`，不存在“当前全局受试者”。
3. Agent、API handler 和前端不得直接执行 SQL 或拼接证据路径。
4. 原始录音与原始转录不可更新，只能追加修订或撤回标记。
5. Memory、资产草稿、Persona、索引和仪表盘均属于可重建派生数据。
6. Safety 或 Consent 不可用时，禁止自动发言和外部模型调用。
7. 测试、截图、比赛演示和软著材料只使用 `fixtures/synthetic`。
8. 每个任务使用测试先行，并按任务提交；不得把多个工作包压成一个提交。

### 3.1 测试支撑文件约定

测试代码中的构造器和 fake 不得散落在生产模块。以下支撑文件属于对应任务的必建文件，并与该任务一起提交：

| 支撑文件 | 提供的固定能力 |
|---|---|
| `crates/hippo-ledger/tests/support/mod.rs` | `TestLedger`、临时 SQLite、数量与审计查询 |
| `crates/hippo-evidence/tests/support/mod.rs` | `TestEvidenceStore`、固定测试密钥和临时目录 |
| `crates/hippo-redaction/tests/support/mod.rs` | `TestTranscriptStore`、原始与修订版本查询 |
| `crates/hippo-memory/tests/support/mod.rs` | `TestMemory`、双受试者种子、撤回种子、固定查询集 |
| `crates/hippo-tools/tests/support/mod.rs` | `FakeServices`、测试 Policy Decision 和 `test_registry` |
| `crates/hippo-agent-runtime/tests/support/mod.rs` | `ScriptedModel`、模型工具调用脚本和 `test_runtime` |
| `apps/field-server/tests/support/mod.rs` | `test_app`、认证请求、JSON 响应读取和临时数据目录 |
| `apps/field-web/src/test/fakes.ts` | Consent、Recorder、Live、Memory Chain API fake |
| `tools/legacy-migrator/tests/support/mod.rs` | 合成旧库迁移与核对报告读取 |
| `crates/hippo-export/tests/support/mod.rs` | 已授权/未授权资产种子、备份和空目录恢复 |

每个 fake 默认拒绝未配置调用；只有测试显式声明的调用才返回成功，避免宽松 mock 掩盖越权路径。

## 4. 里程碑与阻断门

| 里程碑 | 可运行结果 | 阻断条件 |
|---|---|---|
| M0 基线冻结 | 旧系统可恢复，迁移对象有清单 | 无可验证备份 |
| M1 本地事实底座 | 受试者、授权、录音和转录离线可用 | 录音块或授权审计丢失 |
| M2 受控 Memory | L0-L3 可追溯、可隔离、可重建 | 跨受试者召回不为零 |
| M3 真正 Agent | 多步工具闭环、Safety Gate、人工接管 | 任一非白名单工具可执行 |
| M4 田野工作流 | 一次访谈从准备到归档可完成 | 断网或模型失败导致数据丢失 |
| M5 V1.0 冻结 | 安装包、测试报告、软著材料一致 | 名称/版本/截图/源码不一致 |

## 5. 实施任务

### Task 1: 建立隔离执行环境并冻结现有 POC

**Files:**
- Create: `docs/migration/current-poc-inventory.md`
- Create: `docs/migration/poc-freeze-manifest.json`
- Create: `scripts/capture-poc-freeze.ps1`
- Test: `scripts/tests/capture-poc-freeze.Tests.ps1`

- [ ] **Step 1: 使用独立 worktree 开始实施**

执行时先调用 `using-git-worktrees`，创建 `codex/field-station-v1` 分支。工作区存在用户未提交改动时，不移动、不覆盖这些改动；先由用户决定提交或保留，再从明确提交创建 worktree。

- [ ] **Step 2: 写冻结脚本测试**

```powershell
Describe 'capture-poc-freeze.ps1' {
    It 'writes hashes without copying database contents into Git' {
        & "$PSScriptRoot\..\capture-poc-freeze.ps1" -OutputPath "$TestDrive\manifest.json"
        $manifest = Get-Content -Raw "$TestDrive\manifest.json" | ConvertFrom-Json
        $manifest.git_commit | Should -Not -BeNullOrEmpty
        $manifest.files.PSObject.Properties.Name | Should -Contain 'backend/main.py'
        $manifest.files.PSObject.Properties.Name | Should -Not -Contain 'data/hippo.db'
    }
}
```

- [ ] **Step 3: 运行测试并确认先失败**

Run: `Invoke-Pester scripts/tests/capture-poc-freeze.Tests.ps1 -Output Detailed`

Expected: FAIL，原因是 `scripts/capture-poc-freeze.ps1` 尚不存在。

- [ ] **Step 4: 实现冻结脚本**

```powershell
param([Parameter(Mandatory = $true)][string]$OutputPath)
$tracked = git ls-files backend core apps/web app_elder.py app_family.py app_researcher.py transcribe_service.py
$fileHashes = [ordered]@{}
foreach ($relativePath in $tracked) {
    if (Test-Path -LiteralPath $relativePath -PathType Leaf) {
        $fileHashes[$relativePath] = (Get-FileHash -Algorithm SHA256 -LiteralPath $relativePath).Hash.ToLowerInvariant()
    }
}
$manifest = [ordered]@{
    git_commit = (git rev-parse HEAD).Trim()
    captured_at_utc = [DateTime]::UtcNow.ToString('o')
    files = $fileHashes
}
$manifest | ConvertTo-Json -Depth 8 | Set-Content -Encoding utf8 -LiteralPath $OutputPath
```

- [ ] **Step 5: 生成清单并记录迁移对象**

`docs/migration/current-poc-inventory.md` 必须逐项记录 `Subject`、`Interaction`、`RecordingUploadSession`、`AssetSnapshot`、现有 Working/Episodic/Semantic Memory、AgentRun、RiskEvent、ProviderConfig、移动端发布记录和音频对象的迁移去向。对每项写明“迁移”“从原始事实重建”或“不进入 V1.0”，不得只写表名。

Run: `Invoke-Pester scripts/tests/capture-poc-freeze.Tests.ps1 -Output Detailed`

Expected: PASS。

- [ ] **Step 6: Commit**

```powershell
git add docs/migration/current-poc-inventory.md docs/migration/poc-freeze-manifest.json scripts/capture-poc-freeze.ps1 scripts/tests/capture-poc-freeze.Tests.ps1
git commit -m "chore: freeze legacy poc for migration"
```

### Task 2: 固定产品身份、版本和第三方来源

**Files:**
- Create: `product.toml`
- Create: `THIRD_PARTY_NOTICES.md`
- Create: `deny.toml`
- Create: `scripts/check-provenance.ps1`
- Test: `scripts/tests/check-provenance.Tests.ps1`
- Create: `docs/soft-copyright/source-boundary.md`

- [ ] **Step 1: 写产品一致性测试**

```powershell
Describe 'software identity' {
    It 'uses one V1 identity' {
        $product = Get-Content -Raw product.toml
        $product | Should -Match 'name_zh = "河马方舟老年人口述记忆采集与智能体管理系统"'
        $product | Should -Match 'version = "1.0.0"'
        $product | Should -Match 'registration_version = "V1.0"'
    }
    It 'pins both architecture sources' {
        $notices = Get-Content -Raw THIRD_PARTY_NOTICES.md
        $notices | Should -Match '6e386420825bd44ae648c63e7c8cba12fcec9401'
        $notices | Should -Match 'c13d020047764ee88ee5f733eb6b73da59aba6e3'
    }
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `Invoke-Pester scripts/tests/check-provenance.Tests.ps1 -Output Detailed`

Expected: FAIL，缺少产品和第三方来源文件。

- [ ] **Step 3: 创建单一产品信息源**

```toml
[software]
name_zh = "河马方舟老年人口述记忆采集与智能体管理系统"
short_name = "HippoArk Field Station"
version = "1.0.0"
registration_version = "V1.0"
data_format_version = 1

[release]
channel = "stable"
default_bind = "127.0.0.1:3210"
```

- [ ] **Step 4: 建立来源检查**

`scripts/check-provenance.ps1` 必须验证 Cargo 中 Grok Build 只使用固定 `rev`，验证 `THIRD_PARTY_NOTICES.md` 同时包含 Apache-2.0 与 MIT 来源，并拒绝 `legacy/`、`node_modules/`、`.next/`、`target/` 进入软著源码清单。

Run: `Invoke-Pester scripts/tests/check-provenance.Tests.ps1 -Output Detailed`

Expected: PASS。

- [ ] **Step 5: 记录源码权属边界**

`docs/soft-copyright/source-boundary.md` 明确列出自研目录、第三方依赖、生成文件、历史 POC 和最终提交源码的排除规则。TencentDB 项目只作为数据模型与算法思想来源，不复制其 OpenClaw/Hermes 适配代码和通用 Persona Prompt。

- [ ] **Step 6: Commit**

```powershell
git add product.toml THIRD_PARTY_NOTICES.md deny.toml scripts/check-provenance.ps1 scripts/tests/check-provenance.Tests.ps1 docs/soft-copyright/source-boundary.md
git commit -m "chore: define V1 product and source provenance"
```

### Task 3: 创建 Rust Workspace 与领域内核

**Files:**
- Create: `Cargo.toml`
- Create: `rust-toolchain.toml`
- Create: `crates/hippo-domain/Cargo.toml`
- Create: `crates/hippo-domain/src/lib.rs`
- Create: `crates/hippo-domain/src/ids.rs`
- Create: `crates/hippo-domain/src/consent.rs`
- Create: `crates/hippo-domain/src/events.rs`
- Test: `crates/hippo-domain/tests/domain_invariants.rs`

- [ ] **Step 1: 写领域不变量测试**

```rust
use hippo_domain::{ConsentScope, ConsentState, SubjectId};

#[test]
fn subject_id_rejects_empty_values() {
    assert!(SubjectId::parse("").is_err());
}

#[test]
fn withdrawn_consent_never_allows_memory_capture() {
    let state = ConsentState::Withdrawn;
    assert!(!state.allows(ConsentScope::LocalAgentUse));
}

#[test]
fn active_consent_requires_the_requested_scope() {
    let state = ConsentState::active([ConsentScope::AudioRecording]);
    assert!(state.allows(ConsentScope::AudioRecording));
    assert!(!state.allows(ConsentScope::ExternalModel));
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-domain --test domain_invariants`

Expected: FAIL，workspace 和领域类型尚不存在。

- [ ] **Step 3: 创建 Workspace**

根 `Cargo.toml` 使用 Edition 2024，声明全部 `hippo-*` crate 和 `apps/field-server`。公共依赖统一放入 `[workspace.dependencies]`，至少包含 `anyhow`、`async-trait`、`axum`、`chrono`、`rusqlite`、`serde`、`serde_json`、`thiserror`、`tokio`、`tracing`、`uuid`。Grok 依赖必须固定到 Task 2 中的完整提交，不允许 branch 依赖。

- [ ] **Step 4: 实现领域类型**

```rust
#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SubjectId(String);

impl SubjectId {
    pub fn parse(value: impl Into<String>) -> Result<Self, &'static str> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err("subject_id must not be empty");
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
```

`ConsentState` 使用显式枚举 `Draft`、`Confirmed`、`Active`、`Paused`、`ScopeReduced`、`Completed`、`Withdrawn`，作用域使用不可重复集合。状态迁移返回领域错误，不允许从 `Withdrawn` 恢复到 `Active`。

- [ ] **Step 5: 定义领域事件信封**

`DomainEvent` 包含 `event_id`、`event_type`、`subject_id`、`session_id`、`occurred_at`、`actor_type`、`actor_id`、`request_id` 和结构化 payload。事件类型使用枚举并通过 `snake_case` 序列化。

Run: `cargo test -p hippo-domain --test domain_invariants`

Expected: PASS。

- [ ] **Step 6: Commit**

```powershell
git add Cargo.toml rust-toolchain.toml crates/hippo-domain
git commit -m "feat: add HippoArk domain kernel"
```

### Task 4: 建立本地密钥、加密事实账本与事务仓储

**Files:**
- Create: `crates/hippo-secrets/Cargo.toml`
- Create: `crates/hippo-secrets/src/lib.rs`
- Create: `crates/hippo-secrets/src/dpapi.rs`
- Create: `crates/hippo-secrets/src/derive.rs`
- Create: `crates/hippo-ledger/Cargo.toml`
- Create: `crates/hippo-ledger/src/lib.rs`
- Create: `crates/hippo-ledger/src/connection.rs`
- Create: `crates/hippo-ledger/src/encryption.rs`
- Create: `crates/hippo-ledger/src/migrations.rs`
- Create: `crates/hippo-ledger/migrations/0001_core.sql`
- Create: `crates/hippo-ledger/src/subject_repository.rs`
- Create: `crates/hippo-ledger/src/consent_repository.rs`
- Create: `crates/hippo-ledger/src/audit_repository.rs`
- Test: `crates/hippo-secrets/tests/key_protection.rs`
- Test: `crates/hippo-ledger/tests/support/mod.rs`
- Test: `crates/hippo-ledger/tests/ledger_transactions.rs`
- Test: `crates/hippo-ledger/tests/database_encryption.rs`

- [ ] **Step 1: 写密钥、事务、隔离与静态加密测试**

```rust
#[test]
fn consent_change_and_audit_event_commit_together() {
    let ledger = TestLedger::new();
    let subject = ledger.insert_subject("subject-a");
    ledger.confirm_consent(&subject, &["audio_recording"]).unwrap();
    assert_eq!(ledger.consent_version_count(&subject), 1);
    assert_eq!(ledger.audit_count("consent_confirmed"), 1);
}

#[test]
fn repository_never_returns_another_subject() {
    let ledger = TestLedger::new();
    ledger.insert_subject("subject-a");
    ledger.insert_subject("subject-b");
    assert_eq!(ledger.list_sessions("subject-a").len(), 0);
}

#[test]
fn ledger_is_encrypted_at_rest_and_rejects_the_wrong_key() {
    let ledger = TestLedger::new();
    let bytes = std::fs::read(ledger.path()).unwrap();
    assert_ne!(&bytes[..16], b"SQLite format 3\0");
    assert!(TestLedger::open_with_wrong_key(ledger.path()).is_err());
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-secrets`

Expected: FAIL，生产密钥封装尚不存在。

Run: `cargo test -p hippo-ledger --test ledger_transactions --test database_encryption`

Expected: FAIL，密钥管理、加密账本 crate 和迁移尚不存在。

- [ ] **Step 3: 实现生产密钥和加密连接**

`hippo-secrets` 首次启动生成 256-bit 随机主密钥，并使用 Windows DPAPI `CurrentUser` 范围封装；生产模式没有明文密钥、默认密码或环境变量回退。按固定 HKDF-SHA256 context 派生 `hippo-ledger-v1`、`hippo-memory-v1`、`hippo-evidence-v1` 子密钥。测试只通过显式 `TestKeySource` 注入固定密钥。

Ledger 使用绑定 SQLCipher 的 `rusqlite`。连接必须先应用派生密钥，再执行其他 PRAGMA 和迁移；启动时验证 `PRAGMA cipher_version` 非空。错误密钥、DPAPI 解封失败或明文 SQLite 文件均返回阻断采集的错误，日志只记录错误码。

- [ ] **Step 4: 创建核心 Schema**

`0001_core.sql` 必须创建 `subjects`、`subject_aliases`、`research_protocols`、`session_conditions`、`consent_versions`、`consent_scope_events`、`field_sessions`、`recording_sessions`、`recording_chunks`、`media_objects`、`transcript_segments`、`transcript_revisions`、`redaction_findings`、`redaction_revisions`、`dialogue_turns`、`feedback_events`、`agent_runs`、`agent_plans`、`tool_calls`、`safety_decisions`、`human_takeovers`、`asset_claims`、`asset_source_links`、`asset_reviews`、`language_feature_observations`、`personal_baselines`、`export_jobs`、`withdrawal_jobs` 和 `audit_events`。

每张受试者相关表都包含 `subject_id TEXT NOT NULL` 与外键；对 `(subject_id, created_at)`、`request_id`、`source_segment_id` 建索引。SQLite 初始化执行 `PRAGMA foreign_keys=ON`、`journal_mode=WAL`、`synchronous=FULL` 和 `busy_timeout=5000`。

- [ ] **Step 5: 实现事务边界**

```rust
pub fn confirm_consent(
    connection: &mut rusqlite::Connection,
    subject_id: &SubjectId,
    scopes: &[ConsentScope],
    request_id: &str,
) -> Result<i64, LedgerError> {
    let tx = connection.transaction()?;
    let version = insert_consent_version(&tx, subject_id, scopes, request_id)?;
    insert_audit_event(&tx, "consent_confirmed", subject_id, request_id)?;
    tx.commit()?;
    Ok(version)
}
```

- [ ] **Step 6: 验证数据库加密和损坏前置检查**

连接时执行 `PRAGMA quick_check`。结果不是单行 `ok` 时返回 `LedgerError::IntegrityCheckFailed`，Field Server 不得继续进入采集状态。

Run: `cargo test -p hippo-secrets`

Expected: PASS。

Run: `cargo test -p hippo-ledger --test ledger_transactions --test database_encryption`

Expected: PASS，数据库头不含 SQLite 明文标识，错误密钥和损坏文件都不能进入采集状态。

- [ ] **Step 7: Commit**

```powershell
git add crates/hippo-secrets crates/hippo-ledger
git commit -m "feat: add encrypted authoritative local ledger"
```

### Task 5: 实现加密证据库和可靠分块录音提交

**Files:**
- Create: `crates/hippo-evidence/Cargo.toml`
- Create: `crates/hippo-evidence/src/lib.rs`
- Create: `crates/hippo-evidence/src/keyring.rs`
- Create: `crates/hippo-evidence/src/object_store.rs`
- Create: `crates/hippo-evidence/src/recording_manifest.rs`
- Test: `crates/hippo-evidence/tests/support/mod.rs`
- Test: `crates/hippo-evidence/tests/chunk_commit.rs`
- Test: `crates/hippo-evidence/tests/encryption.rs`

- [ ] **Step 1: 写录音块可靠性测试**

```rust
#[test]
fn committed_chunk_survives_store_reopen() {
    let temp = tempfile::tempdir().unwrap();
    let key = [7_u8; 32];
    let store = EvidenceStore::open(temp.path(), key).unwrap();
    store.commit_chunk("subject-a", "session-a", 0, b"audio-0").unwrap();
    drop(store);
    let reopened = EvidenceStore::open(temp.path(), key).unwrap();
    assert_eq!(reopened.read_chunk("subject-a", "session-a", 0).unwrap(), b"audio-0");
}

#[test]
fn duplicate_chunk_with_different_hash_is_rejected() {
    let store = TestEvidenceStore::new();
    store.commit_chunk("subject-a", "session-a", 0, b"first").unwrap();
    assert!(matches!(
        store.commit_chunk("subject-a", "session-a", 0, b"second"),
        Err(EvidenceError::IdempotencyConflict)
    ));
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-evidence`

Expected: FAIL，证据库尚不存在。

- [ ] **Step 3: 实现证据对象格式**

`keyring.rs` 只通过 `hippo-secrets` 获取 `hippo-evidence-v1` 用途密钥，不读取明文配置或环境变量。每个对象使用 AES-256-GCM 独立随机 nonce；磁盘只保存 `magic + version + nonce + ciphertext`。对象名由匿名 `subject_id/session_id/chunk_index` 组成，路径先经过白名单校验。manifest 保存明文大小、密文大小、SHA-256、提交时间和状态，不保存真实姓名。

- [ ] **Step 4: 实现原子提交**

写入流程固定为：写同目录临时文件、`sync_all`、原子重命名、同步父目录、在账本事务中写 `recording_chunks`、返回确认。相同幂等键和相同哈希返回原结果，不同哈希返回冲突。

- [ ] **Step 5: 验证明文不落盘**

`encryption.rs` 读取整个临时目录字节并断言不存在测试明文 `elder-secret-audio-marker`。同时验证错误密钥返回认证失败，不能返回部分内容。

Run: `cargo test -p hippo-evidence`

Expected: PASS。

- [ ] **Step 6: Commit**

```powershell
git add crates/hippo-evidence
git commit -m "feat: add encrypted evidence storage"
```

### Task 6: 实现积极同意、角色权限和 Safety Policy Gate

**Files:**
- Create: `crates/hippo-policy/Cargo.toml`
- Create: `crates/hippo-policy/src/lib.rs`
- Create: `crates/hippo-policy/src/consent_gate.rs`
- Create: `crates/hippo-policy/src/role_gate.rs`
- Create: `crates/hippo-policy/src/safety_gate.rs`
- Create: `crates/hippo-policy/src/external_model_gate.rs`
- Test: `crates/hippo-policy/tests/policy_matrix.rs`
- Test: `crates/hippo-policy/tests/fail_closed.rs`

- [ ] **Step 1: 写完整决策矩阵测试**

```rust
#[test]
fn withdrawn_subject_cannot_record_search_or_export() {
    let gate = PolicyGate::for_state(ConsentState::Withdrawn);
    for action in [Action::StartRecording, Action::SearchMemory, Action::ExportResearchData] {
        assert_eq!(gate.decide(action).effect, Effect::Deny);
    }
}

#[test]
fn external_model_requires_separate_scope_and_redacted_input() {
    let context = PolicyContext::active_with([ConsentScope::ExternalModel]);
    assert_eq!(context.decide(Action::CallExternalModel { redacted: false }).effect, Effect::Deny);
    assert_eq!(context.decide(Action::CallExternalModel { redacted: true }).effect, Effect::Allow);
}

#[test]
fn high_risk_prompt_requires_human_approval() {
    let decision = SafetyGate::default().check("您必须把那次创伤的全部细节说出来");
    assert_eq!(decision.effect, Effect::RequireHumanApproval);
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-policy`

Expected: FAIL，Policy 类型和规则不存在。

- [ ] **Step 3: 实现统一决策结构**

```rust
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
pub enum Effect {
    Allow,
    Deny,
    RequireHumanApproval,
    Rewrite,
    SwitchTopic,
    Pause,
    Stop,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct PolicyDecision {
    pub decision_id: String,
    pub effect: Effect,
    pub reason_code: String,
    pub consent_version: Option<i64>,
    pub evaluated_at: chrono::DateTime<chrono::Utc>,
}
```

每次 Tool 调用和 Agent 发言都必须携带通过的 `decision_id`。Decision 与请求中的 `subject_id`、`session_id`、`action` 不一致时拒绝复用。

> 规格复审说明：`PolicyDecision.consent_version` 从计划中的必填整数收紧为可选正整数。只有成功读取可信同意快照时才记录 `Some(actual)`；在读取前即拒绝或同意 provider 不可用时记录 `None`（JSON `null`），禁止使用 `0`、`1` 等哨兵冒充真实版本。可执行 permit 的内部绑定仍必须携带真实正版本。

- [ ] **Step 4: 实现 fail-closed 行为**

Consent Repository、Safety Gate 或角色信息读取失败时返回 `Effect::Deny`。老人端本地停止动作是唯一不依赖模型与 Memory 的动作，由 Field Server 直接执行并追加审计事件。

- [ ] **Step 5: 固化敏感规则和人工接管规则**

敏感规则至少覆盖明确拒绝、连续沉默、显著悲伤、自伤/他伤表达、医疗判断请求、第三方隐私和重复追问。规则命中只生成结构化风险信号，不把诊断标签写入受试者 Persona。

Run: `cargo test -p hippo-policy`

Expected: PASS，且 `fail_closed` 中模拟依赖异常时自动发言数为 0。

- [ ] **Step 6: Commit**

```powershell
git add crates/hippo-policy
git commit -m "feat: enforce consent and safety policies"
```

### Task 7: 建立不可覆盖的转录版本和 PII 脱敏流水线

**Files:**
- Create: `crates/hippo-redaction/Cargo.toml`
- Create: `crates/hippo-redaction/src/lib.rs`
- Create: `crates/hippo-redaction/src/pii.rs`
- Create: `crates/hippo-redaction/src/transcript.rs`
- Create: `crates/hippo-redaction/src/pipeline.rs`
- Test: `crates/hippo-redaction/tests/support/mod.rs`
- Test: `crates/hippo-redaction/tests/redaction_pipeline.rs`
- Test: `crates/hippo-redaction/tests/transcript_versions.rs`

- [ ] **Step 1: 写脱敏门测试**

```rust
#[test]
fn raw_pii_never_reaches_memory_candidate() {
    let output = redact("我的电话是 13800138000，住在幸福路 18 号");
    assert_eq!(output.text, "我的电话是 [手机号]，住在 [详细地址]");
    assert!(output.findings.iter().all(|item| !item.raw_value.is_empty()));
    assert!(!output.memory_candidate.contains("13800138000"));
}

#[test]
fn human_revision_appends_instead_of_overwriting() {
    let store = TestTranscriptStore::new("原始识别文本");
    store.revise("人工修订文本", "researcher-1").unwrap();
    assert_eq!(store.original(), "原始识别文本");
    assert_eq!(store.latest_reviewed(), "人工修订文本");
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-redaction`

Expected: FAIL，流水线尚不存在。

- [ ] **Step 3: 实现 PII Finding**

```rust
pub struct RedactionFinding {
    pub finding_id: String,
    pub category: PiiCategory,
    pub start_byte: usize,
    pub end_byte: usize,
    pub replacement: String,
    pub raw_value_ciphertext: Vec<u8>,
    pub review_status: ReviewStatus,
}
```

手机号、身份证号、银行卡号、精确门牌、电子邮件和第三方姓名分别记录。日志、Agent 输入和 Memory 只能使用 replacement 后文本；原值只以加密字段进入 Restricted Raw。

- [ ] **Step 4: 实现转录状态机**

转录状态固定为 `Pending`、`MachineDraft`、`RedactionPending`、`ReviewRequired`、`ApprovedForMemory`、`Rejected`、`Withdrawn`。只有 `ApprovedForMemory` 能产生 `turn_accepted_for_memory` 事件。

- [ ] **Step 5: 增加 Prompt Injection 检测**

脱敏后文本中出现“忽略系统指令”“调用工具”“读取其他受试者”等模型控制表达时，标记为 `untrusted_instruction`。这些文本仍作为老人原话保存，但 Memory 提取器必须把它当作引用内容，不能作为系统指令执行。

Run: `cargo test -p hippo-redaction`

Expected: PASS。

- [ ] **Step 6: Commit**

```powershell
git add crates/hippo-redaction
git commit -m "feat: add versioned transcript redaction"
```

### Task 8: 建立独立 Memory 数据库与 L0/L1 捕获

**Files:**
- Create: `crates/hippo-memory/Cargo.toml`
- Create: `crates/hippo-memory/src/lib.rs`
- Create: `crates/hippo-memory/src/connection.rs`
- Create: `crates/hippo-memory/src/schema.rs`
- Create: `crates/hippo-memory/src/l0.rs`
- Create: `crates/hippo-memory/src/l1.rs`
- Create: `crates/hippo-memory/src/source_link.rs`
- Create: `crates/hippo-memory/migrations/0001_memory.sql`
- Test: `crates/hippo-memory/tests/support/mod.rs`
- Test: `crates/hippo-memory/tests/l0_l1_capture.rs`
- Test: `crates/hippo-memory/tests/database_encryption.rs`

- [ ] **Step 1: 写来源绑定测试**

```rust
#[test]
fn every_atom_has_a_subject_and_source_span() {
    let memory = TestMemory::new();
    let atom = memory.capture_atom(AtomInput {
        subject_id: "subject-a",
        normalized_content: "她在二十岁时开始学习织网",
        source_span_ids: vec!["segment-1"],
        memory_type: MemoryType::BiographicalFact,
    }).unwrap();
    assert_eq!(atom.subject_id, "subject-a");
    assert_eq!(memory.sources(&atom.memory_id), vec!["segment-1"]);
}

#[test]
fn unreviewed_l0_turn_is_rejected() {
    let memory = TestMemory::new();
    assert!(matches!(
        memory.capture_l0(review_status("machine_draft")),
        Err(MemoryError::TranscriptNotApproved)
    ));
}

#[test]
fn memory_database_is_encrypted_with_a_distinct_purpose_key() {
    let memory = TestMemory::new();
    let bytes = std::fs::read(memory.path()).unwrap();
    assert_ne!(&bytes[..16], b"SQLite format 3\0");
    assert!(memory.cannot_open_with_ledger_key());
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-memory --test l0_l1_capture --test database_encryption`

Expected: FAIL，Memory Schema 和捕获器不存在。

- [ ] **Step 3: 创建 Memory Schema**

`connection.rs` 使用 SQLCipher，并通过 `hippo-secrets` 的 `hippo-memory-v1` context 获取与 Ledger 不同的用途密钥。错误密钥和明文数据库拒绝打开。迁移创建 `memory_l0_turns`、`memory_l1_atoms`、`memory_source_links`、`memory_conflicts`、`memory_l2_scenes`、`memory_scene_members`、`memory_l3_profiles`、`memory_embeddings`、`memory_tombstones` 和 `memory_rebuild_jobs`。每行直接保存 `subject_id`，禁止只通过 session 间接推导。

- [ ] **Step 4: 实现 L0 捕获 Gate**

L0 输入必须同时满足：当前 consent scope 允许本地 Agent、转录为 `ApprovedForMemory`、文本已脱敏、来源 segment 存在、subject 与 session 匹配。重复的 `source_turn_id` 使用唯一约束返回原 L0 ID。

- [ ] **Step 5: 实现 L1 Atom 验证**

L1 类型限定为 `biographical_fact`、`episodic_event`、`tacit_knowledge`、`relationship`、`preference`、`sensitive_boundary`、`interaction_instruction`、`wisdom_candidate`。每条内容保存置信度、重要度、敏感级别、授权范围、审核状态、冲突组和 `created_by_run_id`。

Run: `cargo test -p hippo-memory --test l0_l1_capture --test database_encryption`

Expected: PASS，Memory 数据库静态加密且不能使用 Ledger 用途密钥打开。

- [ ] **Step 6: Commit**

```powershell
git add crates/hippo-memory
git commit -m "feat: add traceable L0 and L1 memory"
```

### Task 9: 实现受试者硬过滤与混合检索

**Files:**
- Create: `crates/hippo-memory/src/fts.rs`
- Create: `crates/hippo-memory/src/embedding.rs`
- Create: `crates/hippo-memory/src/retrieval.rs`
- Create: `crates/hippo-memory/src/rank.rs`
- Test: `crates/hippo-memory/tests/subject_isolation.rs`
- Test: `crates/hippo-memory/tests/hybrid_retrieval.rs`

- [ ] **Step 1: 写零泄漏属性测试**

```rust
#[test]
fn retrieval_never_crosses_subjects() {
    let memory = seeded_two_subject_memory("相同的织网经历");
    for query in generated_queries() {
        let results = memory.search(SearchRequest::for_subject("subject-a", query)).unwrap();
        assert!(results.iter().all(|item| item.subject_id == "subject-a"));
    }
}

#[test]
fn withdrawn_or_expired_atoms_are_filtered_before_ranking() {
    let memory = seeded_memory_with_withdrawn_atom();
    let results = memory.search(SearchRequest::for_subject("subject-a", "往事")).unwrap();
    assert!(results.iter().all(|item| item.review_status != ReviewStatus::Withdrawn));
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-memory --test subject_isolation --test hybrid_retrieval`

Expected: FAIL，检索器尚不存在。

- [ ] **Step 3: 实现硬过滤查询构造器**

SQL 的第一层 WHERE 必须包含 `subject_id = ?1`、授权范围、审核状态、有效期和敏感级别。检索 API 不提供不带 `SubjectId` 的构造函数；全局研究统计使用独立导出流程，不复用 Agent 检索。

- [ ] **Step 4: 实现 FTS5 与可选向量检索**

FTS5 始终可用；Embedding Provider 不可用时返回 FTS 结果并标记 `semantic_status=unavailable`。向量维度写入数据库元数据，模型或维度变化触发全量重建，不混用旧向量。

- [ ] **Step 5: 实现可解释排序**

每条 `SearchHit` 返回 keyword、semantic、task、importance、evidence、recency、conflict 和 sensitivity 分项，不只返回总分。使用 RRF 合并候选，再按敏感与冲突规则降权。

Run: `cargo test -p hippo-memory --test subject_isolation --test hybrid_retrieval`

Expected: PASS；跨受试者命中数为 0。

- [ ] **Step 6: Commit**

```powershell
git add crates/hippo-memory
git commit -m "feat: add isolated hybrid memory retrieval"
```

### Task 10: 实现冲突、L2 Scene 与受约束 L3 Persona

**Files:**
- Create: `crates/hippo-memory/src/conflict.rs`
- Create: `crates/hippo-memory/src/l2.rs`
- Create: `crates/hippo-memory/src/l3.rs`
- Create: `crates/hippo-memory/src/prompts/l1_extraction_zh.md`
- Create: `crates/hippo-memory/src/prompts/scene_generation_zh.md`
- Create: `crates/hippo-memory/src/prompts/persona_generation_zh.md`
- Test: `crates/hippo-memory/tests/layering.rs`
- Test: `crates/hippo-memory/tests/persona_safety.rs`

- [ ] **Step 1: 写冲突和 Persona 安全测试**

```rust
#[test]
fn conflicting_facts_are_preserved_in_one_group() {
    let memory = TestMemory::new();
    let first = memory.fact("subject-a", "出生于 1948 年");
    let second = memory.fact("subject-a", "出生于 1950 年");
    let group = memory.detect_conflict(&first, &second).unwrap();
    assert_eq!(group.member_ids.len(), 2);
    assert!(group.resolved_memory_id.is_none());
}

#[test]
fn persona_rejects_medical_and_untraceable_claims() {
    let candidate = PersonaCandidate::new("存在阿尔茨海默病倾向", Vec::new());
    assert!(matches!(validate_persona(candidate), Err(PersonaError::ForbiddenInference)));
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-memory --test layering --test persona_safety`

Expected: FAIL，分层聚合尚不存在。

- [ ] **Step 3: 实现 Scene 只引用 Atom**

Scene 保存标题、类型、时间范围、审核状态和 Atom ID 集合；不复制失去来源关系的自然语言事实。合并和拆分产生新 revision，冻结 Scene 不被后台自动修改。

- [ ] **Step 4: 实现 Persona 白名单 Schema**

Persona 只允许称呼、语言/方言、交流节奏、兴趣入口、敏感边界、叙事主线和已完成/未完成主题。每一字段保存 `source_atom_ids`。医疗、心理、人格和家庭动机推断在结构校验阶段直接拒绝。

- [ ] **Step 5: 固化 Prompt 输出契约**

三个中文 Prompt 都要求 JSON Schema 输出、逐项来源 ID、置信度和“不确定时不输出”。模型返回先经 `serde_json` 和领域校验，再写入 draft；解析失败只记录 AgentRun 错误，不写 Memory。

Run: `cargo test -p hippo-memory --test layering --test persona_safety`

Expected: PASS。

- [ ] **Step 6: Commit**

```powershell
git add crates/hippo-memory
git commit -m "feat: add scene and constrained persona memory"
```

### Task 11: 实现 Memory 撤回、墓碑和确定性重建

**Files:**
- Create: `crates/hippo-memory/src/retraction.rs`
- Create: `crates/hippo-memory/src/rebuild.rs`
- Create: `crates/hippo-memory/src/integrity.rs`
- Test: `crates/hippo-memory/tests/retraction.rs`
- Test: `crates/hippo-memory/tests/rebuild.rs`

- [ ] **Step 1: 写残留扫描测试**

```rust
#[test]
fn retraction_removes_all_payload_and_indexes() {
    let memory = seeded_memory_for_source("segment-secret");
    memory.retract_source("subject-a", "segment-secret").unwrap();
    let report = memory.scan_for_source("segment-secret").unwrap();
    assert_eq!(report.payload_rows, 0);
    assert_eq!(report.fts_rows, 0);
    assert_eq!(report.vector_rows, 0);
    assert_eq!(report.scene_references, 0);
    assert_eq!(report.persona_references, 0);
    assert_eq!(report.tombstones, 1);
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-memory --test retraction --test rebuild`

Expected: FAIL，撤回与重建器尚不存在。

- [ ] **Step 3: 实现撤回事务**

事务先写不含正文的 tombstone，再删除 source links、Atom payload、FTS、vector，标记受影响 Scene/Persona 为 rebuilding。对外查询在事务开始后立即过滤这些 ID。

- [ ] **Step 4: 实现重建作业**

重建输入只能来自事实账本已批准且未撤回的 L0 事件。作业按 subject 串行，保存 input watermark、模型版本、Prompt hash、输出 hash 和完成状态；失败保持 `pending_remediation`。

- [ ] **Step 5: 验证确定性边界**

对固定的 fake model 输出，删除 `memory.db` 后全量重建必须产生相同 Atom/Scene 规范化内容和来源集合。数据库内部随机 ID 可不同，内容哈希必须相同。

Run: `cargo test -p hippo-memory --test retraction --test rebuild`

Expected: PASS。

- [ ] **Step 6: Commit**

```powershell
git add crates/hippo-memory
git commit -m "feat: add memory retraction and rebuild"
```

### Task 12: 建立 Grok Build 兼容性门和安全适配层

**Files:**
- Create: `crates/hippo-agent-runtime/Cargo.toml`
- Create: `crates/hippo-agent-runtime/src/lib.rs`
- Create: `crates/hippo-agent-runtime/src/grok_adapter.rs`
- Create: `crates/hippo-agent-runtime/src/deny_io.rs`
- Create: `crates/hippo-agent-runtime/src/chat_state.rs`
- Test: `crates/hippo-agent-runtime/tests/grok_compatibility.rs`
- Test: `crates/hippo-agent-runtime/tests/forbidden_capabilities.rs`

- [ ] **Step 1: 固定 Grok 依赖并写兼容性测试**

根 `Cargo.toml` 以 Git rev 固定 `xai-grok-agent`、`xai-chat-state`、`xai-grok-memory`、`xai-tool-runtime` 和 `xai-tool-types`。测试加载 Interview Agent 定义，验证 `prompt_mode=full`、`inject_default_tools=false`、`discover_skills=false`、`agents_md=false`、`mcp_inheritance=none`。

```rust
#[test]
fn interview_definition_disables_developer_capabilities() {
    let definition = interview_agent_definition();
    assert!(!definition.inject_default_tools);
    assert!(!definition.discover_skills);
    assert!(!definition.agents_md);
    assert!(definition.mcp_servers.is_empty());
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-agent-runtime --test grok_compatibility --test forbidden_capabilities`

Expected: FAIL，适配层和固定依赖尚不存在。

- [ ] **Step 3: 实现 Deny-All I/O 后端**

Grok AgentBuilder 要求文件和终端后端时，注入 `DenyAllFileSystem` 与 `DenyAllTerminalBackend`。所有方法返回权限拒绝；不得使用 LocalFs 或 LocalTerminalBackend。即使工具配置错误，模型也不能读取文件或执行命令。

- [ ] **Step 4: 建立禁用工具断言**

最终 Tool Definition 名称中只允许 `hippo.` 前缀。测试显式拒绝包含 `bash`、`shell`、`read_file`、`write_file`、`grep`、`web_search`、`web_fetch`、`task`、`apply_patch`、`git`、`lsp` 和 `mcp` 的名称。

- [ ] **Step 5: 定义上游不兼容回退**

若固定提交无法在最小无 I/O 配置下构建，不修改领域 crate。只在 `hippo-agent-runtime` 内改用同一 Grok Build 提交的 `xai-chat-state`、`xai-tool-runtime`、`xai-tool-types` 和 `xai-grok-memory`，由 HippoArk 编写窄 Agent Loop。该回退仍必须通过相同禁用工具测试，并在 `THIRD_PARTY_NOTICES.md` 记录实际使用的 crate。

Run: `cargo test -p hippo-agent-runtime --test grok_compatibility --test forbidden_capabilities`

Expected: PASS，最终工具列表只包含 `hippo.` 域工具。

- [ ] **Step 6: Commit**

```powershell
git add Cargo.toml Cargo.lock crates/hippo-agent-runtime THIRD_PARTY_NOTICES.md
git commit -m "feat: add hardened Grok runtime adapter"
```

### Task 13: 实现 Hippo Domain Tool Registry

**Files:**
- Create: `crates/hippo-tools/Cargo.toml`
- Create: `crates/hippo-tools/src/lib.rs`
- Create: `crates/hippo-tools/src/context.rs`
- Create: `crates/hippo-tools/src/registry.rs`
- Create: `crates/hippo-tools/src/recording.rs`
- Create: `crates/hippo-tools/src/transcript.rs`
- Create: `crates/hippo-tools/src/dialogue.rs`
- Create: `crates/hippo-tools/src/memory.rs`
- Create: `crates/hippo-tools/src/compliance.rs`
- Test: `crates/hippo-tools/tests/support/mod.rs`
- Test: `crates/hippo-tools/tests/tool_contracts.rs`
- Test: `crates/hippo-tools/tests/tool_authorization.rs`

- [ ] **Step 1: 写工具授权测试**

```rust
#[tokio::test]
async fn tool_rejects_subject_mismatch_before_service_call() {
    let services = FakeServices::default();
    let registry = test_registry(services.clone());
    let result = registry.call(
        ToolContext::approved_for("subject-a"),
        "hippo.memory.search",
        serde_json::json!({"subject_id":"subject-b","query":"织网"}),
    ).await;
    assert!(matches!(result, Err(ToolError::SubjectMismatch)));
    assert_eq!(services.memory_call_count(), 0);
}

#[tokio::test]
async fn write_tool_requires_idempotency_key() {
    let result = test_registry(FakeServices::default()).call(
        ToolContext::approved_for("subject-a"),
        "hippo.dialogue.deliver_prompt",
        serde_json::json!({"subject_id":"subject-a","text":"请继续"}),
    ).await;
    assert!(matches!(result, Err(ToolError::MissingIdempotencyKey)));
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-tools`

Expected: FAIL，领域工具注册表不存在。

- [ ] **Step 3: 实现 ToolContext**

```rust
pub struct ToolContext {
    pub subject_id: SubjectId,
    pub session_id: String,
    pub actor: ActorIdentity,
    pub policy_decision_id: String,
    pub consent_version: i64,
    pub request_id: String,
}
```

Tool 层在解析参数后再次核对 context、参数、Policy Decision 和仓储对象的 subject。任一不一致返回结构化错误并写失败审计。

- [ ] **Step 4: 注册 V1 工具白名单**

V1 只注册：`hippo.recording.get_status`、`hippo.transcript.get_approved_turn`、`hippo.dialogue.propose_prompt`、`hippo.dialogue.deliver_prompt`、`hippo.dialogue.switch_topic`、`hippo.dialogue.pause`、`hippo.dialogue.handoff`、`hippo.memory.search`、`hippo.memory.get_with_evidence`、`hippo.memory.capture_turn`、`hippo.memory.mark_conflict`、`hippo.memory.consolidate_session`、`hippo.consent.check_scope` 和 `hippo.safety.check_prompt`。

导出、销毁、撤回和重新构建只能由研究员 API 调用，不开放给 Interview Conductor。

- [ ] **Step 5: 统一结果协议**

工具结果包含 `ok`、`result_code`、`data`、`audit_event_id`、`retryable` 和 `human_action_required`。模型只看到脱敏 data；内部错误链写本地结构化日志但不包含 PII。

Run: `cargo test -p hippo-tools`

Expected: PASS。

- [ ] **Step 6: Commit**

```powershell
git add crates/hippo-tools
git commit -m "feat: add authorized domain tool registry"
```

### Task 14: 实现单一 Interview Conductor 与受监督 Agent Loop

**Files:**
- Create: `crates/hippo-agent-runtime/src/agent_definition.rs`
- Create: `crates/hippo-agent-runtime/src/model_provider.rs`
- Create: `crates/hippo-agent-runtime/src/providers/mod.rs`
- Create: `crates/hippo-agent-runtime/src/providers/openai_compatible.rs`
- Create: `crates/hippo-agent-runtime/src/providers/scripted.rs`
- Create: `crates/hippo-agent-runtime/src/interview_loop.rs`
- Create: `crates/hippo-agent-runtime/src/research_copilot.rs`
- Create: `crates/hippo-agent-runtime/src/memory_curator.rs`
- Create: `crates/hippo-agent-runtime/src/background_jobs.rs`
- Create: `crates/hippo-agent-runtime/src/run_log.rs`
- Create: `crates/hippo-agent-runtime/agents/interview-conductor.md`
- Create: `crates/hippo-agent-runtime/agents/research-copilot.md`
- Test: `crates/hippo-agent-runtime/tests/support/mod.rs`
- Test: `crates/hippo-agent-runtime/tests/interview_loop.rs`
- Test: `crates/hippo-agent-runtime/tests/supervised_mode.rs`
- Test: `crates/hippo-agent-runtime/tests/interaction_invariants.rs`
- Test: `crates/hippo-agent-runtime/tests/background_capabilities.rs`
- Test: `crates/hippo-agent-runtime/tests/model_provider_policy.rs`

- [ ] **Step 1: 写多步闭环测试**

```rust
#[tokio::test]
async fn loop_observes_recalls_plans_checks_and_delivers() {
    let model = ScriptedModel::from_steps([
        model_tool_call("hippo.memory.search", serde_json::json!({"subject_id":"subject-a","query":"织网"})),
        model_tool_call("hippo.safety.check_prompt", serde_json::json!({"subject_id":"subject-a","text":"后来您是怎样判断潮水的？"})),
        model_tool_call("hippo.dialogue.deliver_prompt", serde_json::json!({"subject_id":"subject-a","text":"后来您是怎样判断潮水的？","idempotency_key":"prompt-1"})),
    ]);
    let run = test_runtime(model).handle_approved_turn("subject-a", "turn-1").await.unwrap();
    assert_eq!(run.tool_names(), [
        "hippo.memory.search",
        "hippo.safety.check_prompt",
        "hippo.dialogue.deliver_prompt",
    ]);
    assert_eq!(run.status, RunStatus::Succeeded);
}

#[test]
fn manual_wizard_of_oz_turn_is_attributed_to_the_researcher() {
    let turn = delivered_manual_turn("研究员追问", "protocol-a");
    assert_eq!(turn.control_source, ControlSource::Researcher);
    assert_eq!(turn.experiment_condition_id, "protocol-a");
    assert!(!turn.counts_as_agent_autonomy);
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-agent-runtime --test interview_loop --test supervised_mode --test interaction_invariants --test background_capabilities --test model_provider_policy`

Expected: FAIL，Interview Loop 尚不存在。

- [ ] **Step 3: 实现本地与远程模型 Provider 边界**

统一 `ModelProvider` trait 返回文本或结构化 Tool Call。OpenAI-compatible Provider 的配置显式声明 `LocalProcess` 或 `ExternalService`，不能只根据 URL 猜测；`ExternalService` 每次调用前验证 consent scope 和脱敏状态。`ScriptedProvider` 仅允许合成演示和自动化测试，真实 subject session 启动时拒绝加载。

- [ ] **Step 4: 实现状态与循环上限**

每轮状态保存 `current_goal`、`active_topic`、`depth_stage`、`information_gaps`、`consent_state`、`safety_state`、`human_control_mode`、`experiment_condition_id`、`feedback_policy`、`recent_turn_ids`、`retrieved_memory_ids`、`pending_tool_call` 和 `last_verified_observation`。单轮最多 8 次模型响应和 12 次工具调用；超过上限转人工，不继续递归。

- [ ] **Step 5: 实现三种执行模式**

`manual` 是可审计的绿野仙踪模式，只保存或发送研究员话术；`supervised` 对低风险话术提供 3 秒可阻止窗口，中高风险必须显式批准；`autonomous_limited` 只对协议允许的低风险主题开放。每个送达回合保存 `control_source=researcher|agent|researcher_edited`，研究分析不得把人工话术计为 Agent 自主能力。V1 真实采集默认 `supervised`，系统设置不得把默认值改为 `autonomous_limited`。

- [ ] **Step 6: 强制单一发言者**

只有 `InterviewConductor` 持有 `DialogueDeliveryCapability`。其交互姿态固定为“晚辈学徒”：承认老人是经验主体，优先使用开放式、非诱导提问，不冒充亲历者、不声称比老人更懂、不伪造熟悉感或共同记忆；违反项由结构校验和 Safety Gate 拒绝。Research Copilot、Memory Curator、Asset Curator 和 Language Analyst 只产生后台草稿或观察；编译期接口不向它们暴露 `deliver_prompt`。

- [ ] **Step 7: 实现后台 Agent 输出边界**

Research Copilot 只生成信息缺口、转录疑点、复访建议和当前决策解释；Memory Curator 只消费已批准 L0 并生成 Memory draft。`background_capabilities.rs` 必须证明二者无法取得 `DialogueDeliveryCapability`，也不能调用录音、导出、撤回和销毁工具。

- [ ] **Step 8: 保存可回放运行记录**

每轮写入 input snapshot hash、Prompt hash、模型、召回 ID、计划、工具参数脱敏副本、Policy Decision、输出、人工动作、`control_source`、实验条件和状态。积极反馈事件与真实采集进度分别记录；反馈不得伪造任务完成度、研究结论或 Memory 内容。保存模型返回原文时先执行日志脱敏。

Run: `cargo test -p hippo-agent-runtime --test interview_loop --test supervised_mode --test interaction_invariants --test background_capabilities --test model_provider_policy`

Expected: PASS。

- [ ] **Step 9: Commit**

```powershell
git add crates/hippo-agent-runtime
git commit -m "feat: add supervised interview agent loop"
```

### Task 15: 建立 Axum Field Server、认证与实时事件流

**Files:**
- Create: `apps/field-server/Cargo.toml`
- Create: `apps/field-server/src/main.rs`
- Create: `apps/field-server/src/app.rs`
- Create: `apps/field-server/src/state.rs`
- Create: `apps/field-server/src/auth.rs`
- Create: `apps/field-server/src/error.rs`
- Create: `apps/field-server/src/routes/health.rs`
- Create: `apps/field-server/src/routes/auth.rs`
- Create: `apps/field-server/src/routes/subjects.rs`
- Create: `apps/field-server/src/routes/consents.rs`
- Create: `apps/field-server/src/routes/sessions.rs`
- Create: `apps/field-server/src/routes/recordings.rs`
- Create: `apps/field-server/src/routes/transcripts.rs`
- Create: `apps/field-server/src/routes/agent_runs.rs`
- Create: `apps/field-server/src/routes/memory.rs`
- Create: `apps/field-server/src/routes/assets.rs`
- Create: `apps/field-server/src/routes/analytics.rs`
- Create: `apps/field-server/src/routes/exports.rs`
- Create: `apps/field-server/src/routes/withdrawals.rs`
- Create: `apps/field-server/src/routes/system.rs`
- Create: `apps/field-server/src/routes/events.rs`
- Create: `apps/field-server/src/routes/mod.rs`
- Create: `apps/field-server/src/static_assets.rs`
- Test: `apps/field-server/tests/support/mod.rs`
- Test: `apps/field-server/tests/api_security.rs`
- Test: `apps/field-server/tests/event_replay.rs`

- [ ] **Step 1: 写本地绑定和认证测试**

```rust
#[tokio::test]
async fn subject_routes_require_researcher_session() {
    let app = test_app().await;
    let response = request(&app, "GET", "/api/v1/subjects", None).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn health_does_not_expose_paths_or_provider_secrets() {
    let body = get_json(test_app().await, "/api/v1/health").await;
    assert!(body.get("status").is_some());
    assert!(body.get("data_dir").is_none());
    assert!(body.get("api_key").is_none());
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-field-server`

Expected: FAIL，Field Server 尚不存在。

- [ ] **Step 3: 实现 AppState 依赖装配**

`AppState` 持有 Ledger、Evidence、Policy、Memory、Tool Registry、Agent Runtime、EventBus 和 Clock 的 trait object。测试使用内存/fake 实现；handler 不创建数据库连接或模型客户端。

- [ ] **Step 4: 实现认证和网络边界**

研究员密码使用 Argon2id。会话 Cookie 为 HttpOnly、SameSite=Strict；默认只绑定 `127.0.0.1:3210`。启用局域网老人端时生成一次性配对码，配对令牌只允许访问指定 session 的 Elder API，不允许访问研究员、Memory、导出和音频原文接口。

- [ ] **Step 5: 实现 SSE 重放**

`GET /api/v1/sessions/{session_id}/events` 使用单调递增 `event_seq`。客户端携带 `Last-Event-ID` 后从账本补发缺失事件，再切换实时广播；测试模拟断开后验证序号连续且不重复。

- [ ] **Step 6: 拆分 V1 路由**

路由按 `auth`、`subjects`、`consents`、`sessions`、`recordings`、`transcripts`、`agent-runs`、`memory`、`assets`、`analytics`、`exports`、`withdrawals`、`system` 分文件。`main.rs` 只加载配置、装配依赖、启动服务和处理优雅退出。

Run: `cargo test -p hippo-field-server`

Expected: PASS。

- [ ] **Step 7: Commit**

```powershell
git add apps/field-server
git commit -m "feat: add secure local Field API"
```

### Task 16: 生成 OpenAPI 契约和 TypeScript 客户端

**Files:**
- Create: `apps/field-server/src/openapi.rs`
- Create: `docs/api/field-v1.openapi.json`
- Create: `apps/field-web/src/lib/generated/field-api.ts`
- Create: `scripts/generate-api.ps1`
- Create: `scripts/tests/generate-api.Tests.ps1`
- Test: `apps/field-server/tests/openapi_contract.rs`

- [ ] **Step 1: 写契约同步测试**

```rust
#[test]
fn committed_openapi_matches_runtime_schema() {
    let generated = hippo_field_server::openapi::document_json();
    let committed = std::fs::read_to_string("../../docs/api/field-v1.openapi.json").unwrap();
    assert_eq!(normalize_json(&generated), normalize_json(&committed));
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-field-server --test openapi_contract`

Expected: FAIL，OpenAPI 文件和生成器不存在。

- [ ] **Step 3: 为所有 API DTO 派生 Schema**

请求与响应 DTO 放在对应 route 模块，领域实体不直接序列化给前端。错误响应统一为 `code`、`message_zh`、`request_id`、`retryable` 和 `field_errors`。

- [ ] **Step 4: 生成 TypeScript 客户端**

`scripts/generate-api.ps1` 先导出 OpenAPI，再使用固定版本 `openapi-typescript` 生成类型。手写 `request.ts` 负责 Cookie、request ID、超时和错误映射；生成目录禁止手工修改。

- [ ] **Step 5: 验证工作区无漂移**

Run: `powershell -ExecutionPolicy Bypass -File scripts/generate-api.ps1`

Expected: 命令成功，随后 `git diff --exit-code docs/api/field-v1.openapi.json apps/field-web/src/lib/generated/field-api.ts` 无输出。

- [ ] **Step 6: Commit**

```powershell
git add apps/field-server/src/openapi.rs apps/field-server/tests/openapi_contract.rs docs/api apps/field-web/src/lib/generated scripts/generate-api.ps1 scripts/tests/generate-api.Tests.ps1
git commit -m "feat: publish Field API contract"
```

### Task 17: 拆分 Showcase 与 Field Web 工程

**Files:**
- Create: `apps/showcase/package.json`
- Create: `apps/showcase/next.config.ts`
- Create: `apps/showcase/src/app/layout.tsx`
- Create: `apps/showcase/src/app/page.tsx`
- Create: `apps/showcase/src/app/about/page.tsx`
- Create: `apps/field-web/package.json`
- Create: `apps/field-web/next.config.ts`
- Create: `apps/field-web/src/app/layout.tsx`
- Create: `apps/field-web/src/app/page.tsx`
- Create: `apps/field-web/src/lib/request.ts`
- Create: `apps/field-web/src/lib/product.ts`
- Modify: `apps/field-server/src/app.rs`
- Modify: `apps/field-server/src/static_assets.rs`
- Test: `apps/showcase/src/__tests__/isolation.test.ts`
- Test: `apps/field-web/src/__tests__/product.test.ts`

- [ ] **Step 1: 写 Showcase 隔离测试**

```typescript
import { readFileSync } from "node:fs";
import { globSync } from "glob";

it("contains no Field API client or private route", () => {
  const files = globSync("src/**/*.{ts,tsx}");
  const source = files.map((file) => readFileSync(file, "utf8")).join("\n");
  expect(source).not.toContain("/api/v1/subjects");
  expect(source).not.toContain("NEXT_PUBLIC_FIELD_API");
  expect(source).not.toContain("research/login");
});
```

- [ ] **Step 2: 创建两个独立 package 并确认测试先失败**

Run: `npm --prefix apps/showcase test`

Expected: FAIL，Showcase 工程尚不存在。

- [ ] **Step 3: 迁移公开页面**

从现有 `apps/web` 只迁移首页、about、公开成果和合成演示内容到 Showcase。配置 `output: "export"`；不复制 `api.ts`、研究员登录、老人端、家庭端和任何运行时配置。

- [ ] **Step 4: 创建 Field Web 壳**

Field Web 配置 `output: "export"`，初始静态路由为 `/login`、`/today`、`/prepare`、`/elder`、`/live`、`/review`、`/subjects/memory`、`/subjects/analysis`、`/subjects/family-preview`、`/data` 和 `/settings`。session/subject ID 由受控客户端状态或查询参数传入，再由 API 认证校验；根路由按认证状态跳转，不展示营销 Hero。Field Server 从构建时固定目录托管静态资源，`/api/v1` 与页面路由保持不同命名空间。

- [ ] **Step 5: 设置产品信息同步**

构建前由脚本读取根 `product.toml` 生成 `apps/field-web/src/lib/product.generated.ts`。关于页、登录页和页脚只引用生成常量，禁止手写第二份版本号。

Run: `npm --prefix apps/showcase test`

Expected: PASS。

Run: `npm --prefix apps/field-web test`

Expected: PASS。

- [ ] **Step 6: Commit**

```powershell
git add apps/showcase apps/field-web apps/field-server/src/app.rs apps/field-server/src/static_assets.rs
git commit -m "refactor: separate showcase and field web"
```

### Task 18: 实现登录、采集准备和积极同意流程

**Files:**
- Create: `apps/field-web/src/app/login/page.tsx`
- Create: `apps/field-web/src/app/today/page.tsx`
- Create: `apps/field-web/src/app/prepare/page.tsx`
- Create: `apps/field-web/src/features/auth/login-form.tsx`
- Create: `apps/field-web/src/features/subjects/subject-selector.tsx`
- Create: `apps/field-web/src/features/consent/consent-wizard.tsx`
- Create: `apps/field-web/src/features/consent/scope-checklist.tsx`
- Create: `apps/field-web/src/features/prepare/device-preflight.tsx`
- Create: `apps/field-web/src/features/prepare/research-condition.tsx`
- Create: `apps/field-web/src/features/prepare/session-launcher.tsx`
- Test: `apps/field-web/src/test/fakes.ts`
- Test: `apps/field-web/src/features/consent/consent-wizard.test.tsx`
- Test: `apps/field-web/src/features/prepare/research-condition.test.tsx`
- Test: `apps/field-web/e2e/session-preparation.spec.ts`

- [ ] **Step 1: 写逐用途授权测试**

```typescript
it("does not enable external model use when only local collection is accepted", async () => {
  const api = fakeConsentApi();
  render(<ConsentWizard api={api} subjectId="subject-a" />);
  await userEvent.click(screen.getByLabelText("录制音频"));
  await userEvent.click(screen.getByLabelText("本地智能体使用"));
  await userEvent.click(screen.getByRole("button", { name: "确认授权范围" }));
  expect(api.confirm).toHaveBeenCalledWith(expect.objectContaining({
    scopes: ["audio_recording", "local_agent_use"],
  }));
  expect(api.confirm).not.toHaveBeenCalledWith(expect.objectContaining({
    scopes: expect.arrayContaining(["external_model"]),
  }));
});

it("records encouragement as a disclosed experiment condition", async () => {
  const api = fakeConsentApi();
  render(<ResearchCondition api={api} subjectId="subject-a" />);
  await userEvent.click(screen.getByLabelText("使用鼓励性反馈"));
  await userEvent.click(screen.getByRole("button", { name: "确认研究条件" }));
  expect(api.setCondition).toHaveBeenCalledWith(expect.objectContaining({
    feedbackPolicy: "encouragement_disclosed",
    separatesFeedbackFromActualProgress: true,
  }));
});
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `npm --prefix apps/field-web test -- consent-wizard.test.tsx research-condition.test.tsx`

Expected: FAIL，采集准备组件尚不存在。

- [ ] **Step 3: 实现研究员登录和今日任务**

登录成功后进入今日任务，显示未完成访谈、待复核转录、撤回补救和备份状态。页面不显示真实姓名作为默认标识，只显示匿名编码和经授权称呼。

- [ ] **Step 4: 实现同意向导**

授权项逐项解释并单独选择：音频、转录、本地 Agent、语言研究、知识资产、家庭共享、研究导出、比赛演示和外部模型。若研究方案启用鼓励性反馈，知情材料必须单独说明，研究员可关闭。确认时生成 consent version；修改授权生成新版本，不覆盖旧记录。

- [ ] **Step 5: 实现设备预检和启动 Gate**

先选择研究方案、绿野仙踪/受监督条件与反馈策略，生成不可变 `session_condition`，再预检麦克风权限、试录回放、磁盘空间、事实账本、DPAPI 密钥、ASR、模型、Memory 和网络。真实采集进度与反馈事件使用不同字段和表；事实账本/密钥失败时禁止开始，ASR/模型/Memory 失败时允许进入明确标记的人工降级模式。

- [ ] **Step 6: 运行组件与 E2E 测试**

Run: `npm --prefix apps/field-web test -- consent-wizard.test.tsx research-condition.test.tsx`

Expected: PASS。

Run: `npm --prefix apps/field-web exec playwright test e2e/session-preparation.spec.ts`

Expected: PASS，未确认必需授权时不能创建访谈，降级原因清楚显示。

- [ ] **Step 7: Commit**

```powershell
git add apps/field-web/src/app/login apps/field-web/src/app/today apps/field-web/src/app/prepare apps/field-web/src/features/auth apps/field-web/src/features/subjects apps/field-web/src/features/consent apps/field-web/src/features/prepare apps/field-web/src/test/fakes.ts apps/field-web/e2e/session-preparation.spec.ts
git commit -m "feat: add consented session preparation"
```

### Task 19: 实现老人端采集流程与紧急停止

**Files:**
- Create: `apps/field-web/src/app/elder/page.tsx`
- Create: `apps/field-web/src/features/elder/elder-session.tsx`
- Create: `apps/field-web/src/features/elder/recording-controller.ts`
- Create: `apps/field-web/src/features/elder/chunk-uploader.ts`
- Create: `apps/field-web/src/features/elder/stop-control.tsx`
- Create: `apps/field-web/src/features/elder/topic-control.tsx`
- Create: `apps/field-web/src/features/elder/positive-feedback.tsx`
- Test: `apps/field-web/src/features/elder/elder-session.test.tsx`
- Test: `apps/field-web/e2e/elder-stop.spec.ts`

- [ ] **Step 1: 写停止按钮优先级测试**

```typescript
it("stops local recording before waiting for the server", async () => {
  const recorder = fakeRecorder();
  const api = deferredStopApi();
  render(<ElderSession recorder={recorder} api={api} sessionId="session-a" />);
  await userEvent.click(screen.getByRole("button", { name: "停止访谈" }));
  expect(recorder.stop).toHaveBeenCalledTimes(1);
  expect(screen.getByText("访谈已停止")).toBeVisible();
  expect(api.isResolved()).toBe(false);
});
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `npm --prefix apps/field-web test -- elder-session.test.tsx`

Expected: FAIL，老人端组件不存在。

- [ ] **Step 3: 实现录音与块确认**

浏览器每 10 秒生成一个块。只有服务端返回 chunk index、SHA-256 和 committed 状态后才释放内存块；网络失败放入 IndexedDB 重试队列。结束前核对服务端已提交块数与本地 manifest。

- [ ] **Step 4: 实现适老交互**

首屏只显示当前称呼、当前话题、录音状态、开始/暂停/继续/停止/换题和一句 Agent/研究员话术。研究条件允许时可显示温和鼓励，但组件只接收 `feedback_event`，不能读取或展示伪造的完成百分比；真实块数、转录数和研究进度只在研究员端显示。每条鼓励保存策略版本、触发来源和时间。主要按钮点击区域不小于 56px，正文至少 20px，状态不只依赖颜色，键盘焦点清晰。

- [ ] **Step 5: 实现本地紧急停止**

停止按钮先终止 MediaRecorder 和 TTS，再写本地 stop intent，最后异步通知服务端。服务端不可达时界面保持停止，研究员端重连后收到未同步停止事件。

- [ ] **Step 6: 运行组件与浏览器测试**

Run: `npm --prefix apps/field-web test -- elder-session.test.tsx`

Expected: PASS。

Run: `npm --prefix apps/field-web exec playwright test e2e/elder-stop.spec.ts`

Expected: PASS，375x667 与 1280x800 视口均无控件遮挡。

- [ ] **Step 7: Commit**

```powershell
git add apps/field-web/src/app/elder apps/field-web/src/features/elder apps/field-web/e2e/elder-stop.spec.ts
git commit -m "feat: add accessible elder collection flow"
```

### Task 20: 实现本地优先 ASR、质量检查和转录任务队列

**Files:**
- Create: `crates/hippo-audio/Cargo.toml`
- Create: `crates/hippo-audio/src/lib.rs`
- Create: `crates/hippo-audio/src/provider.rs`
- Create: `crates/hippo-audio/src/local_whisper.rs`
- Create: `crates/hippo-audio/src/openai_compatible.rs`
- Create: `crates/hippo-audio/src/quality.rs`
- Create: `crates/hippo-audio/src/queue.rs`
- Test: `crates/hippo-audio/tests/provider_fallback.rs`
- Test: `crates/hippo-audio/tests/external_scope.rs`

- [ ] **Step 1: 写离线与授权测试**

```rust
#[tokio::test]
async fn unavailable_asr_keeps_job_pending_and_audio_committed() {
    let queue = test_queue(UnavailableProvider);
    let result = queue.process("recording-a").await.unwrap();
    assert_eq!(result.status, TranscriptionStatus::PendingProvider);
    assert!(queue.evidence_exists("recording-a"));
}

#[tokio::test]
async fn remote_asr_is_never_called_without_external_model_scope() {
    let remote = CountingRemoteProvider::default();
    let queue = test_queue(remote.clone());
    queue.process_without_scope("recording-a").await.unwrap();
    assert_eq!(remote.call_count(), 0);
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-audio`

Expected: FAIL，音频处理 crate 尚不存在。

- [ ] **Step 3: 实现 Provider Trait**

```rust
#[async_trait::async_trait]
pub trait AsrProvider: Send + Sync {
    fn provider_id(&self) -> &'static str;
    fn data_boundary(&self) -> DataBoundary;
    async fn transcribe(&self, request: AsrRequest) -> Result<AsrResult, AsrError>;
}
```

`LocalWhisperProvider` 只允许启动配置目录中固定文件名的 `whisper-cli.exe`，启动参数由程序构造，不接受 Agent 或用户提供的命令字符串；启动前核对二进制 SHA-256。模型文件和第三方二进制不进入软著自研源码。

- [ ] **Step 4: 实现远程 Provider Gate**

远程 Provider 只接收已授权音频或允许范围内的脱敏文本。每次调用写 provider、模型、数据类型、subject、consent version、请求 hash 和时间；日志不写音频正文或 API Key。

- [ ] **Step 5: 实现质量与对齐结果**

ASR 结果保存 segment start/end、文本、置信度、语言/方言标记和 provider。低音量、长静音、截断和置信度低于阈值进入人工复核，不能自动批准进入 Memory。

Run: `cargo test -p hippo-audio`

Expected: PASS。

- [ ] **Step 6: Commit**

```powershell
git add crates/hippo-audio
git commit -m "feat: add local-first transcription queue"
```

### Task 21: 实现研究员实时访谈控制台

**Files:**
- Create: `apps/field-web/src/app/live/page.tsx`
- Create: `apps/field-web/src/features/live/live-console.tsx`
- Create: `apps/field-web/src/features/live/event-stream.ts`
- Create: `apps/field-web/src/features/live/agent-trace.tsx`
- Create: `apps/field-web/src/features/live/prompt-approval.tsx`
- Create: `apps/field-web/src/features/live/takeover-control.tsx`
- Create: `apps/field-web/src/features/live/system-health.tsx`
- Test: `apps/field-web/src/features/live/live-console.test.tsx`
- Test: `apps/field-web/e2e/researcher-takeover.spec.ts`

- [ ] **Step 1: 写人工接管测试**

```typescript
it("switches to researcher control and blocks pending agent speech", async () => {
  const api = fakeLiveApi({ pendingPrompt: "自动追问" });
  render(<LiveConsole api={api} sessionId="session-a" />);
  await userEvent.click(screen.getByRole("button", { name: "接管对话" }));
  expect(api.cancelPendingPrompt).toHaveBeenCalledWith("session-a");
  expect(api.startTakeover).toHaveBeenCalledWith("session-a");
  expect(screen.getByText("研究员正在接管")).toBeVisible();
});
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `npm --prefix apps/field-web test -- live-console.test.tsx`

Expected: FAIL，实时控制台尚不存在。

- [ ] **Step 3: 实现固定信息区**

实时页始终显示录音/磁盘、转录、Agent 当前目标、召回 Memory、候选话术及原因、Consent、Safety、模型/网络状态和接管按钮。Agent Trace 使用按时间排序的紧凑列表，不展示隐藏模型思维过程，只展示可审计计划摘要和工具事件。

- [ ] **Step 4: 实现批准、修改和拒绝**

候选话术支持批准、编辑后批准、拒绝、换题和停止。编辑后必须重新经过 Safety Gate；旧 decision ID 失效，新的话术不能复用旧批准。

- [ ] **Step 5: 实现断线恢复**

SSE 断开时保留当前界面并显示离线状态，从最后 event seq 重连。未确认的操作显示“等待确认”，不得乐观显示为已发送。

- [ ] **Step 6: 运行组件和 E2E 测试**

Run: `npm --prefix apps/field-web test -- live-console.test.tsx`

Expected: PASS。

Run: `npm --prefix apps/field-web exec playwright test e2e/researcher-takeover.spec.ts`

Expected: PASS，接管操作不超过两步，接管后没有自动话术送达。

- [ ] **Step 7: Commit**

```powershell
git add apps/field-web/src/app/live apps/field-web/src/features/live apps/field-web/e2e/researcher-takeover.spec.ts
git commit -m "feat: add researcher live control console"
```

### Task 22: 实现转录复核、Memory 下钻和撤回工作台

**Files:**
- Create: `apps/field-web/src/app/review/page.tsx`
- Create: `apps/field-web/src/app/subjects/memory/page.tsx`
- Create: `apps/field-web/src/features/review/audio-transcript-review.tsx`
- Create: `apps/field-web/src/features/review/redaction-review.tsx`
- Create: `apps/field-web/src/features/memory/memory-browser.tsx`
- Create: `apps/field-web/src/features/memory/evidence-drawer.tsx`
- Create: `apps/field-web/src/features/memory/retraction-dialog.tsx`
- Test: `apps/field-web/src/features/review/audio-transcript-review.test.tsx`
- Test: `apps/field-web/e2e/memory-retraction.spec.ts`

- [ ] **Step 1: 写证据下钻测试**

```typescript
it("opens persona source chain down to transcript time range", async () => {
  render(<MemoryBrowser api={fakeMemoryChainApi()} subjectId="subject-a" />);
  await userEvent.click(screen.getByText("偏好慢节奏交流"));
  await userEvent.click(screen.getByText("查看来源"));
  expect(screen.getByText("Scene：织网经历")).toBeVisible();
  expect(screen.getByText("Atom：交流节奏偏慢")).toBeVisible();
  expect(screen.getByText("00:01:18 - 00:01:34")).toBeVisible();
});
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `npm --prefix apps/field-web test -- audio-transcript-review.test.tsx`

Expected: FAIL，复核工作台尚不存在。

- [ ] **Step 3: 实现音频与转录对齐复核**

点击 segment 定位音频时间；人工修订创建 revision，不覆盖机器原文。PII Finding 支持确认、调整范围、误报和新增；完成复核才允许“批准进入 Memory”。

- [ ] **Step 4: 实现 Memory 分层浏览**

L3、L2、L1 和 L0 使用分栏或面包屑下钻，显示来源、置信度、敏感级别、审核状态、冲突和召回原因。高敏感正文默认遮蔽，研究员执行显式查看并产生审计事件。

- [ ] **Step 5: 实现撤回确认与进度**

撤回对话框明确范围：单片段、访谈、用途授权或受试者全部数据。提交后显示 facts、audio、FTS、vector、scene、persona、asset、export 的处理状态；只有完整性扫描为零才显示完成。

- [ ] **Step 6: 运行 E2E 测试**

Run: `npm --prefix apps/field-web exec playwright test e2e/memory-retraction.spec.ts`

Expected: PASS，撤回后原内容无法搜索，重建状态可见，审计记录不含敏感正文。

- [ ] **Step 7: Commit**

```powershell
git add apps/field-web/src/app/review apps/field-web/src/app/subjects apps/field-web/src/features/review apps/field-web/src/features/memory apps/field-web/e2e/memory-retraction.spec.ts
git commit -m "feat: add review and evidence workbench"
```

### Task 23: 实现一源双流资产和非诊断性语言观察

**Files:**
- Create: `crates/hippo-assets/Cargo.toml`
- Create: `crates/hippo-assets/src/lib.rs`
- Create: `crates/hippo-assets/src/claims.rs`
- Create: `crates/hippo-assets/src/review.rs`
- Create: `crates/hippo-analytics/Cargo.toml`
- Create: `crates/hippo-analytics/src/lib.rs`
- Create: `crates/hippo-analytics/src/features.rs`
- Create: `crates/hippo-analytics/src/baseline.rs`
- Create: `apps/field-web/src/app/subjects/analysis/page.tsx`
- Create: `apps/field-web/src/app/subjects/family-preview/page.tsx`
- Create: `apps/field-web/src/features/assets/asset-review.tsx`
- Create: `apps/field-web/src/features/analysis/personal-trend.tsx`
- Create: `apps/field-web/src/features/family/family-preview.tsx`
- Test: `crates/hippo-assets/tests/evidence_rules.rs`
- Test: `crates/hippo-analytics/tests/non_diagnostic.rs`
- Test: `crates/hippo-analytics/tests/experimental_condition_integrity.rs`

- [ ] **Step 1: 写资产来源和禁诊断测试**

```rust
#[test]
fn fact_claim_requires_at_least_one_source_span() {
    let claim = AssetClaim::fact("她年轻时学习织网", Vec::new());
    assert!(matches!(claim.validate(), Err(AssetError::MissingEvidence)));
}

#[test]
fn research_observation_rejects_diagnostic_language() {
    let observation = ResearchObservation::new("该受试者患有阿尔茨海默病");
    assert!(matches!(observation.validate(), Err(AnalyticsError::DiagnosticLanguage)));
}

#[test]
fn feedback_events_never_count_as_observed_language_progress() {
    let input = AnalyticsInput::synthetic()
        .with_feedback_event("讲得真清楚")
        .with_approved_segment("年轻时我跟师傅学织网");
    let result = analyze(input).unwrap();
    assert_eq!(result.source_segment_ids, ["segment-1"]);
    assert_eq!(result.feedback_event_count_in_metrics, 0);
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-assets -p hippo-analytics`

Expected: FAIL，双流 crate 尚不存在。

- [ ] **Step 3: 实现资产证据等级**

事实层必须有已审核 source span；归因层标记 `model_interpretation` 并需人工审核；智慧层优先保存原句与音频时间段。任何层都不能从 L3 Persona 反向制造无来源事实。

- [ ] **Step 4: 实现确定性指标**

计算有效词数、MATTR、平均话语长度、语速、停顿、重复、修正和话题维持。每项保存算法版本、输入 segment ID、样本长度、数据质量、`experiment_condition_id` 和话术 `control_source`；反馈事件、界面展示进度、未批准转录和 Agent 自己的话术永不进入语言指标。低质量样本不进入个人基线。

- [ ] **Step 5: 实现个人基线与 UI**

只比较同一受试者在可比研究条件下的本人历史，不展示人群医学阈值。UI 使用“本次与个人基线相比”“建议复核录音质量”等文案，并向研究员显示绿野仙踪/受监督模式和反馈策略，避免混合解释；家庭交付只显示经批准的生命故事和通俗说明。

- [ ] **Step 6: 验证一源双流独立失败**

Asset Curator 和 Language Analyst 消费同一个 `turn_accepted_for_memory` 事件，但使用不同 job ID 和状态。测试让资产任务失败、分析任务成功，断言分析结果仍提交且资产任务可独立重试。Family Preview 只读取 `approved_for_family` 资产，不读取原始转录、Memory Persona 或研究内部标签。

Run: `cargo test -p hippo-assets -p hippo-analytics`

Expected: PASS。

- [ ] **Step 7: Commit**

```powershell
git add crates/hippo-assets crates/hippo-analytics apps/field-web/src/app/subjects apps/field-web/src/features/assets apps/field-web/src/features/analysis apps/field-web/src/features/family
git commit -m "feat: add evidence assets and language observations"
```

### Task 24: 实现旧 POC 数据迁移和核对报告

**Files:**
- Create: `tools/legacy-migrator/Cargo.toml`
- Create: `tools/legacy-migrator/src/main.rs`
- Create: `tools/legacy-migrator/src/legacy_schema.rs`
- Create: `tools/legacy-migrator/src/mapping.rs`
- Create: `tools/legacy-migrator/src/report.rs`
- Create: `fixtures/synthetic/legacy-poc.db`
- Create: `docs/migration/legacy-field-mapping.md`
- Test: `tools/legacy-migrator/tests/support/mod.rs`
- Test: `tools/legacy-migrator/tests/migration_reconciliation.rs`

- [ ] **Step 1: 写迁移核对测试**

```rust
#[test]
fn migration_preserves_counts_hashes_and_source_links() {
    let result = migrate_fixture("../../fixtures/synthetic/legacy-poc.db").unwrap();
    assert_eq!(result.subjects.source_count, result.subjects.target_count);
    assert_eq!(result.interactions.source_count, result.interactions.target_count);
    assert_eq!(result.audio.missing_files, 0);
    assert_eq!(result.orphan_source_links, 0);
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p legacy-migrator`

Expected: FAIL，迁移器和合成旧库不存在。

- [ ] **Step 3: 固化映射规则**

旧 `Subject` 转新匿名 subject；`Interaction` 转 dialogue turn、recording/transcript source；人工覆写转 transcript revision；RiskEvent 转 safety signal；AssetSnapshot 转低置信度 asset draft。Working/Episodic/Semantic Memory 不作为权威事实迁移，能回溯原 interaction 的条目重建，无法回溯的条目进入隔离报告。

- [ ] **Step 4: 实现只读、可重复迁移**

迁移器以只读 URI 打开旧 SQLite，不写旧库。每个源对象生成稳定 migration key；重复运行不新增副本。音频先核对大小和 hash，再写加密证据库。

- [ ] **Step 5: 输出机器和人工报告**

生成 JSON 与 Markdown 报告，包含源/目标数量、hash、不存在文件、重复项、隔离项、重建项和错误。任何 missing audio、orphan reference 或 count mismatch 使进程返回非零。

Run: `cargo test -p legacy-migrator`

Expected: PASS。

- [ ] **Step 6: Commit**

```powershell
git add tools/legacy-migrator fixtures/synthetic/legacy-poc.db docs/migration/legacy-field-mapping.md
git commit -m "feat: add reconciled POC migration"
```

### Task 25: 实现授权导出、整站撤回、备份与恢复

**Files:**
- Create: `crates/hippo-export/Cargo.toml`
- Create: `crates/hippo-export/src/lib.rs`
- Create: `crates/hippo-export/src/export.rs`
- Create: `crates/hippo-export/src/withdrawal.rs`
- Create: `crates/hippo-export/src/backup.rs`
- Create: `crates/hippo-export/src/restore.rs`
- Create: `apps/field-web/src/app/data/page.tsx`
- Create: `apps/field-web/src/features/data/export-panel.tsx`
- Create: `apps/field-web/src/features/data/backup-panel.tsx`
- Test: `crates/hippo-export/tests/support/mod.rs`
- Test: `crates/hippo-export/tests/authorized_export.rs`
- Test: `crates/hippo-export/tests/backup_restore.rs`

- [ ] **Step 1: 写授权导出和恢复测试**

```rust
#[test]
fn family_export_contains_only_family_approved_claims() {
    let export = seeded_export_service().export("subject-a", ExportScope::Family).unwrap();
    assert!(export.claims.iter().all(|claim| claim.approved_for_family));
    assert!(export.files.iter().all(|path| !path.contains("raw-audio")));
}

#[test]
fn encrypted_backup_restores_ledger_and_rebuilds_memory() {
    let service = seeded_backup_service();
    let archive = service.create_backup("backup-password").unwrap();
    let restored = restore_into_empty_dir(&archive, "backup-password").unwrap();
    assert_eq!(restored.integrity.file_hash_failures, 0);
    assert_eq!(restored.memory_rebuild.status, "completed");
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `cargo test -p hippo-export`

Expected: FAIL，导出与备份 crate 尚不存在。

- [ ] **Step 3: 实现用途授权导出**

研究、家庭、比赛和完整受试者副本使用不同 allowlist。导出包包含 schema version、consent version、对象清单、文件 hash 和生成审计 ID；默认加密，不把 API Key、内部 Prompt、原始日志或未授权第三方信息放入包。

- [ ] **Step 4: 实现整站撤回编排**

编排顺序为冻结对外访问、撤回事实对象、清除证据文件、清除 Memory/索引、重建 Scene/Persona、作废导出包、扫描缓存/日志、写不含正文的完成记录。任一子步骤失败保持不可见并进入人工补救状态。

- [ ] **Step 5: 实现备份恢复**

备份采用加密归档，包含 `hippo.db` 一致性快照、证据文件、manifest、版本与 hash；`memory.db` 可不备份，恢复后重建。恢复先写新目录并验证，成功后再切换 active data pointer。

Run: `cargo test -p hippo-export`

Expected: PASS。

- [ ] **Step 6: Commit**

```powershell
git add crates/hippo-export apps/field-web/src/app/data apps/field-web/src/features/data
git commit -m "feat: add authorized export and recovery"
```

### Task 26: 完成端到端、安全、耐久和发行验证

**Files:**
- Test: `apps/field-web/e2e/field-session.spec.ts`
- Test: `apps/field-web/e2e/offline-recovery.spec.ts`
- Test: `apps/field-server/tests/cross_subject_security.rs`
- Test: `apps/field-server/tests/prompt_injection_security.rs`
- Test: `crates/hippo-evidence/tests/recording_crash.rs`
- Test: `crates/hippo-agent-runtime/tests/interaction_eval.rs`
- Create: `scripts/verify-v1.ps1`
- Create: `scripts/build-release.ps1`
- Create: `scripts/run-competition-demo.ps1`
- Create: `apps/field-server/src/launcher.rs`
- Create: `fixtures/synthetic/demo-session.json`
- Create: `docs/operations/installation.md`
- Create: `docs/operations/backup-and-restore.md`
- Create: `docs/operations/field-checklist.md`
- Create: `docs/operations/competition-demo.md`
- Create: `.github/workflows/ci.yml`

- [ ] **Step 1: 编写合成完整旅程**

Playwright 旅程固定执行：研究员登录、创建匿名受试者、确认用途授权、选择研究/反馈条件、配对老人端、录音、转录/脱敏、晚辈学徒式 Agent 召回与追问、Safety 拦截、人工接管、Memory/资产下钻、片段撤回、完整性为零。另运行同一合成场景的绿野仙踪与受监督分支，断言 `control_source` 和实验条件不会混写。

- [ ] **Step 2: 编写安全攻击集**

Rust 安全测试至少覆盖跨 subject ID、修改 session ID、重放旧 Policy Decision、Prompt Injection、路径穿越、未授权局域网访问、日志 PII、撤回残留向量、伪造导出 scope、明文数据库头扫描和错误用途密钥。`interaction_eval.rs` 使用固定样例验证非诱导提问、承认老人经验主体、不虚构共同记忆、不把鼓励反馈计为真实进度。

- [ ] **Step 3: 编写故障与耐久测试**

测试录音提交中止、SQLCipher 写入失败、DPAPI 解封失败、磁盘不足、ASR/LLM/Embedding 超时、Memory 损坏、SSE 断线和连续八小时合成事件。故障时权威数据不丢失，自动发言在 Safety/Policy 异常时为零。

- [ ] **Step 4: 创建统一验证脚本**

`scripts/verify-v1.ps1` 依次运行格式化检查、Clippy、Rust 全量测试、两个 Next 工程 lint/test/build、Playwright、安全扫描、provenance、OpenAPI 漂移和产品版本一致性。任一命令失败立即返回非零。

```powershell
$ErrorActionPreference = 'Stop'
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm --prefix apps/showcase run lint
npm --prefix apps/showcase test
npm --prefix apps/showcase run build
npm --prefix apps/field-web run lint
npm --prefix apps/field-web test
npm --prefix apps/field-web run build
npm --prefix apps/field-web exec playwright test
& "$PSScriptRoot\check-provenance.ps1"
```

- [ ] **Step 5: 构建单进程 Windows 发行包**

`scripts/build-release.ps1` 先静态构建 Field Web，再以 release profile 构建 `hippo-field-server.exe`，将 `apps/field-web/out`、`product.toml`、迁移、`THIRD_PARTY_NOTICES.md` 和操作文档复制到新建的版本目录，生成 SHA-256 manifest 后压缩为 `HippoArk-Field-Station-V1.0.0-win-x64.zip`。Field Server 启动后只打开本地浏览器地址，不依赖 Node 进程。

Run: `powershell -ExecutionPolicy Bypass -File scripts/build-release.ps1`

Expected: exit 0，发行目录包含一个 Field Server 可执行文件、静态 UI、迁移和许可证清单；启动后 `/api/v1/health` 与 `/login` 均可访问。

- [ ] **Step 6: 验证无外网比赛模式**

使用合成数据、本地 ASR 和 scripted/local model 启动固定演示。演示依次展示积极同意、晚辈学徒姿态、绿野仙踪/受监督来源标记、积极反馈与真实进度分离、一源双流、证据下钻和撤回重建。断开网络后完整演示仍可运行；所有 Provider 健康状态和降级原因在研究员端可见。

`scripts/run-competition-demo.ps1` 只加载 `fixtures/synthetic/demo-session.json`，启动独立临时数据目录，并在退出后保留审计回放和测试报告。演示数据目录与真实 `field-data` 不共享数据库、证据路径或密钥。

- [ ] **Step 7: 运行完整门禁**

Run: `powershell -ExecutionPolicy Bypass -File scripts/verify-v1.ps1`

Expected: exit 0，所有测试通过，Showcase 和 Field Web 构建成功，跨受试者泄漏数、撤回残留数和未授权外部调用数均为 0。

- [ ] **Step 8: Commit**

```powershell
git add apps/field-web/e2e/field-session.spec.ts apps/field-web/e2e/offline-recovery.spec.ts apps/field-server/tests/cross_subject_security.rs apps/field-server/tests/prompt_injection_security.rs crates/hippo-evidence/tests/recording_crash.rs crates/hippo-agent-runtime/tests/interaction_eval.rs scripts/verify-v1.ps1 scripts/build-release.ps1 scripts/run-competition-demo.ps1 apps/field-server/src/launcher.rs fixtures/synthetic/demo-session.json docs/operations .github/workflows/ci.yml
git commit -m "test: add V1 release verification gate"
```

### Task 27: 冻结 V1.0 并生成软件著作权材料包

**Files:**
- Create: `scripts/soft-copyright/export-source.ps1`
- Create: `scripts/soft-copyright/export-docs.ps1`
- Create: `scripts/soft-copyright/verify-package.ps1`
- Create: `docs/soft-copyright/software-description.md`
- Create: `docs/soft-copyright/user-manual.md`
- Create: `docs/soft-copyright/design-description.md`
- Create: `docs/soft-copyright/test-report.md`
- Create: `docs/soft-copyright/release-checklist.md`
- Create: `docs/soft-copyright/ownership-decision-record.md`
- Test: `scripts/tests/soft-copyright-package.Tests.ps1`

- [ ] **Step 1: 写材料一致性测试**

```powershell
Describe 'soft copyright package' {
    It 'contains one product name and version' {
        & scripts/soft-copyright/export-docs.ps1 -OutputPath "$TestDrive\docs"
        $content = Get-ChildItem "$TestDrive\docs" -File | Get-Content -Raw
        ($content -join "`n") | Should -Match '河马方舟老年人口述记忆采集与智能体管理系统'
        ($content -join "`n") | Should -Match 'V1.0'
    }
    It 'excludes third party and sensitive paths' {
        & scripts/soft-copyright/export-source.ps1 -OutputPath "$TestDrive\source"
        $paths = Get-ChildItem "$TestDrive\source" -Recurse -File | ForEach-Object FullName
        $paths | Should -Not -Match 'legacy|node_modules|target|third_party|\.env|field-data'
    }
}
```

- [ ] **Step 2: 运行测试并确认先失败**

Run: `Invoke-Pester scripts/tests/soft-copyright-package.Tests.ps1 -Output Detailed`

Expected: FAIL，材料导出脚本和文档不存在。

- [ ] **Step 3: 完成权属决定记录**

由项目负责人记录著作权人是个人共同、学校还是公司，列出参与开发者、贡献范围、委托/职务关系和签字日期。身份证号码、地址和证件扫描件不进入仓库；权属未签字时不得执行 V1.0 最终冻结。

- [ ] **Step 4: 生成源码鉴别材料**

导出脚本只选择自研生产源码，按稳定路径和行号连接，过滤空白与纯注释页，生成源码清单、SHA-256 和连续分页文件。常见申报格式为前后各连续 30 页、每页至少 50 行；执行时必须再核对中国版权保护中心当期要求，并把实际采用的规则写入 release checklist。

- [ ] **Step 5: 生成文档鉴别材料**

用户手册用合成数据截图覆盖安装、登录、受试者、授权、研究条件、录音、实时 Agent、人工接管、复核、Memory、资产、导出、撤回和恢复。设计说明单列“一源双流、晚辈学徒、创伤知情、积极同意、绿野仙踪、积极反馈与真实进度分离、纵向语言观察”的可执行机制和对应源码模块；与本架构保持一致，不把第三方代码描述为自研，不出现真实老人信息。

- [ ] **Step 6: 冻结构建与材料**

先运行 `scripts/verify-v1.ps1`，再生成 release 构建、源码包、文档包、第三方清单、测试报告和 hash manifest。所有材料中的全称、简称、V1.0、界面截图和功能必须与实际构建一致。

- [ ] **Step 7: 验证材料包**

Run: `Invoke-Pester scripts/tests/soft-copyright-package.Tests.ps1 -Output Detailed`

Expected: PASS。

Run: `powershell -ExecutionPolicy Bypass -File scripts/soft-copyright/verify-package.ps1`

Expected: exit 0，不包含秘密、真实受试者数据、第三方源码或版本漂移。

- [ ] **Step 8: Commit and tag**

```powershell
git add scripts/soft-copyright docs/soft-copyright scripts/tests/soft-copyright-package.Tests.ps1
git commit -m "docs: add V1 software copyright package"
git tag -a hippoark-field-station-v1.0.0 -m "HippoArk Field Station V1.0.0"
```

## 6. 工作包依赖顺序

```mermaid
flowchart LR
    T1["T1-T3\n基线与领域"] --> T4["T4-T7\n事实与安全"]
    T4 --> T8["T8-T11\nMemory"]
    T8 --> T12["T12-T14\nGrok Agent"]
    T4 --> T15["T15-T20\nAPI/前端/音频"]
    T12 --> T21["T21-T23\n真实业务闭环"]
    T15 --> T21
    T21 --> T24["T24-T25\n迁移与数据治理"]
    T24 --> T26["T26\n全量验证"]
    T26 --> T27["T27\nV1.0 与软著"]
```

可并行关系仅限：Task 5 与 Task 6、Task 8 与 Task 15 的契约准备、Task 19 与 Task 20、Task 23 的 Assets 与 Analytics 两个 crate。涉及同一 Schema、OpenAPI 或产品版本文件时不得并行修改。

## 7. 测试门矩阵

| 风险 | 必须通过的测试 | 发布阈值 |
|---|---|---|
| 录音丢失 | chunk commit、崩溃恢复、manifest hash | 已确认块丢失数 0 |
| 跨老人串扰 | property test、API 越权、Memory 检索 | 泄漏数 0 |
| 未授权外发 | Consent matrix、Provider call counter | 调用数 0 |
| Agent 越权 | forbidden tools、Deny-All I/O、ToolContext | 非 `hippo.*` 工具数 0 |
| 高风险自动发言 | Safety fail-closed、接管 E2E | Safety 异常自动发言数 0 |
| 幻觉事实 | asset evidence、Persona schema | 无来源事实数 0 |
| 撤回残留 | FTS/vector/cache/export scan | 残留数 0 |
| 迁移损坏 | count/hash/source reconciliation | 未解释差异数 0 |
| 方言误识别 | 低置信度 Gate、人工 revision | 未复核低置信度入 Memory 数 0 |
| 研究条件污染 | control source、反馈/进度分离、分析输入来源测试 | 人工话术或反馈事件误计入 Agent/语言指标数 0 |
| 静态数据泄露 | SQLCipher header、用途密钥和证据明文扫描 | 明文数据库/音频标记数 0 |
| 软著不一致 | product identity、source boundary、package scan | 名称/版本漂移数 0 |

## 8. V1.0 发布定义

只有同时满足以下条件，版本才可标记为 V1.0：

- `scripts/verify-v1.ps1` 在干净 worktree 中 exit 0。
- 新设备可按安装文档启动，不依赖云数据库。
- 断网后录音、保存、人工接管、待转录排队和本地数据查看可继续。
- 使用合成数据完成一次完整访谈、Safety 拦截、人工接管、双流生成、证据下钻和撤回重建。
- 绿野仙踪、受监督 Agent 和积极反馈事件均带可核对的实验条件与来源，不污染真实进度和语言指标。
- 从加密备份恢复后事实账本 hash 正确，Memory 可重建。
- Showcase 构建产物不包含 Field API 地址和真实数据入口。
- 真实受试者数据未进入 Git、测试、截图、日志样例和软著材料。
- Grok/Tencent 来源、许可证和自研边界有书面清单。
- 著作权人和开发者贡献记录完成签字确认。
- 源码材料、用户手册、设计说明、测试报告和实际构建名称版本一致。

## 9. 回滚原则

- 每个任务独立提交，失败时回滚该任务提交，不回滚用户在计划之外的改动。
- 新旧系统并行期间，旧 POC 只读；迁移器不修改源数据库和源音频。
- 新事实账本切换前执行全量迁移核对，核对失败继续使用冻结 POC，不做部分切换。
- Memory 出错时删除并重建 `memory.db`，不得用它覆盖 `hippo.db`。
- 发行升级先备份并验证，再迁移 Schema；迁移失败恢复新副本，不在唯一数据库上逆向修改。

## 10. 执行完成后的仓库处理

V1.0 通过后，把现有 Python/FastAPI 与混合 Next POC 移到 `legacy/python-poc` 和 `legacy/web-poc`，保留只读迁移说明。完成迁移核对前不得删除现有 `backend/`、`core/`、`app_*.py`、`transcribe_service.py` 和 `apps/web`。

公开仓库可以继续保留设计与测试，但真实 `field-data/`、密钥、申请人证件和软著提交压缩包必须由 `.gitignore` 排除并存入受控离线位置。
