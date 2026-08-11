# 备份、恢复与整站撤回操作说明

## 设计原则

HippoArk Field Station V1.0 将 `hippo.db` 作为权威事实账本，将 Memory、索引、画像和资产草稿视为可重建派生数据。备份与恢复的目标不是保存“更多副本”，而是在本地离线环境中证明：

- 授权范围可追溯。
- 证据文件可哈希校验。
- Memory 可从事实重建。
- 撤回后残留检索结果为 0。
- 错误密码、hash 失败或恢复中断不会切换 active data pointer。

## 比赛演示边界

Task 26 的演示启动器只加载合成 fixture：

```text
fixtures/synthetic/demo-session.json
```

这不是真实老人数据备份。演示报告会写入临时 demo data 目录下的：

```text
demo-report/competition-demo-report.json
```

## 真实采集前要求

真实老人语言信息采集前必须完成：

1. 受试者知情同意与用途授权。
2. 本地受控数据目录初始化。
3. Ledger、Evidence、Memory 的生产端口装配。
4. DPAPI/用途密钥可用性验证。
5. 至少一次空数据备份恢复演练。
6. 至少一次合成数据撤回演练。

## 推荐备份流程

1. 暂停新访谈和导出。
2. 冻结当前 `hippo.db` 写入窗口。
3. 生成一致性快照。
4. 收集证据 manifest 和证据文件 hash。
5. 使用用途密钥创建加密备份包。
6. 写入备份审计事件。
7. 对备份包执行恢复演练。

`memory.db` 可以不直接备份；恢复后应从事实账本、复核转录和证据链重建。

## 推荐恢复流程

1. 将备份包恢复到新目录。
2. 校验 manifest 中所有 file hash。
3. 校验 product version 和 data format version。
4. 重建 Memory、FTS/vector 索引、Scene/Persona 和资产草稿。
5. 确认完整性失败数为 0。
6. 切换 active data pointer。
7. 写入恢复审计事件。

任何一步失败，保持原 active data pointer 不变。

## 整站撤回流程

整站撤回按固定顺序编排：

1. 冻结对外访问。
2. 撤回事实对象。
3. 清除证据文件。
4. 清除 Memory/索引。
5. 重建 Scene/Persona。
6. 作废导出包。
7. 扫描缓存/日志。
8. 写入无正文完成记录。

撤回完成后必须验证：

- 残留 Memory 检索结果为 0。
- 导出包不再包含撤回对象。
- 审计记录保留 tombstone，但不保留敏感正文。
