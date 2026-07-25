# HippoArk 真正智能体重构详细架构与改造计划书

> 文档状态：设计评审稿
>
> 编制日期：2026-07-25
>
> 适用范围：HippoArk 核心业务、田野采集端、研究员工作台、长期记忆系统、比赛演示系统
>
> 核心决策：以 Grok Build Agent Kernel 为运行时基础，以 TencentDB Agent Memory 的 L0-L3 分层思想重构领域记忆，以 HippoArk 本地事实账本保存权威业务数据

## 1. 文档目的

本文档定义 HippoArk 从“多页面大模型辅助系统”升级为“本地优先、可监督、可追溯的田野访谈智能体系统”的目标架构和改造路径。

本文档只吸收项目申报书中的功能目标与创新主张，不受申报书既有技术栈、实现方式和时间线限制。重点解决以下问题：

- 介绍网站和真实采集系统职责混杂。
- 当前系统以页面和接口为中心，缺少真正的 Agent 闭环。
- 现有 Memory 只保存快照和最近记录，缺少长期分层、冲突处理和证据回溯。
- 多位老人共用系统时存在跨受试者记忆污染风险。
- 积极同意、创伤知情、人工接管尚未成为运行时强制机制。
- 原始录音、转录、Agent 推断和最终知识资产没有形成严格的数据分层。
- 无可部署云数据库，需要在本地设备上长期、可靠、安全地运行。
- 比赛展示需要呈现可验证的技术闭环，而不只是聊天页面和静态仪表盘。

本文档同时作为后续实施计划、代码拆分、接口设计、测试验收和团队分工的上位依据。

## 2. 执行摘要

HippoArk 的核心产品不应继续被定义为“一个包含介绍页、老人端、家庭端和研究员端的网站”，而应拆分为两个独立交付物：

1. `HippoArk Showcase`
   - 面向评委、公众和合作机构。
   - 只展示项目介绍、研究方法、脱敏成果、演示视频和技术说明。
   - 静态部署，不连接真实受试者数据，不需要数据库。

2. `HippoArk Field Station`
   - 面向研究员和真实田野采集。
   - 安装在研究员受控设备上，本地运行。
   - 包含老人采集终端、研究员控制台、Agent Runtime、本地事实账本、记忆引擎、加密证据库和导出工具。
   - 默认不依赖云数据库，在无互联网条件下仍可完成采集、存储、检索和人工接管。

核心技术组合如下：

- Grok Build 提供 Agent 定义、Agent Loop、Tool Registry、会话状态、权限控制和运行时骨架。
- TencentDB Agent Memory 提供 L0 Conversation、L1 Atom、L2 Scene、L3 Persona 的长期记忆方法，以及分层压缩、混合检索和证据下钻思想。
- HippoArk 自建本地事实账本，保存受试者、积极同意、录音、转录版本、实验条件、人工修订、风险处置和审计日志。
- HippoArk 自建加密证据库，保存原始音频、脱敏音频、导出包和校验清单。
- 所有 Memory 都是从事实账本和证据库派生的认知视图，不是业务事实源。

系统只允许一个 `Interview Conductor Agent` 对老人发言。Safety Guardian、Memory Curator、Asset Curator、Language Analyst 和 Research Copilot 均作为后台能力运行，不得争夺对话控制权。

### 2.1 对“没有云数据库”的直接结论

本项目可以不部署云数据库，但不应完全取消数据库。二者不是同一件事：

- 云数据库是需要联网、账号、服务费用和远端运维的基础设施，本方案不依赖它。
- 本地嵌入式数据库随 Field Station 一起安装，无需单独部署服务，离线也能工作。
- Memory 负责召回、压缩和组织上下文，不具备完整的业务事务、授权版本、录音清单、审计和精确撤回语义。
- 如果把受试者、授权、录音、转录和审计全部塞进 Memory，系统会失去权威事实源，也难以证明数据是否完整、是否被撤回。

因此最小可行存储组合是：`hippo.db` 保存权威业务事实，`memory.db` 保存可重建的 Agent 记忆和索引，加密证据目录保存音频等大文件。三个部分都位于研究员受控设备，不需要可部署的云数据库。

## 3. 建设目标与非目标

### 3.1 建设目标

重构后的系统必须具备以下能力：

- 在本地设备上创建和管理多个受试者档案，并严格隔离数据。
- 用大字号、低认知负担的界面完成积极同意确认、录音、暂停、继续和退出。
- 支持长时间分块录音、断点恢复、崩溃恢复和离线存储。
- 将语音转录、PII 脱敏、对话编排、知识萃取和语言特征分析组织成可观察的工具链。
- 由 Agent 根据当前目标、历史记忆、信息缺口和安全状态自主规划下一步。
- 在每次工具调用前执行积极同意检查、数据权限检查和安全检查。
- 支持研究员实时查看、修改、批准、拒绝或接管 Agent 行为。
- 将口述内容沉淀为带来源证据、置信度、冲突状态和人工审核状态的知识资产。
- 对同一受试者建立纵向语言特征基线，仅输出研究观察和风险提示，不输出医学诊断。
- 支持从高层 Persona、Scene 和知识资产逐级下钻到原始转录片段和音频时间段。
- 支持按受试者、访谈、录音片段和授权范围撤回数据，并清除派生 Memory。
- 生成比赛可用的脱敏会话回放、Agent 决策链、工具调用链和双流结果。

### 3.2 非目标

本次重构不把以下内容作为目标：

- 不构建医疗诊断系统。
- 不基于少量样本输出阿尔茨海默病或轻度认知障碍结论。
- 不允许 Agent 在高风险场景完全脱离研究员监督。
- 不将大模型生成内容直接视为事实。
- 不将向量数据库或 Memory 当作业务数据库替代品。
- 不把所有 Grok Build 模块原样引入 HippoArk。
- 不保留 Grok Build 中与代码开发相关的 Git、Worktree、终端、代码图谱和 TUI 功能。
- 不让公开展示站访问真实受试者数据。
- 不以云端持续在线作为系统可用性的前提。

## 4. 架构原则

### 4.1 本地优先

所有核心业务在没有云数据库、网络不稳定或完全离线时仍能运行。网络模型服务只能作为可替换能力，不能成为数据持久化前提。

### 4.2 事实与记忆分离

事实账本保存“发生了什么”，Memory 保存“Agent 为了继续工作应该记住什么”。任何 Memory 必须能够追溯到事实账本中的事件或证据片段。

### 4.3 单一发言者

老人只面对一个稳定的智能体人格。后台可以有多个专业模块，但所有对外话术必须由 Interview Conductor 统一决策并经过 Safety Gate。

