# 阶段 7 门禁摘要（stage7-release 独立复跑）

- 工作树：`D:\probe_test\droid-extend-s7merge`，分支 `stage7-merge`，HEAD `d6e7d25b8c95b485342b88d67605539495959144`（阶段 7 改动当时尚未提交）
- 运行时间：2026-12-19 05:24:53 – 05:25:38（+08:00）；全部命令为本次实际复跑（非引用 recon/verifier 结果）；当时工作树已含 rustfmt 格式化后的 dx-shell 与 stage7-app-dev 合并内容
- 环境：Windows / PowerShell 5.1 / cargo（离线）；`$env:TEMP = $env:TMP = rust\target\tmp`；cargo 命令在 `rust\` 下执行，Python 测试在工作树根执行；原始输出经 `cmd /c ... > file 2>&1` 捕获（退出码为命令真实退出码）
- 说明：clippy/fmt 为增量缓存（耗时较短）；`cargo test` 与 `xtask check` 完整执行。本次未构建 release 安装包/zip。

| 门禁 | 命令 | 目录 | exit code | 耗时 | 原始输出 | 关键结果 |
|---|---|---|---|---|---|---|
| fmt | `cargo fmt --all -- --check` | `rust/` | **0** | 781 ms | `fmt.txt`（0 B，无输出） | 格式干净 |
| clippy | `cargo clippy --workspace --all-targets --offline -- -D warnings` | `rust/` | **0** | 416 ms | `clippy.txt`（72 B） | `Finished dev profile ... in 0.28s`，无 warning |
| cargo-test | `cargo test --workspace --all-targets --offline` | `rust/` | **0** | 21,232 ms | `cargo-test.txt`（85,980 B） | **29 个 test result 段，1,243 passed / 0 failed / 0 ignored**（脚本按段求和复核；含 dx-shell 45 tests） |
| xtask-check | `cargo run -q -p xtask --offline -- check` | `rust/` | **0** | 21,963 ms | `xtask-check.txt`（90,134 B） | `Result: PASS - 37 suites; 1243 passed; 0 failed; 0 ignored`；`TOTAL (37 suites) 1243 0 0` |
| webui-stage7 | `python -m unittest tests.test_webui_stage7 -v` | 根 | **0** | 379 ms | `webui-stage7.txt`（7,679 B） | `Ran 63 tests in 0.278s` / `OK`（63 个 `... ok`） |

退出码明细见 `exitcodes.txt`（`name<TAB>exit<TAB>elapsed`）。

## 与外部报告的关系
- 独立 verifier 报告（`docs/evidence/stage7/verifier-report.md`，05:24:34 落盘，21,323 B，SHA-256 `3ee96f9e52c44604947b2351501ba73f934633a58901ee19b847f221080f54cd`）在 05:20:20–05:20:43 独立复跑了 fmt/clippy/cargo test（29 段 1,243 passed）/ webui（63 OK），结论 PASS（限冻结边界，含 MINOR-1..3 与 GAP/UNVERIFIED）；本目录为随后 05:24–05:25 的再一次独立复跑，结果一致。
- 本文件与原始输出由 stage7-release 写入；未修改 gui/、implementation.md、verifier-report.md、验收报告或 notes。
