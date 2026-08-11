# HippoArk Local Real Pilot 设计说明

> 文档状态：已获方向确认，待用户复核  
> 编制日期：2026-08-11  
> 适用范围：HippoArk Field Station 从 `synthetic-demo` 迈向真实本地采集的第一阶段  
> 核心决策：先补齐真实录音本地采集、证据落盘、会话状态和人工降级闭环，不把大模型、ASR 或自动 Memory 作为第一阶段硬依赖

## 1. 背景

当前 Field Station V1 已经可以完成比赛演示闭环，但发行启动器只支持 `synthetic-demo`，并且后端装配的是 `NoopEvidence`、`NoopMemory`、`NoopAgentRuntime` 等占位端口。老人端前端已经具备浏览器录音、分块队列、停止本地优先等交互雏形，但真实 chunk 上传、stop 同步、证据目录落盘和研究员端真实会话状态还没有形成完整后端闭环。

`local-real-pilot` 是真实可用路线的第一阶段。它不追求立即实现全自动智能体，而是先建立真实老人语言信息进入系统时最关键的安全底座：录音能保存、来源能追溯、停止能生效、失败能显式降级、真实数据不混入比赛 demo 或 Git。

## 2. 目标

第一阶段完成以下能力：

1. 新增 `local-real-pilot` 启动模式，与 `synthetic-demo` 物理隔离。
2. 在本地受控 `field-data/` 目录中初始化真实采集所需目录结构。
3. 支持老人端录音 chunk 上传到本地后端。
4. 后端为每个 chunk 计算 sha256、记录大小、时间、subject、session 和 chunk index。
5. 后端把 chunk 写入 subject/session 隔离路径，并追加 manifest。
6. 支持老人端 stop 事件同步，stop 失败时老人端仍已本地停止。
7. 研究员端可以查看 session 是否存在真实本地采集数据、chunk 数、最后上传时间和 stop 状态。
8. ASR、模型、Memory 不可用时进入人工降级模式，而不是阻断真实录音采集。
9. 保持 `synthetic-demo` 比赛演示不读取真实数据，不共享真实数据目录。

## 3. 非目标

第一阶段明确不做以下内容：

1. 不实现外部大模型自动追问。
2. 不实现真实 ASR 转录。
3. 不实现 L0-L3 Memory 自动生成。
4. 不实现家庭端真实共享。
5. 不实现云数据库。
6. 不把真实老人数据、真实录音、真实转录或真实截图写入测试 fixture、Git 或软著材料。
7. 不把 `.env.example` 中旧 Python/Streamlit 变量作为当前 Field Station 的真实运行配置入口。

## 4. 模式边界

Field Server 启动模式扩展为：

```text
synthetic-demo      比赛与软著演示，只加载 fixtures/synthetic/demo-session.json
local-real-pilot    真实本地采集试点，只使用本地 field-data，不读取合成 demo 作为事实源
```

`synthetic-demo` 的行为保持不变：

- 不使用云数据库。
- 不读真实 `field-data/`。
- 不允许真实老人资料进入演示报告。
- 仍服务现有比赛 E2E 和发布门禁。

`local-real-pilot` 的行为：

- 必须绑定 loopback 地址，默认 `127.0.0.1:3210`。
- 必须指定或创建本地数据目录，默认仓库外或显式 `field-data/`。
- 如果存在 `DATABASE_URL` 或 `HIPPO_CLOUD_DATABASE_URL`，拒绝启动。
- 不加载 synthetic fixture 作为业务事实。
- 真实证据目录、ledger、manifest 和日志都必须位于 `HIPPO_FIELD_DATA_DIR` 下。

## 5. 本地数据目录

推荐目录结构：

```text
field-data/
  ledger/
    pilot-ledger.jsonl
  evidence/
    subjects/
      {subject_id}/
        sessions/
          {session_id}/
            raw-audio/
              chunk-000000.webm
              chunk-000001.webm
            manifest.jsonl
            stop.json
  logs/
    audit.jsonl
```

第一阶段使用 append-only JSONL 作为 pilot ledger，避免在同一阶段同时引入 SQLCipher 真实装配复杂度。已有 Rust `hippo-ledger`、`hippo-evidence`、`hippo-memory` 继续作为最终生产端口方向；`local-real-pilot` 先以文件型 adapter 建立端到端可用性，后续再替换为加密 ledger adapter。

所有路径组件必须使用安全编码后的 `subject_id` 和 `session_id`，禁止路径穿越、绝对路径和空白 ID。

## 6. 后端端口与 adapter