### 4.4 安全优先于自治

积极同意、创伤知情、话题边界、研究员接管和紧急停止拥有高于 Agent 规划的优先级。安全规则必须存在于代码和权限层，不能只写在 Prompt 中。

### 4.5 原始证据不可被生成结果覆盖

转录修订、知识萃取和 Persona 更新只能形成新版本，不能覆盖原始录音和原始转录。系统应明确区分原始内容、人工修订内容和模型推断内容。

### 4.6 所有自治行为可解释、可复现、可撤销

每次 Agent 运行必须保存输入快照、召回记忆、计划、工具调用、安全决策、输出、模型信息和人工干预记录。

### 4.7 受试者隔离必须由存储层保证

禁止依赖 Prompt 提醒或召回后过滤来隔离数据。所有查询必须在数据库和文件路径层强制携带 `subject_id`。

### 4.8 派生视图可重建

向量索引、L2 Scene、L3 Persona、摘要、知识资产草稿和仪表盘均应可以从事实账本重建。只有原始证据、人工修订和审计事件是不可替代数据。

## 5. 现有系统问题诊断

### 5.1 产品边界问题

- 介绍页、时间线、老人端、家庭端和研究工作台位于同一网站语境。
- 公开内容和敏感业务内容没有形成独立部署边界。
- 角色入口多，但实际工作流仍依赖研究员手工切换页面和理解系统状态。

### 5.2 前端问题

- 老人端同时承担录音、分片上传、计时、TTS、轮询和视觉反馈，页面职责过重。
- 研究员端同时承担受试者管理、转录覆写、录音替换、追问、资产生成、模型配置和 Copilot，难以维护和使用。
- 轮询式更新不适合实时 Agent 运行状态和工具调用流展示。
- 现有界面以功能面板为中心，缺少“准备访谈、进行访谈、复核资料、结束归档”的任务流程。

### 5.3 后端问题

- API、认证、配置、Agent、录音和业务逻辑集中在大型入口文件中。
- Agent Orchestrator 只根据事件类型固定调用某个函数，不具备模型规划和多步工具闭环。
- Research Copilot 主要使用规则推导信息缺口，不是真正的自主工具调用 Agent。
- 业务服务和 Agent Tool 边界不清晰，未来增加权限控制和审计会迅速复杂化。

### 5.4 Memory 问题

- 当前 Working Memory 和 Episodic Memory 仍是简单 SQL 快照。
- 检索主要依赖最近记录，没有完整的 L0-L3 分层和渐进式披露。
- 缺少来源片段、置信度、冲突、人工确认、授权范围和撤回传播机制。
- Memory 与业务数据库使用相同思维建模，缺少可重建边界。

### 5.5 数据与伦理问题

- 积极同意尚未建模为状态机。
- PII 脱敏和 Memory 捕获之间缺少不可绕过的顺序保证。
- 原始音频、转录、人工覆写和模型摘要的版本关系不完整。
- “善意欺骗”如果直接表现为虚假完成度，存在研究伦理和数据解释风险。
- 缺少按授权范围进行导出、撤回和销毁的完整链路。

## 6. 目标产品结构

### 6.1 HippoArk Showcase

公开展示站负责：

- 项目名称、研究问题和社会价值。
- 一源双流架构说明。
- 交互创新、创伤知情和积极同意说明。
- 脱敏后的真实案例或合成演示案例。
- 系统演示视频、技术架构图和阶段成果。
- 比赛材料、团队信息和联系方式。

公开展示站不得：

- 连接 Field Station 数据库。
- 展示真实姓名、原始音频或未经审核的转录。
- 提供研究员登录入口作为主要导航。
- 通过查询参数或隐藏路由进入真实采集系统。

### 6.2 HippoArk Field Station

Field Station 是真实核心业务，包含以下工作区：

1. 采集准备
   - 创建或选择受试者。
   - 生成匿名编码。
   - 选择研究方案和实验条件。
   - 完成积极同意确认。
   - 检查麦克风、存储空间、模型和离线状态。

2. 老人采集终端
   - 大字号、低干扰界面。
   - 开始、暂停、继续、停止和退出。
   - 展示当前话题和温和正反馈。
   - 提供随时可见的停止与换题入口。

3. 研究员控制台
   - 查看录音、实时转录、Agent 状态和风险状态。
   - 审核下一句追问。
   - 修改或直接接管话术。
   - 修订转录和标记方言词。
   - 查看 Memory、信息缺口和来源证据。

4. 访谈复核台
   - 回放音频与时间对齐转录。
   - 审核 PII 脱敏结果。
   - 审核知识资产和 Memory Atom。
   - 处理冲突事实和不确定内容。

5. 研究分析台
   - 查看个人纵向语言特征。
   - 查看实验条件和会话质量。
   - 导出脱敏研究数据。
   - 生成比赛演示回放。

6. 数据管理台
   - 查看本地存储状态和备份状态。
   - 执行按范围导出、撤回和销毁。
   - 查看审计日志和完整性校验结果。

### 6.3 Family Review

家庭端不直接连接实时采集流程。它应成为经过研究员和授权审核后的只读交付视图：

- 展示已确认的生命故事和家族知识资产。
- 展示通俗、非诊断性的语言变化说明。
- 隐藏研究内部标签、模型置信度细节和敏感原文。
- 所有内容必须满足对应受试者的家庭共享授权范围。

## 7. 总体逻辑架构

```mermaid
flowchart TD
    Showcase["HippoArk Showcase\n静态公开站\n与真实数据物理隔离"]

    Elder["老人采集终端"]
    Research["研究员控制台"]
    Review["访谈复核台"]
    Family["家庭只读交付"]

    Shell["HippoArk Field Station Shell"]
    Agent["Grok-based Agent Runtime"]
    Gate["Consent + Safety + Permission Gate"]
    Tools["Hippo Domain Tool Registry"]

    Ledger[("Hippo Local Ledger")]
    Memory[("Hippo Layered Memory")]
    Evidence[("Encrypted Evidence Store")]

    Elder --> Shell
    Research --> Shell
    Review --> Shell
    Family --> Shell
    Shell --> Agent
    Agent --> Gate
    Gate --> Tools
    Tools -->|"权威业务读写"| Ledger
    Tools -->|"派生记忆读写"| Memory
    Tools -->|"加密证据读写"| Evidence
    Ledger -->|"脱敏事件与重建输入"| Memory
    Memory -->|"只读来源 ID 回指"| Ledger
```

