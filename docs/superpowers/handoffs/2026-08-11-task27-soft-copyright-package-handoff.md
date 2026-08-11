# Task 27 handoff：V1.0 软著材料包

日期：2026-08-11  
分支：`codex/field-station-v1`  
工作区：`C:\Users\Cxs07\.config\superpowers\worktrees\hippo_ark_poc\field-station-v1`

## 最终提交

- Task 27 材料包提交：`4d1bfca195a880d95725e1f9153ba1e3a860abbb`
- 提交信息：

```text
docs: add V1 software copyright package
```

## 已完成范围

- 新增软著源码导出脚本：
  - `scripts/soft-copyright/export-source.ps1`
- 新增软著文档导出脚本：
  - `scripts/soft-copyright/export-docs.ps1`
- 新增软著包校验脚本：
  - `scripts/soft-copyright/verify-package.ps1`
- 新增 Pester 验收测试：
  - `scripts/tests/soft-copyright-package.Tests.ps1`
- 新增 V1.0 软著材料文档：
  - `docs/soft-copyright/software-description.md`
  - `docs/soft-copyright/user-manual.md`
  - `docs/soft-copyright/design-description.md`
  - `docs/soft-copyright/test-report.md`
  - `docs/soft-copyright/release-checklist.md`
  - `docs/soft-copyright/ownership-decision-record.md`
- 更新源码边界说明：
  - `docs/soft-copyright/source-boundary.md`

## 关键设计决策

- 源码导出只选择自研生产源码和必要配置，排除 `legacy`、`node_modules`、`.next`、`out`、`target`、`dist`、`field-data`、`fixtures`、测试目录、日志、截图、备份和密钥目录。
- Rust 文件导出副本会剥离 `#[cfg(test)]` 内联测试模块，避免把合成电话号码、攻击样例和测试夹具文本误纳入软著源码页；原仓库源码不被修改。
- 源码材料生成：
  - `source-list.txt`
  - `source-manifest.json`
  - `identification-materials/source-page-*.txt`
- 当前默认源码包统计：
  - 生产源码文件：207
  - 源码鉴别页：60
  - 产品全称：河马方舟老年人口述记忆采集与智能体管理系统
  - 版本：V1.0
- 文档材料生成：
  - 7 个 Markdown 文档
  - `docs-manifest.json`
- 包级校验覆盖：
  - 禁入路径
  - 敏感形态
  - 产品名和版本一致性
  - `source-list.txt` provenance 检查
  - `source-manifest.json` 哈希一致性
  - 源码页存在性
  - 篡改后 `field-data` 注入失败

## 已通过验证

```powershell
Invoke-Pester scripts/tests/soft-copyright-package.Tests.ps1 -Output Detailed -CI
```

结果：4/4 passed。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\soft-copyright\export-source.ps1
```

结果：exit 0。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\soft-copyright\export-docs.ps1
```

结果：exit 0。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\soft-copyright\verify-package.ps1
```

结果：exit 0。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-v1.ps1 -SkipPlaywright -SkipShowcase
```

结果：exit 0。

```powershell
git diff --cached --check
```

结果：exit 0。

## 输出产物

默认材料包生成在：

```text
dist/soft-copyright
```

`dist/` 已被 `.gitignore` 忽略，不进入 Git。

## 未执行最终 tag 的原因

计划中的最终 tag `hippoark-field-station-v1.0.0` 暂未创建。原因是软著权属涉及著作权人、开发者贡献、合作/委托/学校/职务关系和线下签字材料，不能由代码代理擅自确认。

在执行最终 tag 前，负责人应线下完成：

- 著作权人主体确认。
- 开发者贡献范围确认。
- 委托、合作、学校项目或职务作品关系核对。
- 签名页、主体证明、申请表和回执材料离线归档。

完成后可执行：

```powershell
git tag -a hippoark-field-station-v1.0.0 -m "HippoArk Field Station V1.0.0"
```

## 数据与合规边界

- 未提交真实老人数据、真实音频、手机号、地址、身份证号、真实截图、真实日志、API Key、私钥、真实 Field 数据库或真实采集音频。
- 允许的合成测试例外保持不变：
  - `fixtures/synthetic/legacy-poc.db`
  - `fixtures/synthetic/audio/legacy-turn-1.wav`
  - `fixtures/synthetic/demo-session.json`
- V1 比赛包继续保持本地优先和合成演示边界，不引入云数据库假设。