新增或扩展以下本地 adapter：

### 6.1 PilotLedger

职责：

- 记录 session 创建事件。
- 记录 pairing code 创建事件。
- 记录 recording chunk committed 事件。
- 记录 elder stop 事件。
- 提供 session summary 查询。
- 启动时从 `pilot-ledger.jsonl` 和 evidence manifest 重建内存索引。

### 6.2 PilotEvidence

职责：

- 接收 chunk bytes 和 manifest。
- 计算 sha256。
- 校验 chunk index 不倒退、不重复覆盖不同 hash。
- 将 chunk 写入 `raw-audio/`。
- 向 `manifest.jsonl` 追加不可变记录。
- 对重复上传且 hash 一致的 chunk 返回幂等成功。
- 对重复上传但 hash 不一致返回冲突错误。

### 6.3 PilotSessionStore

现有 `SessionStore` 继续负责 researcher cookie、pairing code 和 elder session token。`local-real-pilot` 不把 pairing code 当作长期事实认证；它只用于一次性绑定老人端浏览器和 session。

## 7. API 设计

第一阶段新增或补齐以下 API：

### 7.1 创建真实会话

```http
POST /api/v1/sessions/{session_id}/pairing-codes
```

当前接口已存在。`local-real-pilot` 下需要额外记录 session 创建审计事件，并确保 session 进入 summary。

### 7.2 上传录音 chunk

```http
POST /api/v1/elder/sessions/{session_id}/chunks
Content-Type: multipart/form-data
```

字段：

- `audio`：浏览器录音 blob。
- `manifest`：JSON 字符串，包含 `sessionId`、`subjectId`、`index`、`createdAt`、`mimeType`、`size`、前端预计算 `sha256`。

后端响应：

```json
{
  "committed": true,
  "index": 0,
  "sha256": "hex",
  "committedAt": "2026-08-11T00:00:00Z"
}
```

校验规则：

- elder session cookie 必须存在并绑定到同一 `session_id`。
- `manifest.sessionId` 必须等于路径参数。
- `manifest.subjectId` 不能为空。
- `audio.size` 必须大于 0。
- 后端计算的 sha256 必须等于 manifest sha256。
- chunk index 重复且 hash 一致时返回幂等成功。
- chunk index 重复但 hash 不一致时返回 409。

### 7.3 同步停止事件

```http
POST /api/v1/elder/sessions/{session_id}/stop
Content-Type: application/json
```

请求：

```json
{
  "sessionId": "subject-a-20260811093000",
  "subjectId": "subject-a",
  "stoppedAt": "2026-08-11T00:00:00Z",
  "reason": "elder_requested_stop"
}
```

后端行为：

- 校验 elder session cookie 与 `session_id` 绑定。
- 写入 `stop.json`。
- 追加 ledger/audit 事件。
- 重复 stop 返回幂等成功。

### 7.4 研究员查看真实会话摘要

```http
GET /api/v1/sessions/{session_id}/summary
```

响应：

```json
{
  "session_id": "subject-a-20260811093000",
  "subject_id": "subject-a",
  "chunk_count": 2,
  "total_bytes": 512000,
  "last_chunk_at": "2026-08-11T00:00:00Z",
  "stopped": true,
  "stop_synced_at": "2026-08-11T00:01:00Z",
  "mode": "local-real-pilot"
}
```

研究员必须登录后才能访问 summary。

## 8. 前端设计

### 8.1 准备页

准备页保留现有授权、研究条件、预检和创建会话流程。`local-real-pilot` 下创建会话后显示：

- session id
- pairing code
- 老人端入口
- 实时控制台入口
- “真实本地采集模式”提示

ASR、模型、Memory 标记失败时仍允许进入人工降级，只要硬门禁通过。

### 8.2 老人端

老人端继续使用现有 `MediaRecorder` 分块逻辑。第一阶段重点保证：

- start 后每 10 秒生成 chunk。
- chunk 入本地前端队列。
- queue flush 到 `/api/v1/elder/sessions/{session_id}/chunks`。
- 上传失败时保留本地队列并显示提示。
- stop 先停止麦克风和 TTS，再同步后端 stop。
- stop 同步失败时显示“本机已停止，待研究员端同步”，不重新打开麦克风。

### 8.3 实时控制台

第一阶段不实现完整真实 SSE Agent Trace。实时控制台增加一个 session summary 区域：

- 已提交 chunk 数
- 总字节数
- 最近上传时间
- stop 同步状态
- 当前模式：人工降级 / 可转录待处理

## 9. 安全与隐私