图中 Showcase 故意不与 Field Station 建立连线，表示二者没有 API、数据库或真实数据通道。Agent 也不得直接访问任一存储，所有读写必须经过 Policy Gate 和 Domain Tool。

### 7.1 分层定义

系统分为七层：

1. 展示层
   - Showcase、老人端、研究员端、复核台、家庭端。

2. Field Station 宿主层
   - 本地进程管理、窗口管理、设备发现、升级、日志和健康检查。

3. Agent Runtime 层
   - Agent 定义、上下文组装、规划循环、工具调用、压缩和会话恢复。

4. Policy Gate 层
   - 积极同意、安全、数据权限、角色权限和模型外发权限。

5. Domain Tool 层
   - 录音、转录、脱敏、话术、Memory、资产、分析、导出和撤回工具。

6. Domain Service 层
   - 受试者、会话、录音、转录、资产、分析、审批和审计服务。

7. Storage 层
   - 本地事实账本、分层 Memory、加密证据库、索引和备份包。

## 8. Grok Build 复用策略

### 8.1 复用目标

建议从 Grok Build 中选择性提取或依赖以下能力：

- `xai-grok-agent`
  - Agent 定义。
  - System Prompt 组装。
  - Tool allowlist 和 denylist。
  - Completion Requirement。
  - Compaction Policy。

- `xai-grok-tools`
  - Tool Registry。
  - Tool Bridge。
  - Tool Result 和错误协议。
  - 权限和系统提醒机制。

- `xai-chat-state`
  - 会话 Actor。
  - 消息追加。
  - 历史替换与压缩。
  - 持久化抽象。

- `xai-grok-memory` 的底层能力
  - SQLite 索引。
  - FTS5。
  - sqlite-vec。
  - Markdown 分块和文件监听中的可复用部分。

### 8.2 明确舍弃

以下模块不进入 HippoArk 核心：

- Pager TUI。
- Git 和 Worktree 管理。
- 代码库图谱。
- Shell 命令执行。
- 文件任意编辑工具。
- Web 搜索和网页抓取。
- 编码 Agent 的 Prompt、Skills 和子 Agent 定义。
- 与软件工程任务相关的检查点和补丁工具。

### 8.3 新增 HippoArk Runtime Crates

推荐的核心模块结构：

```text
crates/
  hippo-app-host/          # Field Station 进程、窗口、设备与生命周期
  hippo-agent-runtime/     # Grok Agent Runtime 适配
  hippo-agent-definitions/ # Interview、Copilot、Curator 等定义
  hippo-domain/            # 领域实体、事件、值对象和服务接口
  hippo-tools/             # 领域 Tool Registry
  hippo-policy/            # Consent、Safety、Permission Gate
  hippo-ledger/            # 本地事实账本与迁移
  hippo-memory/            # L0-L3 Memory、召回、合并、撤回
  hippo-evidence/          # 音频、转录证据、加密与校验
  hippo-audio/             # 录音、分块、ASR 和时间对齐
  hippo-redaction/         # PII 检测、遮蔽和人工复核
  hippo-assets/            # 事实-归因-智慧资产化
  hippo-analytics/         # 语言特征、基线和研究观察
  hippo-export/            # 数据集、报告和比赛回放导出
```

### 8.4 上游维护策略

- 固定 Grok Build 的明确 commit，不直接跟随主分支滚动升级。
- 将复用模块通过适配层包裹，HippoArk 领域代码不得直接依赖 Grok 内部不稳定类型。
- 记录所有修改点和上游差异。
- 保留 Apache 2.0 与第三方通知。
- 每次升级只针对实际需要的安全修复和运行时能力。

## 9. TencentDB Agent Memory 改造策略

### 9.1 采用的核心思想

采用以下设计：

- L0 Conversation：完整、可追溯的脱敏会话层。
- L1 Atom：从对话中提取的原子记忆和明确关系。
- L2 Scene：跨多条 Atom 组织出的生命事件、技艺过程和访谈主题。
- L3 Persona：面向对话策略的稳定人物画像和交互偏好。
- 低层保存证据，高层保存结构。
- 高层信息可以逐级下钻到底层原文。
- BM25、向量和 RRF 混合检索。
- JSONL 和 Markdown 白盒产物。

### 9.2 不直接复用的部分

不直接使用以下通用实现：

- OpenClaw 插件包装。
- Hermes Gateway 包装。
- 通用用户 Persona Prompt。
- 将健康、住所等信息自动提升为高优先级 Persona 的规则。
- 默认全局 Memory 搜索。
- 只通过 `session_key` 隔离数据的方式。
- 仅按 TTL 清理、不能按授权来源撤回的删除模式。
- 将 JSONL 作为无法精确删除的永久事实源。
- 面向编码工具日志的 Mermaid Context Offload 规则。

### 9.3 实现方式

长期推荐实现为单一 Rust Memory 模块，而不是额外运行 Node 插件进程：

- 复用 Grok Memory 的 Rust SQLite、FTS5 和 sqlite-vec 基础。
- 将 TencentDB Agent Memory 的 L0-L3 数据模型、提取逻辑、场景合并和 Persona 生成思想移植到 `hippo-memory`。
- 通过 Grok 的 MemoryBackend 或 HippoArk 自定义扩展接口暴露搜索、读取、写入、压缩和撤回能力。
- 保留 TencentDB Agent Memory 的 MIT 许可通知和来源说明。

这种方式避免两个运行时、两套 SQLite 驱动、两个进程生命周期和跨进程隐私边界，同时保留两套开源系统最有价值的设计。

### 9.4 HippoArk L0-L3 定义

#### L0：Conversation Evidence View

L0 不是原始音频事实源，而是事实账本中“已允许进入 Memory 的脱敏会话视图”。包含：

- `subject_id`
- `field_session_id`
- `turn_id`
- `speaker_role`
- `redacted_text`
- `source_transcript_segment_ids`
- `start_ms`
- `end_ms`
- `language_or_dialect`
- `consent_scope_version`
- `created_at`

#### L1：Memory Atom

L1 类型调整为：

- `biographical_fact`：明确的人生事实。
- `episodic_event`：有时间或事件结构的经历。
- `tacit_knowledge`：技艺、判断方法、操作步骤和经验规则。
- `relationship`：人物及家族关系。
- `preference`：稳定兴趣和沟通偏好。
- `sensitive_boundary`：不希望讨论的话题和安全边界。
- `interaction_instruction`：对 Agent 长期有效的交互要求。
- `wisdom_candidate`：可能进入智慧层的原句或主张。

每条 Atom 必须包含：

