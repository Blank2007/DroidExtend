# 发布时快照说明（Stage 17 / DroidExtend 3.3.0）

本目录由 `docs/evidence/stage17/scripts/build_stage17_archive.py` 在发布前冻结；`dist/Stage17-Evidence-and-Release.zip` 为发布时快照，发布后不改写。

- 发布时载荷：`docs/evidence/stage17/**`（含本说明、`repo/` 源文件快照、验证证据、`EVIDENCE-INDEX.md` / `SUMMARY.md` / `INVENTORY.txt` / `MANIFEST.sha256`）、`docs/STAGE17_ACCEPTANCE_REPORT.md`、`docs/STAGE17_ACCEPTANCE_REPORT.en.md`、`dist/notes-3.3.0.release.md`。
- 发布后回填（不写入本 ZIP）：`docs/evidence/stage17/release/release-record.md`、GitHub Release/CI API 记录、`docs/STAGE17_ACCEPTANCE_REPORT*.md` §5.2、`开发日志.md` / `CHANGELOG.en.md` §83.3。

目标版本：3.3.0 / versionCode 84 / APP_DATE=2026-12-22；基线 3.2.2 / versionCode 82。
