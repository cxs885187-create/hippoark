# 证据存储安全边界

## 1. 唯一业务入口

应用层只能通过 `hippo_ledger::FieldEvidence` 提交和读取录音证据。`hippo-evidence` 只提供与路径无关的加密编解码能力，不公开文件系统 root、open、prepare、publish 或 read API。账本写入与加密对象发布由 `FieldEvidence` 聚合根统一协调，外部调用者不能选择另一个证据目录绕过账本。

## 2. EvidenceRoot 句柄

证据目录不能以裸路径直接传入 `FieldEvidence::open`。调用者必须先通过以下方法获得不透明的 `EvidenceRoot`：

- `FieldEvidence::bootstrap_evidence_root`：在可信父目录下首次创建或验证证据根目录。
- `FieldEvidence::open_evidence_root`：为已有证据根目录取得经过验证的句柄。

`FieldEvidence::open` 会消费该句柄。在 Windows 上，句柄从目录验证后一直持有到聚合根完成账本绑定，可阻止这段时间内对根目录的重命名或替换。

## 3. 可信父目录前提

`trusted_parent` 是明确的部署安全边界，不是任意用户可写目录。部署时必须满足：

- 父目录仅允许当前采集账户和受信任管理员写入。
- 老人端、局域网访客、模型进程和普通 Web 请求不能创建、重命名或删除其中的目录项。
- 不在同步盘、公共共享目录、可被低权限账户修改的目录或不受控挂载点中保存证据根。
- 备份程序不能在采集运行期间原地替换证据根；恢复必须使用后续受控 restore/rebind 流程。

管理员权限、内核级攻击或已失守的采集账户不在该边界能够独立抵御的威胁模型内。

## 4. 身份与绑定

store ID 只能是 32 字节小写十六进制文本，不包含换行。首次创建采用同目录临时文件、完整写入、文件同步、不可覆盖的原子发布和根目录同步；并发首次启动只接受一个赢家。空值、部分写入、大写、超长或尾随字符均拒绝。

账本永久绑定 store ID、证据密钥指纹和 canonical root 指纹。canonical root 指纹不经过有损字符串转换：Windows 使用 UTF-16LE code units，Unix 使用原始 `OsStr` 字节。因此移动、复制或用新目录替换旧目录都会失败关闭。

## 5. 残余 TOCTOU 风险

不同平台无法用同一个标准库操作把“检查完整祖先链”和“取得最终目录句柄”表达成单个原子系统调用。实现已经使用 no-follow 文件句柄、拒绝 reparse point/symlink、持有根目录与对象目录句柄，并将路径检查与打开紧邻执行；但在非 Windows 平台以及父目录可被恶意主体修改时，仍存在很窄的检查到打开窗口。

因此，`EvidenceRoot` 能缩小并关闭后续的 root-open 到 ledger-binding 窗口，但不能替代可信父目录 ACL。该残余风险必须通过部署权限、专用采集账户、进程隔离和恢复流程共同控制。