- `memory_id`
- `subject_id`
- `memory_type`
- `normalized_content`
- `source_span_ids`
- `source_turn_ids`
- `confidence`
- `importance`
- `sensitivity_level`
- `consent_scope`
- `review_status`
- `conflict_group_id`
- `valid_from`
- `valid_to`
- `created_by_run_id`
- `created_at`
- `updated_at`

#### L2：Scene

L2 组织以下内容：

- 一次完整生命事件。
- 一段家族关系演变。
- 一套技艺或经验过程。
- 一个持续多轮的访谈主题。
- 一次需要后续复访的信息缺口集合。

Scene 必须引用 Atom ID，不复制后失去来源关系。Scene 允许研究员拆分、合并、改名和冻结。

#### L3：Persona

L3 只保存对后续访谈有稳定价值的信息：

- 适合的称呼。
- 熟悉的语言和方言。
- 偏好的交流节奏。
- 容易打开话题的兴趣。
- 已确认的敏感边界。
- 当前生命叙事主线。
- 已完成和未完成的访谈主题。

L3 不得包含：

- 未经确认的医疗结论。
- 对人格、心理或家庭关系的无证据推断。
- 真实身份证号、详细地址和联系方式。
- 未经授权的第三方敏感信息。
- 无法回溯到 L1/L0 的深层洞察。

### 9.5 记忆冲突规则

- 新旧陈述冲突时不得直接覆盖旧 Atom。
- 系统创建 `conflict_group_id`，保存两条或多条候选事实。
- Agent 在后续访谈中可以提出非诱导性的澄清建议。
- 只有人工确认或足够明确的新证据才能改变 `review_status`。
- L3 Persona 不得引用未解决的高敏感冲突作为确定事实。

### 9.6 记忆检索规则

所有检索必须先执行硬过滤：

1. `subject_id` 完全匹配。
2. 当前授权范围允许访问。
3. 当前 Agent 角色有权访问对应敏感级别。
4. 已撤回、已删除或已过期内容不得参与召回。
5. 家庭端只允许召回 `approved_for_family` 内容。

硬过滤后再计算排序：

```text
final_score =
  semantic_relevance
  + keyword_relevance
  + task_relevance
  + importance_weight
  + evidence_quality
  + recency_weight
  - conflict_penalty
  - sensitivity_penalty
```

检索结果必须返回内容、分数、来源、审核状态和召回原因，不能只返回自然语言片段。

### 9.7 Memory 撤回与重建

撤回流程必须是确定性的：

1. 接收受试者、访谈或来源片段撤回请求。
2. 在事实账本写入撤回事件。
3. 找到所有引用对应来源的 L1 Atom。
4. 物理清除关联的 Memory 正文、向量、FTS 项和缓存，只保留不含正文的撤回墓碑标识与哈希。
5. 重新计算受影响的 L2 Scene。
6. 重新生成受影响的 L3 Persona。
7. 清理 JSONL 和 Markdown 派生文件，或生成不包含撤回内容的新压缩版本。
8. 生成不含敏感正文的销毁审计记录。
9. 执行完整性扫描，确认不存在孤立向量、缓存或导出副本。

只有完整性扫描通过后，撤回任务才能标记为完成。扫描失败时任务保持 `pending_remediation`，相关内容继续对所有 Agent、检索和导出入口不可见，等待人工处置。

## 10. Agent 体系设计

### 10.1 Interview Conductor Agent

这是唯一能向老人发言的 Agent。

职责：

- 理解当前访谈目标。
- 读取 Working Context 和经过授权的长期 Memory。
- 判断当前应澄清事实、追问技艺、补充情绪背景、收束智慧或切换话题。
- 生成一到三条候选话术。
- 调用 Policy Gate 检查话术。
- 在自动模式下发送通过检查的话术。
- 在监督模式下等待研究员批准。

禁止：

- 输出医学判断。
- 在未授权范围内追问。
- 绕过 Safety Guardian。
- 将推断内容当作老人亲口陈述。
- 为了获取数据反复追问已拒绝的话题。

### 10.2 Safety Guardian

Safety Guardian 是运行时策略组件，不是普通对话 Agent。

输入：

- 当前转录。
- 最近情绪与风险信号。
- 已确认敏感边界。
- 当前话术候选。
- 研究方案允许的干预等级。

输出：

- `allow`
- `allow_with_rewrite`
- `require_human_approval`
- `switch_topic`
- `pause_session`
- `stop_session`

Safety Guardian 拥有否决权。其决定和理由必须写入审计日志。

### 10.3 Research Copilot

Research Copilot 只服务研究员：

- 解释 Interview Conductor 当前目标。
- 显示召回了哪些 Memory。
- 标记转录疑点和信息缺口。
- 推荐研究员覆写、澄清、复访或停止。
- 对 Agent 输出提供可追溯说明。

### 10.4 Memory Curator

Memory Curator 在后台运行：

- 从 L0 提取 L1 Atom。
- 执行去重和冲突检测。
- 形成和更新 L2 Scene。
- 生成受约束的 L3 Persona。
- 在撤回或人工修订后重建派生记忆。

### 10.5 Asset Curator

Asset Curator 负责事实、归因、智慧三层知识资产：

- 事实层只引用已审核或高证据质量内容。
- 归因层必须标记为解释或推断，不得伪装成事实。
- 智慧层优先引用老人原句，并保存音频时间段。
- 每个资产节点必须可以打开来源证据。
- 未审核内容只能作为草稿。

### 10.6 Language Analyst

Language Analyst 优先使用确定性算法，而不是让 LLM 直接打分：

- TTR 和更适合长文本的词汇丰富度指标。
- MLU。
- 语速、停顿、重复和修正。
- 词汇检索延迟和话题维持情况。
- 方言比例和代码转换现象。
- 与个人历史基线的变化。

输出必须使用“研究观察”“数据变化”“建议复核”等表述，不使用诊断结论。

## 11. Agent Loop

### 11.1 单轮循环

