# HippoArk Local Real Pilot 本地真实采集操作指南

## 适用范围

本指南用于第一阶段真实本地采集：保存真实老人语音分块、记录 `manifest.jsonl`、同步停止事件，并在研究员实时控制台查看本地摘要。

这一阶段不需要云数据库，不强制需要大模型、ASR 或 Memory 自动生成。真实证据以本地 `evidence/manifest/ledger` 为准；Memory 只是后续可重建的派生层，不是数据库。

## 启动

默认启动：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\run-local-real-pilot.ps1
```

默认数据目录：

```text
%LOCALAPPDATA%\HippoArk\field-data-local-real-pilot
```

指定数据目录：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\run-local-real-pilot.ps1 -DataDir "D:\HippoArkFieldData"
```

脚本会设置：

- `HIPPO_FIELD_MODE=local-real-pilot`
- `HIPPO_FIELD_BIND=127.0.0.1:3210`
- `HIPPO_FIELD_DATA_DIR=<本地数据目录>`
- `HIPPO_RESEARCHER_ID`
- `HIPPO_RESEARCHER_PASSWORD`

脚本会移除当前进程里的 `DATABASE_URL` 和 `HIPPO_CLOUD_DATABASE_URL`，避免误接云数据库。

## 全功能手动测试

1. 打开 `http://127.0.0.1:3210/login`。
2. 使用脚本输出的研究员账号和密码登录。
3. 进入 `/prepare`。
4. 确认授权范围。
5. 确认研究条件。
6. 硬门禁必须通过：麦克风、试录回放、磁盘空间、事实账本、DPAPI 密钥。
7. ASR、模型、Memory、网络可以标记失败；系统应显示“人工降级可启动”。
8. 点击“创建访谈会话”。
9. 记录页面显示的老人端配对码。
10. 打开老人端链接。
11. 输入配对码并确认配对。
12. 点击“开始访谈”，允许浏览器麦克风权限。
13. 至少等待 20 秒，让浏览器产生两个 10 秒录音分块。
14. 点击“停止访谈”。
15. 打开实时控制台链接。
16. 确认“本地真实采集摘要”显示分块数、总字节数和停止同步状态。
17. 到数据目录检查：

```text
evidence/subjects/{subject_id}/sessions/{session_id}/raw-audio/
evidence/subjects/{subject_id}/sessions/{session_id}/manifest.jsonl
evidence/subjects/{subject_id}/sessions/{session_id}/stop.json
ledger/pilot-ledger.jsonl
```

18. 停止服务器并重新运行启动脚本。
19. 再次打开实时控制台，确认 summary 能从本地文件恢复。

## 数据安全

- 不要把真实 `field-data` 目录复制进仓库。
- 不要把真实音频、转录文本、截图、日志提交到 Git。
- 软著材料只放合成演示数据和界面截图，不放真实老人数据。
- Memory 不是数据库；真实证据以本地 evidence、manifest 和 ledger 为准。
- 采集前应确认受试者授权范围和研究条件，真实数据只在授权范围内采集、存储和展示。
