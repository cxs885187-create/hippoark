# 比赛演示运行手册

## 演示目标

比赛演示用于展示 HippoArk Field Station V1.0 的核心创新：

- 无云数据库的本地 Field Station。
- 用途级积极同意。
- 受监督 Agent 追问与研究员接管。
- 绿野仙踪/受监督智能体条件可区分。
- 正向反馈与真实采集进度分离。
- 一源双流：事实证据链与 Memory/资产派生分离。
- 撤回后重建，并验证残留为 0。

## 演示数据

只使用：

```text
fixtures/synthetic/demo-session.json
```

演示中出现的受试者、访谈、Memory、证据链和导出内容均为合成样例。不得临时替换成真实老人音频、真实转录或真实家庭资料。

## 启动命令

```powershell
powershell -ExecutionPolicy Bypass -File scripts/run-competition-demo.ps1
```

可指定端口：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/run-competition-demo.ps1 -Bind 127.0.0.1:3210
```

可指定临时数据目录：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/run-competition-demo.ps1 -DataDir D:\HippoArkDemoData
```

## 建议演示路线

1. 打开 `http://127.0.0.1:3210/login`。
2. 说明系统拒绝云数据库环境变量，所有演示数据来自本机 synthetic fixture。
3. 进入“准备”，展示逐项用途授权。
4. 展示研究条件：研究员手动、绿野仙踪、受监督智能体。
5. 进入“老人端”，展示开始、暂停、继续、停止，并说明停止先本地生效。
6. 进入“复核”，展示人工 revision、PII 替换、Memory 准入门禁。
7. 进入“实时”，展示候选话术、Safety Gate、研究员接管。
8. 进入“Memory”，展示 Scene → Atom → Evidence → 时间戳来源链。
9. 执行撤回，展示 affected artifacts、完整性扫描和 tombstone。
10. 进入“数据”，展示用途授权导出、加密备份与恢复说明。

## 退出后产物

脚本退出时会保留：

```text
<demo-data-dir>/demo-report/competition-demo-report.json
```

该报告只记录演示 fixture、临时数据目录、启动/退出时间和“未加载真实老人数据”的声明。

## 讲解边界

可以说：

- “该演示包证明核心业务闭环可以在没有云数据库的本地环境运行。”
- “Memory 是可重建派生层，不替代事实账本。”
- “真实采集前需要启用生产本地数据目录、密钥、备份和端口装配。”

不要说：

- “已经接入真实老人生产数据库。”
- “Memory 可以完全替代数据库。”
- “比赛演示数据来自真实老人。”