```mermaid
sequenceDiagram
    participant Elder as 老人
    participant Runtime as Agent Runtime
    participant Memory as Memory Backend
    participant Policy as Consent/Safety Gate
    participant Tool as Domain Tool
    participant Researcher as 研究员

    Elder->>Runtime: 新语音或控制动作
    Runtime->>Policy: 校验采集、转录和脱敏权限
    Policy-->>Runtime: 允许的处理范围
    Runtime->>Tool: 转录并脱敏
    Tool-->>Runtime: 受控观察结果
    Runtime->>Policy: 校验 Memory 访问范围
    Policy-->>Runtime: 允许的 subject_id 和敏感级别
    Runtime->>Tool: memory.search
    Tool->>Memory: 按 subject_id 硬过滤召回
    Memory-->>Tool: 记忆、来源、置信度
    Tool-->>Runtime: 结构化召回结果
    Runtime->>Runtime: 规划下一步目标和候选动作
    Runtime->>Policy: 校验授权、风险和工具权限
    alt 允许自动执行
        Policy-->>Runtime: allow
        Runtime->>Tool: 执行动作
    else 需要人工批准
        Policy-->>Runtime: require_human_approval
        Runtime->>Researcher: 请求批准或修改
        Researcher-->>Runtime: 批准、修改或接管
        Runtime->>Tool: 执行批准后的动作
    else 拒绝或暂停
        Policy-->>Runtime: switch/pause/stop
        Runtime->>Tool: 执行安全动作
    end
    Tool-->>Runtime: 工具结果
    Runtime->>Runtime: 验证结果并记录审计事件
    Runtime->>Tool: memory.capture_turn
    Tool->>Memory: 异步更新受控 Memory
```

### 11.2 Agent 状态

每个访谈 Agent 会话包含：

- `current_goal`
- `active_topic`
- `depth_stage`
- `information_gaps`
- `consent_state`
- `safety_state`
- `human_control_mode`
- `recent_turn_ids`
- `retrieved_memory_ids`
- `pending_tool_call`
- `last_verified_observation`

### 11.3 执行模式

系统提供三种模式：

1. `manual`
   - Agent 只生成建议，研究员决定是否发送。

2. `supervised`
   - 低风险话术自动发送，中高风险动作需要研究员批准。

3. `autonomous_limited`
   - 在明确授权、低风险话题和研究方案限定下自动运行。
   - 研究员仍可随时接管。

真实田野采集默认使用 `supervised`。

## 12. Domain Tool Registry

### 12.1 录音工具

- `recording.start`
- `recording.pause`
- `recording.resume`
- `recording.stop`
- `recording.get_status`
- `recording.mark_quality_issue`

### 12.2 转录与脱敏工具

- `transcript.create`
- `transcript.align_audio`
- `transcript.apply_human_revision`
- `redaction.scan`
- `redaction.apply`
- `redaction.request_review`

### 12.3 对话工具

- `dialogue.propose_prompt`
- `dialogue.deliver_prompt`
- `dialogue.soften_prompt`
- `dialogue.switch_topic`
- `dialogue.pause_for_elder`
- `dialogue.handoff_to_researcher`

### 12.4 Memory 工具

- `memory.search`
- `memory.get_with_evidence`
- `memory.capture_turn`
- `memory.mark_conflict`
- `memory.consolidate_session`
- `memory.retract_source`
- `memory.rebuild_subject`

### 12.5 资产工具

- `asset.extract_claims`
- `asset.build_scene`
- `asset.generate_draft`
- `asset.link_evidence`
- `asset.submit_for_review`

### 12.6 分析工具

- `analytics.compute_session_features`
- `analytics.compare_personal_baseline`
- `analytics.generate_research_observation`
- `analytics.flag_data_quality_issue`

### 12.7 合规与数据工具

- `consent.check_scope`
- `consent.pause`
- `consent.withdraw`
- `data.export_authorized_scope`
- `data.verify_integrity`
- `data.destroy_authorized_scope`

### 12.8 Tool 设计约束

- Agent 不得直接执行 SQL。
- Agent 不得直接读取任意文件路径。
- Tool 必须接收结构化参数并返回结构化结果。
- Tool 必须验证 `subject_id`、角色、授权范围和会话状态。
- 写操作必须携带幂等键。
- 每次调用必须产生 `tool_call_started` 和 `tool_call_finished` 事件。
- 失败结果必须区分可重试、需人工处理和不可继续。

## 13. 积极同意与伦理状态机

### 13.1 同意状态

```mermaid
stateDiagram-v2
    [*] --> Draft
    Draft --> Confirmed: 研究员解释且受试者确认
    Confirmed --> Withdrawn: 开始采集前撤回
    Confirmed --> Active: 开始本次采集
    Active --> Paused: 受试者或研究员暂停
    Paused --> Active: 再次明确确认
    Active --> ScopeReduced: 撤回部分用途
    ScopeReduced --> Active: 继续允许的范围
    Active --> Withdrawn: 撤回本次或全部资料
    Paused --> Withdrawn: 撤回
    Active --> Completed: 正常结束
    Completed --> Withdrawn: 事后撤回
```

### 13.2 授权范围

授权必须按用途拆分：

- 录制音频。
- 生成转录。
- 本地 Agent 使用。
- 语言特征研究。
- 隐性知识资产生成。
- 家庭成员查看。
- 研究数据集导出。
- 比赛脱敏演示。
- 调用外部模型服务。

每次授权变更都生成新版本。Tool 只能使用当前有效版本允许的数据。

### 13.3 善意欺骗的处理

“善意欺骗”不应实现为伪造采集完成度或虚构研究结果。建议改造为可审查的“积极反馈实验条件”：

- 实际数据进度和老人端反馈进度分别存储。
- 反馈策略必须作为实验条件记录。
- 受试者知情同意材料应说明系统会使用鼓励性反馈。
- 研究员可以关闭该策略。
- 所有统计分析使用真实数据，不使用展示进度。

## 14. 数据架构

### 14.1 数据分级

1. `Restricted Raw`
   - 原始录音。
   - 原始转录。
   - PII 映射。
   - 积极同意记录。

2. `Pseudonymized Research`
   - 脱敏转录。
   - 匿名实验条件。
   - 语言特征。
   - 经审核的标签。

3. `Derived Agent Data`
   - Memory。
   - Agent 计划和建议。
   - 风险提示。
   - 资产草稿。

4. `Approved Delivery`
   - 家庭可见资产。
   - 比赛演示数据。
   - 可公开报告。

### 14.2 本地事实账本

推荐主要实体：

- `subjects`
- `subject_aliases`
- `research_protocols`
- `consent_versions`
- `consent_scope_events`
- `field_sessions`
- `session_conditions`
- `recording_sessions`
- `recording_chunks`
- `media_objects`
- `transcript_segments`
- `transcript_revisions`
- `redaction_findings`
- `redaction_revisions`
- `dialogue_turns`
- `agent_runs`
- `agent_plans`
- `tool_calls`
- `safety_decisions`
- `human_takeovers`
- `asset_claims`
- `asset_source_links`
- `asset_reviews`
- `language_feature_observations`
- `personal_baselines`
- `export_jobs`
- `withdrawal_jobs`
- `audit_events`

### 14.3 Memory 数据库

Memory 使用独立 `memory.db`，主要实体：

