## 改了什么 / What changed

## 为什么 / Why

## 怎么验证的 / How it was verified
<!-- 真机测过？只跑了测试脚本？贴一下关键输出
     Tested on a real device? Only ran a test script? Paste the key output -->

## 自查 / Self-check
- [ ] 没有在 `rust/`、`android/src/`、`tools/*.ps1` 里写死我这台机器的路径
- [ ] No paths from my own machine were hard-coded in `rust/`, `android/src/` or `tools/*.ps1`
- [ ] `cargo xtask check` 全绿，`cargo fmt --all -- --check` 通过
- [ ] `cargo xtask check` is green and `cargo fmt --all -- --check` passes
- [ ] 改版本号用的是 `cargo xtask set-version` / `bump`，`cargo xtask verify-version` 通过
- [ ] Version changes went through `cargo xtask set-version` / `bump` and `cargo xtask verify-version` passes
- [ ] 用户能看到的行为变化，写进了 `开发日志.md`
- [ ] User-visible behaviour changes were written into `开发日志.md`