第一阶段必须遵守：

- 默认 loopback 绑定。
- 不允许云数据库环境变量。
- 不把真实数据写入 Git。
- `field-data/` 必须被 `.gitignore` 排除。
- 所有真实音频只进入 `HIPPO_FIELD_DATA_DIR`。
- 日志只记录 hash、大小、时间、subject/session 匿名 ID，不记录真实姓名或完整转录。
- `synthetic-demo` 和 `local-real-pilot` 不共享数据目录。
- 外部模型未接入；因此第一阶段不会把真实音频或文本发送给外部模型。

## 10. 错误处理

### 10.1 上传失败

前端保留 chunk 队列，老人端显示同步失败提示。后端不写入不完整 manifest。

### 10.2 重复上传

相同 `session_id + index + sha256` 返回幂等成功。相同 `session_id + index` 但 sha256 不一致返回冲突。

### 10.3 停止失败

老人端必须已经本地停止。后端失败只影响同步状态，不影响老人端安全。

### 10.4 重启恢复

后端启动时扫描 `pilot-ledger.jsonl` 和各 session manifest，恢复 session summary。manifest 与文件不一致时，该 session 标记为 `needs_manual_reconciliation`。

## 11. 测试策略

第一阶段至少覆盖：

1. `local-real-pilot` 允许启动且拒绝云数据库变量。
2. `synthetic-demo` 行为保持不变。
3. chunk 上传会创建 subject/session 隔离目录。
4. chunk sha256 不匹配会失败。
5. 重复 chunk 同 hash 幂等成功。
6. 重复 chunk 不同 hash 返回冲突。
7. stop 事件可幂等同步。
8. 研究员 summary 需要登录。
9. 未绑定 elder session 不能上传 chunk。
10. E2E 覆盖准备页创建 session、老人端录音、mock/real chunk 上传、summary 显示。
11. 敏感扫描确认 `field-data/`、真实音频、日志、密钥不进入 Git。

## 12. 分阶段实施顺序

推荐按以下顺序实现：

1. 后端模式与配置：新增 `local-real-pilot`，保留 `synthetic-demo`。
2. Pilot 数据目录：创建安全路径、manifest、ledger JSONL。
3. chunk 上传 API：先写失败测试，再实现最小可用。
4. stop API：先写失败测试，再实现幂等同步。
5. summary API：研究员端可查看真实采集状态。
6. 前端老人端：改为使用真实 chunk/stop API，不再只依赖 E2E mock。
7. 前端实时控制台：显示 session summary。
8. 文档与运行脚本：新增 `run-local-real-pilot.ps1`，明确真实数据边界。
9. 门禁：新增 targeted local-real-pilot 测试，不破坏 `verify-v1.ps1`。

## 13. 验收标准

第一阶段完成后，用户应能在本机完成：

1. 启动 `local-real-pilot`。
2. 登录研究员端。
3. 在准备页完成授权、研究条件、预检。
4. 创建真实本地 session。
5. 打开老人端并允许麦克风。
6. 录制至少两个 chunk。
7. 在 `field-data/evidence/subjects/.../raw-audio/` 看到 chunk 文件。
8. 在 `manifest.jsonl` 看到对应 hash、大小和时间。
9. 点击停止后麦克风立即关闭。
10. 研究员端 summary 显示 chunk 数、字节数和 stop 状态。
11. 重启后 summary 仍可恢复。
12. 不配置大模型、不配置 ASR、不配置云数据库也能完成上述流程。

## 14. 后续阶段

第一阶段稳定后，再进入第二阶段：

1. 本地 Whisper 或外部 ASR provider 接入。
2. 转录队列与人工复核。
3. PII 脱敏复核。
4. 复核通过的 L0 turn 进入 Memory。
5. 大模型 Provider 配置与外部模型授权。
6. 受监督 Interview Conductor Agent 生成候选追问。
7. Memory 下钻、一源双流和撤回重建进入真实数据链路。

## 15. 决策记录

- D-01：真实可用第一阶段选择 `local-real-pilot`，不直接改造 `synthetic-demo`。
- D-02：第一阶段优先真实录音证据链，不优先大模型。
- D-03：第一阶段使用文件型 pilot ledger 和 manifest，降低落地复杂度，并为后续 SQLCipher 装配保留 adapter 边界。
- D-04：ASR、模型、Memory 均为可降级项；硬门禁仍是麦克风、试录、磁盘、事实账本和密钥。
- D-05：真实数据目录必须在 Git 之外，测试只能使用合成小样本或临时目录。