- `memory_l0_turns`
- `memory_l1_atoms`
- `memory_source_links`
- `memory_conflicts`
- `memory_l2_scenes`
- `memory_scene_members`
- `memory_l3_profiles`
- `memory_embeddings`
- `memory_tombstones`
- `memory_rebuild_jobs`

每张表必须包含或能够通过不可变外键获得 `subject_id`。

### 14.4 证据库

建议目录：

```text
field-data/
  ledger/
    hippo.db
  memory/
    memory.db
    subjects/
      {subject_id}/
        persona.md
        scenes/
        manifests/
  evidence/
    subjects/
      {subject_id}/
        sessions/
          {session_id}/
            raw-audio/
            redacted-audio/
            transcript-snapshots/
  exports/
  backups/
  logs/
```

目录中的 `{subject_id}` 只能使用随机标识或匿名编码，不使用真实姓名。

### 14.5 事件模型

关键事件包括：

- `consent_confirmed`
- `consent_scope_changed`
- `consent_withdrawn`
- `field_session_started`
- `recording_chunk_committed`
- `recording_finalized`
- `transcript_created`
- `transcript_revised`
- `redaction_completed`
- `turn_accepted_for_memory`
- `safety_signal_raised`
- `prompt_proposed`
- `prompt_approved`
- `prompt_delivered`
- `human_takeover_started`
- `human_takeover_ended`
- `memory_atom_created`
- `memory_conflict_detected`
- `asset_claim_created`
- `session_completed`
- `withdrawal_completed`

事件日志用于审计和重建，但不要求整个系统采用完全事件溯源。业务表仍保存当前权威状态。

## 15. 本地部署与进程模型

### 15.1 默认拓扑

Field Station 运行在研究员受控电脑上：

- 本地 Agent Runtime。
- 本地 SQLite。
- 本地加密文件存储。
- 本地 UI 服务。
- 可选本地 ASR、Embedding 和 LLM。
- 老人端通过本机窗口或受控局域网设备访问。

### 15.2 模型策略

默认优先级：

1. 本地确定性算法。
2. 本地 ASR、Embedding 和 LLM。
3. 在明确外部模型授权下调用远程模型。

任何发送到外部模型的数据必须：

- 已完成允许范围内的脱敏。
- 记录 Provider、模型、数据范围和调用时间。
- 通过当前 `consent_scope_version` 校验。
- 不发送原始音频，除非授权范围明确允许。

### 15.3 加密与密钥

- 事实账本和 Memory 数据库使用数据库级加密或受控加密卷。
- 原始音频使用文件级加密。
- 主密钥由操作系统安全存储管理，例如 Windows DPAPI 或系统钥匙串。
- 导出包使用独立密码或公钥加密。
- 日志不得记录密钥、原始 PII 和完整敏感转录。

### 15.4 备份与恢复

- 每次访谈结束生成一致性检查点。
- 备份包含数据库快照、证据清单、文件哈希和版本信息。
- 备份包默认加密。
- 恢复流程必须验证数据库版本和文件哈希。
- Memory 索引损坏时允许从事实账本重建，不影响原始数据。

## 16. 前端信息架构改造

### 16.1 老人端

老人端只保留当前任务所需内容：

- 当前称呼和话题。
- 明确的录音状态。
- 开始、暂停、继续、停止、换题。
- 研究员或 Agent 的一句话提示。
- 温和的积极反馈。

老人端不展示：

- TTR、MLU 等研究指标。
- 风险等级。
- Agent 推理过程。
- 数据库状态。
- 复杂导航和介绍内容。

### 16.2 研究员端

研究员端按工作流拆为：

1. 今日任务。
2. 采集准备。
3. 实时访谈。
4. 转录与脱敏复核。
5. Memory 与资产复核。
6. 纵向分析。
7. 导出与撤回。
8. 系统设置。

实时访谈界面固定展示：

- 音频和存储状态。
- 当前转录。
- Agent 当前目标。
- 下一句候选及原因。
- 安全状态和授权状态。
- 接管按钮。

### 16.3 实时通信

- 录音分块上传使用带确认的流式协议。
- Agent 运行状态、工具调用和转录更新使用本地 WebSocket 或 Server-Sent Events。
- 查询型页面使用普通请求。
- 所有实时消息携带单调递增序号，支持断线重放。

## 17. 错误处理与降级

### 17.1 录音失败

- 本地分块先落盘，再确认前端可释放缓存。
- 上传或处理失败不删除本地块。
- 重启后根据 manifest 恢复未完成会话。
- 磁盘空间不足时停止新录音并明确提示研究员。

### 17.2 ASR 不可用

- 继续保存音频。
- 会话进入“待转录”状态。
- Agent 切换为研究员主导模式，不基于不完整转录自动追问。

### 17.3 LLM 不可用

- 保留录音、转录、脱敏和确定性指标。
- Research Copilot 使用受控模板提供有限建议。
- 不生成新的 L2、L3 和资产解释层。

### 17.4 Memory 不可用

- Agent 仅使用当前会话最近轮次。
- 界面明确显示长期记忆不可用。
- 不得静默使用其他受试者或全局 Memory 作为替代。

### 17.5 Safety 模块异常

- 默认拒绝自动发送话术。
- 切换到人工监督模式。
- 记录安全模块异常。

### 17.6 数据库损坏

- 立即停止写入并保护现有文件。
- 使用最近检查点恢复副本。
- 通过事件和证据 manifest 执行一致性检查。
- Memory 数据库可重建，事实账本不可用时禁止继续采集。

## 18. 改造实施计划

### 阶段 0：现状冻结与数据保护

目标：在重构前保护当前成果和真实数据。

任务：

- 建立当前数据库、音频和配置的只读备份。
- 记录现有表结构、接口和页面功能。
- 对现有真实数据执行分类和敏感度盘点。
- 编写旧数据导出清单和校验脚本。
- 固定当前可运行版本用于回归对比。
- 明确不能进入公开展示站的数据。

验收：

- 可以从备份恢复当前系统。
- 每个旧数据对象都有迁移去向或明确废弃理由。
- 未修改原始真实数据。

### 阶段 1：产品与仓库边界拆分

目标：将 Showcase 与 Field Station 形成独立构建和部署边界。

任务：

- 建立 `apps/showcase`。
- 建立 `apps/field-elder`。
- 建立 `apps/field-research`。
- 建立 `apps/family-review`。
- 建立 Field Station 本地宿主入口。
- 移除公开站进入真实业务页面的导航。
- 定义共享设计系统，但不共享业务运行时状态。

验收：

