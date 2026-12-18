#!/usr/bin/env python3
"""Build dist/Stage10-Evidence-and-Release.zip for DroidExtend stage 10.

Reproducible: sorted entries, fixed timestamps, no target/.git, no dist exe/apk/Setup.
Includes docs/evidence/stage10/** (gates, upgrade-fixture for verifier MAJOR-1,
smoke, stability, verifier-report, release), both acceptance reports, 3.0.0
release notes, rust/dx-shell/web/**, and key stage-10 source files, plus
MANIFEST.sha256.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
EVIDENCE_REL = "docs/evidence/stage10"

# (relative-to-root path, kind) -- kind: "file" or "dir"
INCLUDE_FILES = [
    "docs/阶段10-3.0.0正式版与Python移除.md",
    "docs/STAGE10_3_0_0_RELEASE.en.md",
    "dist/notes-3.0.0.release.md",
    "tools/installer/DroidExtend.iss",
    "tools/release.py",
    "tools/auto_release.py",
    "rust/dx-app/src/cli.rs",
    "rust/dx-app/src/cli/gui.rs",
    "rust/dx-shell/src/assets.rs",
    "rust/xtask/src/main.rs",
    ".github/workflows/ci.yml",
    ".github/workflows/rust.yml",
    "host/version.py",
    "android/AndroidManifest.xml",
    "tools/toolchain.lock.json",
]
INCLUDE_DIRS = [
    EVIDENCE_REL,
    "rust/dx-shell/web",
]
REQUIRED = [
    "docs/阶段10-3.0.0正式版与Python移除.md",
    "docs/STAGE10_3_0_0_RELEASE.en.md",
    "dist/notes-3.0.0.release.md",
    EVIDENCE_REL + "/EVIDENCE-INDEX.md",
    EVIDENCE_REL + "/gates/exitcodes.txt",
    EVIDENCE_REL + "/upgrade-fixture/RESULT.md",
    EVIDENCE_REL + "/upgrade-fixture/fixture-output.txt",
]
EXPECTED_OPTIONAL = [
    EVIDENCE_REL + "/verifier-report.md",
    EVIDENCE_REL + "/smoke",
    EVIDENCE_REL + "/stability",
    EVIDENCE_REL + "/release/README.md",
]
EXCLUDE_PARTS = {"__pycache__", ".git", "target"}
EXCLUDE_SUFFIXES = {".pyc", ".pyo"}
MAX_ZIP_BYTES = 10 * 1024 * 1024


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def collect(root: Path) -> tuple[list[tuple[str, Path]], list[str], list[str]]:
    files: dict[str, Path] = {}
    missing: list[str] = []
    missing_optional: list[str] = []

    def add_file(rel: str) -> None:
        p = root / rel
        if p.is_file():
            files[rel.replace("\\", "/")] = p
        else:
            missing.append(rel)

    for rel in INCLUDE_FILES:
        add_file(rel)
    for d in INCLUDE_DIRS:
        dp = root / d
        if not dp.is_dir():
            missing.append(d)
            continue
        for p in sorted(dp.rglob("*")):
            if not p.is_file():
                continue
            if any(part in EXCLUDE_PARTS for part in p.parts):
                continue
            if p.suffix.lower() in EXCLUDE_SUFFIXES:
                continue
            rel = p.relative_to(root).as_posix()
            files[rel] = p
    for rel in EXPECTED_OPTIONAL:
        if not (root / rel).exists():
            missing_optional.append(rel)
    ordered = [(rel, files[rel]) for rel in sorted(files)]
    return ordered, missing, missing_optional


def build_zip(root: Path, out: Path, entries: list[tuple[str, Path]]) -> dict:
    manifest_lines: list[str] = []
    payloads: list[tuple[str, bytes]] = []
    for rel, path in entries:
        data = path.read_bytes()
        payloads.append((rel, data))
        manifest_lines.append(f"{sha256_bytes(data)}  {len(data):>10}  {rel}")
    manifest = ("\n".join(manifest_lines) + "\n").encode("utf-8")

    out.parent.mkdir(parents=True, exist_ok=True)
    tmp = out.with_suffix(out.suffix + ".tmp")
    with zipfile.ZipFile(tmp, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for name, data in payloads + [("MANIFEST.sha256", manifest)]:
            info = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            info.create_system = 3
            zf.writestr(info, data)
    tmp.replace(out)
    data = out.read_bytes()
    return {
        "out": str(out),
        "zip_bytes": len(data),
        "zip_sha256": sha256_bytes(data),
        "entries": len(payloads) + 1,
        "payload_files": len(payloads),
        "uncompressed_bytes": sum(len(d) for _, d in payloads) + len(manifest),
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="Build Stage10 evidence+release zip")
    ap.add_argument("--root", default=str(ROOT))
    ap.add_argument("--out", default="dist/Stage10-Evidence-and-Release.zip")
    ap.add_argument("--strict", action="store_true", help="fail on missing optional evidence")
    ap.add_argument("--list", action="store_true", help="print included file list")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()
    root = Path(args.root).resolve()
    out = Path(args.out)
    if not out.is_absolute():
        out = root / out

    entries, missing, missing_optional = collect(root)
    core_missing = [m for m in missing if any(m == r or m.startswith(r + "/") for r in REQUIRED)]
    if core_missing:
        msg = "missing required inputs: " + ", ".join(core_missing)
        if args.json:
            print(json.dumps({"ok": False, "error": msg, "missing": missing}, ensure_ascii=False))
        else:
            print("ERROR:", msg, file=sys.stderr)
        return 2
    for m in missing:
        if m not in core_missing:
            print("notice: missing optional include:", m, file=sys.stderr)
    for m in missing_optional:
        print("notice: missing expected optional evidence:", m, file=sys.stderr)
    if args.strict and missing_optional:
        print("ERROR: --strict and optional evidence missing", file=sys.stderr)
        return 3

    result = build_zip(root, out, entries)
    result["ok"] = True
    result["missing_optional"] = missing_optional
    result["included"] = [rel for rel, _ in entries]
    if result["zip_bytes"] > MAX_ZIP_BYTES:
        print(f"WARNING: zip exceeds {MAX_ZIP_BYTES} bytes", file=sys.stderr)
    if args.json:
        print(json.dumps(result, ensure_ascii=False, indent=2))
    else:
        print(
            f"ok files={result['entries']} zip={result['zip_bytes']}B sha256={result['zip_sha256']} "
            f"uncompressed={result['uncompressed_bytes']}B"
        )
        if args.list:
            for rel in result["included"]:
                print(" ", rel)
            print("  MANIFEST.sha256")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
