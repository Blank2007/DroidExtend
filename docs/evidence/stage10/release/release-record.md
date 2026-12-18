# Stage 10 release record — v3.0.0（2026-12-19 发布后回填）

本文件为 `v3.0.0` 正式发布后的回填记录，事实来源为 `tools/release.py` 执行输出（2026-12-19 07:48:42 +08 完成）与 GitHub API 实测（07:49–07:51，仓库 `Blank2007/DroidExtend`）。**已发布的 `dist/` 报告副本与 `dist/Stage10-Evidence-and-Release.zip` 是发布时快照，未改写、未重建；本记录与同步回填的 `README.md`、验收报告 docs 版为发布后回填文本。**

## 1. 发布事实

| 项 | 值 |
| --- | --- |
| Release URL | https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0 |
| Release id / 标题 | `488608897` / `DroidExtend 3.0.0` |
| 状态 | `prerelease=false`，`draft=false`，`published_at` `2026-12-18T23:48:17Z`（= 2026-12-19 07:48:17 +08）；发布流程 07:48:42 +08 完成 |
| `latest` | `v3.0.0`（`/releases/latest` 实测：`tag_name v3.0.0`、id 488608897、`prerelease=false`）；`v2.4.9` 不再是 latest，仍可下载用于回滚 |
| 发布 commit | `68d2fa0091d90679fc5ad2219fe6647dec982390`（短 `68d2fa0`），标题 `DroidExtend 3.0.0 — 阶段 10 正式版：默认 Rust GUI、移除 Python 运行时`，commit date `2026-12-18T23:48:06Z`（= 07:48:06 +08） |
| tag | 注释 tag `v3.0.0`：tag 对象 `0cb4aa4bceb672f770c5a8b590fe07188cc61fba` → commit `68d2fa0`，tagger date `2026-12-18T23:48:12Z`（= 07:48:12 +08）；`target_commitish` = `68d2fa0` |
| Release 说明正文 | `dist/notes-3.0.0.release.md` 内容（18,995 B / 107 行 / 07:41:36 / SHA-256 `a0b6ed7377f7967c7ed1101a1a12affb2bdfb1ffa629d49e098bbae072570cc1` / 0 占位符），末尾由 `release.py` 追加中文「### 校验」表（6 资产大小 + 小写 SHA256，已核对与 API digest 一致）；notes 文件本身未作为单独资产上传 |
| 发布工具 | `tools/release.py`（自动 commit/tag/push/创建 Release/上传资产并 API 复核） |

## 2. 资产（6 项；GitHub API 返回 size 与 sha256 digest 同本地 SHA256 逐一一致）

| 资产 | 大小（B） | SHA-256 |
| --- | ---: | --- |
| `DroidExtend-Setup-3.0.0.exe` | 28,161,677 | `e659456fa46aedcfd649254c9f85f7b88aae2aea03e53c4f3b12a14712ea8c5f` |
| `DroidExtend.apk` | 162,083 | `40ae4e42fb5c86485bf5b3efd3705542fb9a148d32227145e096800f8938fc1d` |
| `dx-app-3.0.0.exe` | 4,880,896 | `c384a02360055bb53185f2006e58be9f91fe3c71fc7a5a59c652c92ca322db77` |
| `Stage10-AcceptanceReport-zh.md` | 77,081 | `be56753d25e119b226ec4e2b64b7f5af6525710c5164832423607722c1608010` |
| `Stage10-AcceptanceReport-en.md` | 77,542 | `c258c76351630a9afa79cba13afbf45a0467077c8b86472fb7cf2d6aad052e92` |
| `Stage10-Evidence-and-Release.zip` | 2,694,235 | `bc26a2055534e44304fb554ba637131fcf2780e1de71eaa83b7f8e46f5b4a138` |

## 3. CI（Rust CI，发布 commit 上）

- Run：`50413151114`，`head_sha 68d2fa0`，event `push`，run 14，created `2026-12-18T23:48:12Z`，URL https://github.com/Blank2007/DroidExtend/actions/runs/50413151114
- 最终状态：`completed`，`conclusion=failure`（更新 `2026-12-18T23:51:25Z`；job `Rust baseline (fmt, clippy, test, xtask)` id `155544395564`）
- 步骤结果：`Check formatting` 成功；`Lint (clippy, warnings are errors)` 成功；`Build and run tests` 失败；后续步骤（`Minimal dx-app binary smoke`、`xtask version…`、静态打包测试、`xtask check`）均 `skipped`
- 失败用例：`dx-app --test stage7_cli` 20 passed / 3 failed — `doc_and_privacy_serve_embedded_assets`（`dx-app/tests/stage7_cli.rs:966`）、`doc_bodies_report_the_running_version_and_date`（`:1001`）、`stop_when_idle_is_a_noop_and_quit_flag`（`:1261`）
- 失败原因（据 CI 日志）：托管 runner 默认 UI 语言为英文，而这三个测试假设全新数据目录默认中文（`manual` 标题输出 `DroidExtend manual   v3.0.0` 而非含「使用说明」；英文与默认隐私正文相同；中文日志「当前没有在投屏」被本地化为英文）。本机 zh-CN 门禁全部通过（1,265 tests）；属测试对语言环境的假设，不是发布资产/功能缺陷；发布后未改源码，记为 CI 发现与后续项（验收报告 §11.3 F8）

## 4. 发布后回填说明

- 回填时间：2026-12-19 07:52–07:54 +08；回填对象：`docs/STAGE10_3_0_0_RELEASE.en.md`（§7.5、§8.1、§12、§14 等）、中文验收报告（由 stage6-doc-zh 同步）、本目录 `README.md` 与本文件。
- 未修改：`dist/` 下的已发布报告副本与 ZIP、`EVIDENCE-INDEX.md`（均保持发布时快照；`EVIDENCE-INDEX.md` 与 ZIP 未重建）。
- 本次 docs 回填不产生新 CI run（`rust.yml` `paths` 不含 README/docs/日志）。