- Showcase 可以独立静态构建。
- Field Station 可以在无 Showcase 的情况下运行。
- Showcase 无法请求真实 Field API。

### 阶段 2：本地事实账本与证据库

目标：先建立可靠事实源，再接入 Agent。

任务：

- 实现领域实体和数据库迁移。
- 实现受试者匿名标识。
- 实现积极同意版本与范围。
- 实现分块录音和内容寻址文件 manifest。
- 实现转录版本和人工修订。
- 实现 PII 扫描、遮蔽和复核。
- 实现加密、备份、恢复和完整性检查。
- 实现审计事件。

验收：

- 断电或强制退出后已确认录音块不丢失。
- 原始转录和人工修订可同时查看。
- 未脱敏文本不能进入 Memory。
- 可以按受试者导出和撤回事实数据。

### 阶段 3：Grok Agent Kernel 适配

目标：建立真正的 Agent Loop 和 Domain Tool Registry。

任务：

- 引入固定版本的 Grok Agent、Tools 和 Chat State 能力。
- 删除或禁用编码相关工具。
- 建立 HippoArk Agent Definition 格式。
- 实现 Domain Tool Bridge。
- 实现工具权限、幂等、超时和审计。
- 实现 Manual、Supervised 和 Autonomous Limited 三种模式。
- 实现 Agent 会话恢复和上下文压缩。

验收：

- Agent 可以执行“观察、规划、调用工具、验证、继续决策”的多步闭环。
- Agent 无法调用未注册工具或直接访问文件系统。
- 所有 Tool Call 都可以回放。
- 默认模式下研究员可以阻止任何发言。

### 阶段 4：Safety 与积极同意 Gate

目标：在任何自主访谈前完成不可绕过的安全边界。

任务：

- 实现同意状态机和作用域校验。
- 实现敏感话题和拒绝信号检测。
- 实现候选话术安全检查。
- 实现换题、暂停、终止和安抚策略。
- 实现人工批准和接管。
- 实现外部模型调用授权检查。

验收：

- 撤回某项授权后相关 Tool 立即不可用。
- 高风险话术不能绕过 Gate 发送。
- Safety 模块异常时自动降级到人工模式。
- 老人端停止按钮不依赖 Agent 响应即可生效。

### 阶段 5：L0-L3 Memory

目标：建立受试者隔离、可追溯、可撤回的长期记忆。

任务：

- 实现 L0 脱敏会话视图。
- 实现 L1 Atom 提取和来源绑定。
- 实现 BM25、FTS5 和本地向量检索。
- 实现 `subject_id` 硬过滤。
- 实现冲突检测和人工复核状态。
- 实现 L2 Scene 合并。
- 实现受约束的 L3 Persona。
- 实现 Memory 搜索解释。
- 实现来源撤回和分层重建。

验收：

- 自动化测试中跨受试者召回为零。
- 每条 L1-L3 内容都能下钻到来源转录片段。
- 撤回来源后向量、FTS、Scene 和 Persona 均不再含该内容。
- Memory 索引可从事实账本完整重建。

### 阶段 6：一源双流业务闭环

目标：将单一脱敏会话事件同时转化为知识资产和研究分析。

任务：

- 实现 Asset Curator。
- 实现事实、归因和智慧的不同证据规则。
- 实现 Language Analyst 确定性指标。
- 实现个人基线和变化观察。
- 实现 Research Copilot 的信息缺口与复访建议。
- 实现资产与语言指标的独立失败和重试。

验收：

- 双流使用同一脱敏来源事件，但互不覆盖状态。
- 资产事实层没有无来源陈述。
- 归因和智慧明确标记模型解释、原句引用和审核状态。
- 分析流不输出医学诊断。

### 阶段 7：Field UX 与真实工作流

目标：让系统真正适合田野采集，而不是只适合演示。

任务：

- 按准备、采集、复核、归档重做研究员流程。
- 简化老人端。
- 增加设备、网络、磁盘和模型健康检查。
- 增加实时 Agent Trace 和人工接管。
- 增加音频转录对齐复核。
- 增加 Memory 和资产证据下钻。
- 增加离线状态和未完成任务提醒。

验收：

- 研究员无需切换多个无关页面即可完成一次访谈。
- 老人端核心操作始终在首屏可见。
- 研究员可在两步以内接管对话。
- 所有后台任务状态清晰可见。

### 阶段 8：迁移、验证与比赛演示

目标：完成旧系统迁移和可验证演示。

任务：

- 导入旧受试者、会话、转录、音频和资产。
- 将旧 Memory 作为低置信度派生数据迁移或重建。
- 执行真实工作流演练和故障演练。
- 生成完全脱敏或合成的比赛演示会话。
- 实现 Agent 决策链回放。
- 实现一键展示积极同意、实时访谈、一源双流、证据下钻和撤回重建。
- 更新技术文档、开源许可和第三方通知。

验收：

- 旧数据迁移数量、哈希和引用关系可核对。
- 演示环境与真实数据环境完全隔离。
- 比赛演示不依赖外网和云数据库。
- 可以现场展示一次安全拦截和一次人工接管。

## 19. 测试策略

### 19.1 单元测试

- Consent 状态转换。
- Tool 权限判断。
- Safety 规则。
- PII 脱敏。
- Memory 分数和硬过滤。
- 冲突处理。
- 语言特征计算。
- 资产来源规则。

### 19.2 属性与不变量测试

- 任意 Memory 结果的 `subject_id` 必须等于查询 subject。
- 未脱敏文本不能写入 Memory 表。
- 已撤回来源不能出现在检索结果中。
- Agent 发言前必须存在通过的 Policy Decision。
- 每个资产事实必须至少有一个来源证据。
- 原始转录不可被修改，只能新增修订版本。

### 19.3 集成测试

- 录音到转录、脱敏、Memory、双流的完整链路。
- Grok Agent Loop 与 Hippo Tool Bridge。
- 人工批准和接管。
- Memory 撤回和重建。
- 备份和恢复。
- 模型不可用降级。

### 19.4 安全与隐私测试

- 跨受试者召回攻击。
- Prompt Injection 进入长期 Memory。
- 未授权 Agent 访问敏感数据。
- 撤回后的残留向量、缓存和导出文件扫描。
- 日志 PII 泄漏扫描。
- 本地接口跨站访问和未授权局域网访问。

### 19.5 故障与耐久测试

- 录音过程中强制结束进程。
- SQLite 写入期间断电模拟。
- 磁盘空间不足。
- ASR、LLM 和 Embedding 超时。
- Memory 索引损坏。
- 连续八小时采集与后台任务堆积。

### 19.6 模型与 Prompt 评测

