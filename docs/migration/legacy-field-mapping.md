# 旧 POC 迁移字段映射

本文件记录 Task 24 的最小可审计迁移规则。旧 POC 数据库只能以只读方式打开；真实 POC 数据不得进入 Git、测试、截图、日志或软著材料。

## 映射规则

| 旧 POC 对象 | 新系统目标 | 核对规则 |
|---|---|---|
| `Subject` | 匿名 subject | 使用稳定 migration key，不迁移真实身份字段。 |
| `Interaction` | dialogue turn、transcript source、recording source | 保留 source link；录音先核对大小和 SHA-256。 |
| 人工覆写 | transcript revision | 不覆盖机器转录，作为独立 revision 迁移。 |
| `RiskEvent` | safety signal | 保留 interaction source link。 |
| `AssetSnapshot` | 低置信度 asset draft | 需要重新审核后才能进入家庭交付。 |
| Working/Episodic/Semantic Memory | 重建项或隔离项 | 不作为权威事实迁移；能回溯 interaction 的重建，不能回溯的进入隔离报告。 |

## 报告规则

迁移器输出两份报告：

- `migration-report.json`：机器可读核对报告。
- `migration-report.md`：人工复核摘要。

任一 missing audio、audio hash/size mismatch、orphan source link 或 source/target count mismatch 都是 blocking issue，CLI 必须返回非零退出码。
