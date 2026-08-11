# 河马方舟老年人口述记忆采集与智能体管理系统 V1.0 软著发布清单

核对日期：2026-08-11
产品版本：V1.0 / 1.0.0

## 1. 当期规则核对

软著最终提交前，以中国版权登记相关平台的当期页面提示为准。本项目材料包按以下公开规则来源组织，并在最终提交当天由负责人复核：

- 北京政务服务网“计算机软件著作权登记”事项页面：登记申请通常需要申请表、身份证明文件、软件鉴别材料以及相关证明文件。
- WIPO Lex 收录的《计算机软件著作权登记办法》：软件鉴别材料通常包括程序和文档的鉴别材料。
- 常见软件鉴别材料实践：源程序和文档各提交前后连续页面；导出脚本按每页 50 行组织源码页，源程序超过 3000 行时采用前 30 页与后 30 页策略。

## 2. 技术冻结清单

- 产品全称与 `product.toml` 一致。
- 版本号与 `product.toml`、发布包名称、文档标题一致。
- `scripts/verify-v1.ps1` 在干净工作区通过。
- `scripts/build-release.ps1` 生成 Windows 本地发布包。
- `scripts/run-competition-demo.ps1` 使用合成数据完成比赛演示。
- `scripts/soft-copyright/export-source.ps1` 生成源码清单、哈希 manifest 和源码鉴别页。
- `scripts/soft-copyright/export-docs.ps1` 生成软件说明、用户手册、设计说明、测试报告、发布清单和权属记录。
- `scripts/soft-copyright/verify-package.ps1` 验证材料包不含禁入路径和敏感形态。

## 3. 材料边界清单

- 自研生产源码：`crates/hippo-*`、`apps/field-server`、`apps/field-web`、`apps/showcase` 与必要发布脚本。
- 第三方依赖：仅在 `THIRD_PARTY_NOTICES.md` 和依赖清单中披露，不纳入自研源码。
- 研究来源：Grok Build 和 TencentDB Agent Memory 仅作为架构与算法思想来源，按固定提交披露。
- 排除项：`legacy`、`node_modules`、`.next`、`out`、`target`、`dist`、`field-data`、`fixtures`、日志、截图、备份、密钥、证件材料和真实采集资料。

## 4. 线下提交清单

以下材料涉及权属和身份，不进入 Git：

- 著作权人身份证明或主体证明。
- 开发者贡献确认与签名页。
- 委托开发、合作开发、职务作品或学校项目权属证明。
- 登记平台要求的申请表与签章材料。
- 使用合成数据生成并经人工复核的界面截图。

## 5. 最终归档清单

- 发布包 zip 与 SHA-256 manifest。
- 软著源码材料包与源码页。
- 软著文档材料包。
- 第三方来源与许可证清单。
- V1 测试报告与门禁输出。
- 线下权属签字记录。
- 最终提交日期、提交平台回执和材料 hash。