- 方言转录字符错误率和关键词召回率。
- L1 Atom 事实准确率和来源绑定准确率。
- 冲突识别准确率。
- 追问非诱导性、相关性和安全性专家评分。
- 资产事实层幻觉率。
- Persona 对话帮助度和不当推断率。

### 19.7 田野可用性测试

- 老人能否独立暂停和停止。
- 研究员完成准备流程的时间。
- 人工接管响应时间。
- 转录和脱敏复核效率。
- 网络断开时的任务连续性。
- 研究员对 Agent 解释的理解程度。

## 20. 核心验收指标

### 20.1 数据可靠性

- 已确认写入的录音块丢失率为 0。
- 原始文件与 manifest 哈希一致率为 100%。
- 旧数据迁移对象可核对率为 100%。

### 20.2 隐私与隔离

- 自动化跨受试者召回测试泄漏数为 0。
- 未授权外部模型调用数为 0。
- Memory 来源追溯覆盖率为 100%。
- 撤回完整性扫描残留数为 0。

### 20.3 Agent 可控性

- Agent 对老人发言前 Policy Gate 覆盖率为 100%。
- Tool Call 审计覆盖率为 100%。
- 人工接管成功率为 100%。
- Safety 模块不可用时自动发言数为 0。

### 20.4 资产质量

- 事实层无来源陈述数为 0。
- 未审核推断误标为事实数为 0。
- 智慧层原句或证据关联覆盖率为 100%。

### 20.5 可运行性

- 无云数据库条件下完整工作流可运行。
- 断网后录音、转录排队、本地分析、人工接管和数据保存可继续。
- 比赛演示在固定本地环境中可以重复执行。

## 21. 比赛演示设计

比赛演示不以“聊天是否自然”作为唯一亮点，而应展示以下完整证据链：

1. 受试者以匿名身份完成积极同意。
2. 老人讲述一段经验。
3. 系统实时录音、转录和脱敏。
4. Interview Conductor 显示当前目标和召回 Memory。
5. Safety Guardian 对敏感追问进行改写或拦截。
6. 研究员查看建议并可一键接管。
7. 同一脱敏事件进入资产流和分析流。
8. 资产从事实层下钻到音频时间段。
9. Memory 从 Persona 下钻到 Scene、Atom 和 L0 原文。
10. 演示撤回某个片段后，相关 Memory、资产和索引自动重建。

建议准备三类演示数据：

- 完全合成数据，用于公开和反复调试。
- 由团队成员扮演的模拟访谈，用于功能演示。
- 获得明确比赛展示授权的高度脱敏真实案例，只用于最终受控演示。

## 22. 主要风险与应对

### 22.1 Grok Build 上游复杂度

风险：直接 Fork 全仓库会引入大量无关依赖。

应对：只固定和包裹必要 crates，建立 Hippo 适配层，不让领域代码依赖 Grok 内部细节。

### 22.2 Tencent Memory 通用 Persona 不适配

风险：通用 Prompt 可能过度推断老人身份、健康和性格。

应对：重写领域 Memory 类型、Prompt、证据约束和审核流程，L3 只作为可重建视图。

### 22.3 方言 ASR 误差

风险：错误转录会污染 Memory、资产和分析。

应对：保留音频时间对齐、人工修订、方言词表、低置信度拦截，并在修订后重建派生数据。

### 22.4 大模型幻觉

风险：生成错误事实或因果解释。

应对：事实层强制来源、推断分层、结构校验、人工审核和冲突保留。

### 22.5 伦理争议

风险：积极反馈、隐形评估和敏感追问被理解为操纵或诊断。

应对：将反馈作为记录明确的实验条件，采用动态同意、可停止、可撤回和非诊断性表述。

### 22.6 本地设备损坏或遗失

风险：没有云数据库意味着设备成为关键单点。

应对：加密存储、加密离线备份、文件哈希、恢复演练和最小化保存真实身份。

### 22.7 多位老人数据串扰

风险：通用 Memory 系统默认全局召回。

应对：数据库级 `subject_id` 硬过滤、独立文件目录、权限测试和零泄漏验收门。

## 23. 决策记录

### D-01：Showcase 与 Field Station 分离

原因：公开展示和敏感业务具有完全不同的安全、部署和交互需求。

### D-02：采用 Grok Kernel，不采用整套 Grok 产品

原因：需要 Agent Runtime 和 Tool 机制，不需要编码 Agent 的 TUI、Git 和 Shell 能力。

### D-03：采用 Tencent L0-L3 思想，不直接安装 OpenClaw 插件

原因：分层记忆适合长期访谈，但插件的身份隔离、删除语义和通用 Persona 不满足真实老人数据要求。

### D-04：事实账本和 Memory 分库

原因：业务事实需要事务、版本和合规；Memory 需要召回、压缩和重建。两者生命周期不同。

### D-05：只允许一个 Agent 对老人发言

原因：保持人格一致性，避免多 Agent 冲突，降低安全风险。

### D-06：默认监督模式

原因：真实老人数据采集涉及弱势群体、敏感回忆和研究伦理，初始阶段不适合完全自治。

### D-07：本地优先且不依赖云数据库

原因：符合当前基础设施约束，也减少真实数据集中存放在第三方服务的风险。

### D-08：积极反馈与真实进度分离

原因：保留交互创新，同时避免污染研究数据和形成不可解释的虚假状态。

## 24. 后续实施文档

本设计通过评审后，应继续生成以下实施文档：

- 逐模块和逐文件实施计划。
- 本地事实账本 SQL Schema。
- Hippo Memory Schema 与迁移规范。
- Domain Tool JSON Schema。
- Agent Definition 与 Prompt 规范。
- Consent 与 Safety Policy 规则表。
- 旧系统数据迁移映射表。
- 测试矩阵与验收用例。
- 比赛演示脚本和脱敏数据规范。

## 25. 最终结论

HippoArk 的最佳重构方向不是继续扩展现有网页，也不是把所有业务数据改名为 Memory，而是建立清晰的三层核心：

1. Grok Build 提供可持续运行的 Agent Kernel。
2. TencentDB Agent Memory 的 L0-L3 方法提供面向人物和长期访谈的认知记忆。
3. HippoArk 本地事实账本与加密证据库提供真实研究数据所需的权威性、隔离、授权、撤回和审计。

在这个架构下，“一源双流、晚辈学徒、创伤知情、积极同意、绿野仙踪、知识资产化和纵向语言观察”不再只是页面功能或 Prompt 描述，而会成为 Agent Runtime、Tool 权限、Memory 结构和数据证据链中的可执行机制。
