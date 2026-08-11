# 河马方舟老年人口述记忆采集与智能体管理系统 V1.0 测试报告

## 1. 测试对象

测试对象为 HippoArk Field Station V1.0，本地构建版本为 1.0.0。测试范围覆盖 Rust 领域核心、本地 Field Server、Field Web、合成演示数据、发布脚本和软著材料包脚本。

## 2. 测试环境

- 操作系统：Windows 本地开发环境
- Rust：项目 `rust-toolchain.toml` 固定工具链
- 前端：Next.js Field Web 与 Showcase
- 数据：仅使用 `fixtures/synthetic` 中的合成数据
- 浏览器：本地 Chrome 或 Playwright 兼容浏览器

## 3. 测试范围

| 类别 | 覆盖点 |
|---|---|
| 领域测试 | SubjectId、Consent、DomainEvent、状态迁移 |
| 证据测试 | 分块录音、哈希 manifest、崩溃恢复 |
| Memory 测试 | L0-L3 写入、检索、冲突、撤回和重建 |
| 智能体测试 | 白名单工具、Safety Gate、人工接管、非诱导追问 |
| 安全测试 | 跨受试者访问、Prompt Injection、路径穿越、未授权外呼 |
| 前端 E2E | 登录、准备、采集、复核、Memory、数据治理、离线恢复 |
| 发布测试 | V1 统一门禁、Windows 发布包、静态 UI 服务、比赛演示脚本 |
| 软著测试 | 源码导出、文档导出、禁入路径、敏感形态和产品版本一致性 |

## 4. 已记录验证命令

Task 26 已形成发布验证门禁，关键命令包括：

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\verify-v1.ps1 -SkipPlaywright -SkipShowcase
```

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\verify-v1.ps1 -SkipShowcase -PlaywrightExecutablePath "C:\Program Files\Google\Chrome\Application\chrome.exe"
```

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build-release.ps1
```

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\test-release-package-smoke.ps1
```

Task 27 新增软著材料包测试：

```powershell
Invoke-Pester scripts/tests/soft-copyright-package.Tests.ps1 -Output Detailed -CI
```

```powershell
powershell -ExecutionPolicy Bypass -File scripts/soft-copyright/verify-package.ps1
```

## 5. 验收标准

- 跨受试者泄漏数为 0。
- 未授权外部模型调用数为 0。
- 撤回后残留 Memory、索引和导出正文数为 0。
- 发布包不包含真实采集数据、真实音频、密钥、日志或本地 Field 数据目录。
- 软著材料包产品全称、简称、版本号与 `product.toml` 一致。
- 软著源码材料只包含自研生产源码和必要配置，不包含第三方源码、构建产物、测试数据或敏感资料。

## 6. 结论

V1.0 的测试体系已覆盖比赛演示、真实采集前的安全边界、离线运行和软著材料生成。最终提交软著前，应使用本报告列出的命令在干净工作区重新运行，并将线下签字确认与平台提交材料一并归档。
