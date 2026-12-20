# Stage 16 Release Snapshot

Files in this directory are release-time snapshots captured before publication:

- `README.md`, `README.en.md`, `rust-README.md`, `rust-README.en.md`: the README copies embedded in `DroidExtend-Setup-3.2.2.exe` (README finalized before the Setup build at 2026-12-21 02:17:28 +08).
- `notes-3.2.2.release.md`: pre-release notes (size 21,671 B, SHA-256 `79930d26aa408365154f2c5af76061c8e57684f903ff590b5a360c01e23fae4a`); `xtask release` appends the `### 校验` table to the GitHub release body, so the published body differs from this file.

After publication, the following are added here and are **not** part of `dist/Stage16-Evidence-and-Release.zip` or its `MANIFEST.sha256`:

- `release-record.md`
- `github-release-api.json`, `github-latest-api.json`, `github-runs-api.json`, `github-ci-jobs-*.json`, `ci-job-*.log`

Docs-only backfill after publication (`docs/` acceptance report §5.2, ADR-018, 开发日志 / CHANGELOG §82.3, README stage line, `release-record.md`) does not rewrite the published `dist/Stage16-AcceptanceReport-{zh,en}.md` snapshots or the ZIP.
