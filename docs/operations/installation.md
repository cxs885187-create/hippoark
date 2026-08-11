# HippoArk Field Station V1.0 安装与启动说明

## 适用范围

本文档面向比赛演示、软著材料核验和离线本地部署验证。V1.0 的目标是证明“无云数据库、无外网依赖也能完成受监督口述记忆采集闭环”。

当前发行启动器默认运行 `synthetic-demo` 模式，只加载 `fixtures/synthetic/demo-session.json`。它适合比赛展示和门禁验证，不应被描述为已经接入真实老人采集数据库的生产包。真实采集前，必须完成本地数据目录初始化、生产 Ledger/Evidence/Memory 端口装配、知情同意流程和备份演练。

## 环境要求

- Windows 10/11 x64。
- PowerShell 5.1+。
- 比赛演示包不需要云数据库，不读取 `DATABASE_URL` 或 `HIPPO_CLOUD_DATABASE_URL`。
- 从源码构建时需要 Rust 1.88+、Node.js/npm，以及项目已安装的前端依赖。

## 从源码验证

在仓库根目录运行：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/verify-v1.ps1
```

如果本机没有 Playwright 默认浏览器，但已安装 Chrome 或 Edge，脚本会优先使用系统浏览器；也可以显式指定：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/verify-v1.ps1 -PlaywrightExecutablePath "C:\Program Files\Google\Chrome\Application\chrome.exe"
```

OpenAPI 生成可能触发外部工具解析，因此默认只检查生成物存在。如需严格漂移检查：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/verify-v1.ps1 -OpenApiDriftCheck
```

## 构建发行包

```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-release.ps1
```

输出目录：

```text
dist/
  HippoArk-Field-Station-V1.0.0-win-x64/
  HippoArk-Field-Station-V1.0.0-win-x64.zip
```

发行目录包含：

- `hippo-field-server.exe`
- `field-web/` 静态前端
- `product.toml`
- `THIRD_PARTY_NOTICES.md`
- `fixtures/synthetic/demo-session.json`
- `docs/operations/`
- `SHA256SUMS.txt`

## 启动比赛演示

从仓库或发行包中运行：

```powershell
powershell -ExecutionPolicy Bypass -File scripts/run-competition-demo.ps1
```

默认地址：

```text
http://127.0.0.1:3210/login
```

演示账号由本地 synthetic launcher 提供：

- 研究员 ID：`demo-researcher`
- 研究员密码：`hippoark-demo-local-only`

## 关键安全边界

- 不使用云数据库。
- 不把真实老人数据、真实录音、真实地址、手机号、身份证号写入 Git。
- 比赛演示只允许使用合成数据。
- 真实采集时，`field-data/`、备份包、密钥、日志和导出包必须存放在受控离线位置，并被 `.gitignore` 排除。
- 如环境中存在 `DATABASE_URL` 或 `HIPPO_CLOUD_DATABASE_URL`，Field Server 会拒绝启动。
