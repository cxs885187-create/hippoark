# 河马方舟老年人口述记忆采集与智能体管理系统 V1.0 设计说明

## 1. 总体架构

系统采用“静态 Showcase + 本地 Field Station”的双边界架构。Showcase 用于项目展示，不连接真实 Field API；Field Station 由 Rust 领域核心、本地 API、Next.js Field Web、本地事实账本、证据目录和独立 Memory 数据库组成。

核心模块如下：

- `hippo-domain`：SubjectId、Consent、Session、DomainEvent 等领域类型。
- `hippo-ledger`：本地事实账本、事务、审计事件和迁移。
- `hippo-evidence`：录音块、加密证据对象、manifest、哈希和崩溃恢复。
- `hippo-redaction`：转写版本、PII 检测、遮蔽和复核状态。
- `hippo-memory`：L0-L3 Memory、检索、冲突、撤回和重建。
- `hippo-policy`：Consent、Safety、Role、External Model 四类决策。
- `hippo-tools`：智能体可调用领域工具注册表。
- `hippo-agent-runtime`：Grok 风格运行时适配、访谈状态机、多步工具循环和模型隔离。
- `hippo-assets` 与 `hippo-analytics`：事实、归因、智慧资产以及确定性语言观察。
- `hippo-export`：授权导出、撤回、备份和恢复。
- `apps/field-server`：本地 Axum API、静态 Field Web 服务和单进程启动器。
- `apps/field-web`：老人端、研究员端、复核台、Memory 与数据治理界面。

## 2. 数据流

受试者创建后，系统写入匿名档案和授权事件。现场采集时，录音块先进入证据目录，再写入哈希 manifest 和事实账本。转写任务产生原始转写版本，人工复核生成修订版本。智能体读取经授权、经策略门禁允许的事实和 Memory，只能通过领域工具追加事件。Memory、资产草稿、索引和分析结果均为可重建派生数据。

## 3. Memory 设计

Memory 不是云数据库替代品，而是本地可重建的长期语义层。L0 保存证据锚点和原子事实，L1 保存事件片段，L2 保存主题和关系，L3 保存长期画像和表达偏好。每条 Memory 均绑定 subject id、来源证据、置信度和撤回状态。撤回发生后，系统删除相关 Memory 和索引，再由剩余事实账本重建。

## 4. 智能体边界

V1.0 的智能体不是开放 Shell 或通用网页代理。它只能通过 `hippo.*` 领域工具访问系统能力，并在每一步经过 Policy Gate 和 Safety Guardian。模型建议不直接落库，必须转化为可审计事件、研究员批准或人工修订。研究员可随时暂停、接管和恢复。

## 5. 安全与隐私设计

系统默认本地运行，不依赖云数据库。真实数据、证据目录、密钥、日志和备份不进入 Git。所有导出按用途 allowlist 生成，家庭预览和比赛材料排除原始音频、内部 prompt、内部日志和未授权内容。发布包和软著包均执行禁入路径扫描、敏感形态扫描、产品版本一致性检查和来源边界检查。

## 6. 错误处理

录音、转写、智能体、Memory、导出和恢复均采用 fail-closed 策略。Consent 或 Safety 不可用时禁止自动发言和外部模型调用；录音提交异常时保持已确认块可核对；恢复失败时不切换 active data pointer；撤回失败时 subject 保持不可见并进入人工补救状态。

## 7. 测试设计

测试覆盖领域不变量、账本隔离、证据崩溃恢复、Memory 撤回、跨受试者安全、Prompt Injection、交互行为评测、Field Web E2E、离线恢复、发布包 smoke 和软著材料包验证。V1 发布门禁由 `scripts/verify-v1.ps1` 统一编排。
