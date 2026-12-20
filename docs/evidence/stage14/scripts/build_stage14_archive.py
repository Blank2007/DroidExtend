#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Stage 14 evidence index / inventory / summary / release-snapshot ZIP builder.

Deterministic archive: entries sorted, fixed timestamp 1980-01-01T00:00:00Z,
deflate. MANIFEST.sha256 lists every entry except itself as
'<sha256>  <size:>10>  <rel>'. Re-running overwrites the ZIP and the generated
EVIDENCE-INDEX.md, SUMMARY.md and INVENTORY.txt.

Usage: python docs/evidence/stage14/scripts/build_stage14_archive.py [--no-zip]
"""
import hashlib
import os
import sys
import zipfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", ".."))
EV = "docs/evidence/stage14"
ZIP_OUT = "dist/Stage14-Evidence-and-Release.zip"
GENERATED = {"EVIDENCE-INDEX.md", "SUMMARY.md", "INVENTORY.txt"}
FIXED = (1980, 1, 1, 0, 0, 0)

EXTERNAL = [
    "docs/阶段14-补齐五个缺失功能：程序内更新测速光标检测与USB驱动.md",
    "docs/STAGE14_IN_APP_UPDATE_LINKSPEED_CURSOR_USB_DRIVER.en.md",
    "dist/notes-3.2.0.release.md",
    "README.md", "README.en.md", "rust/README.md", "rust/README.en.md",
    "docs/ADR.md", "docs/ADR.en.md",
    "开发日志.md", "CHANGELOG.en.md",
    "AGENTS.md", "第三方组件许可.txt",
    "rust/Cargo.toml", "rust/Cargo.lock",
    "tools/installer/DroidExtend.iss", "android/AndroidManifest.xml",
    ".github/workflows/rust.yml", ".github/workflows/ci.yml",
    "tools/toolchain.lock.json",
    "rust/xtask/Cargo.toml", "rust/xtask/src/main.rs", "rust/xtask/src/build.rs",
    "rust/xtask/src/release.rs", "rust/xtask/src/autorel.rs",
    "rust/xtask/tests/stage9_packaging.rs",
    "rust/dx-app/Cargo.toml", "rust/dx-app/src/main.rs",
    "rust/dx-app/src/cli.rs", "rust/dx-app/src/cli/gui.rs", "rust/dx-app/src/cli/tools.rs",
    "rust/dx-app/tests/stage7_cli.rs",
    "rust/dx-app/assets/manual_zh.txt", "rust/dx-app/assets/manual_en.txt",
    "rust/dx-app/assets/about_zh.txt", "rust/dx-app/assets/about_en.txt",
    "rust/dx-app/assets/changelog_zh.txt", "rust/dx-app/assets/changelog_en.txt",
    "rust/dx-update/Cargo.toml", "rust/dx-update/src/lib.rs",
    "rust/dx-update/src/http.rs", "rust/dx-update/src/install.rs",
    "rust/dx-update/src/tests.rs", "rust/dx-update/tests/fixtures/mock_update.rs",
    "rust/dx-core/src/settings.rs",
    "rust/dx-shell/src/bridge.rs", "rust/dx-shell/src/gui.rs", "rust/dx-shell/web/app.js",
]

GROUP_LABELS = [
    ("build", "build: 产物哈希/构建日志"),
    ("gates", "gates: 最终门禁日志（fmt/clippy/tests/verify-version/en-locale）与首轮 xtask-check 环境挂起记录"),
    ("probe/ui-actions", "probe/ui-actions: GUI 动作探针 19/19（最终 exe）"),
    ("probe/linkspeed", "probe/linkspeed: 链路测速探针 8/8（最终 exe）"),
    ("probe/update-network", "probe/update-network: WinHTTP IE 代理/网络实测日志"),
    ("update-chain", "update-chain: 真实更新链 3.0.9 测试构建 → 3.1.0（27/28，唯一 FAIL 为预期 N/A）"),
    ("e2e", "e2e: 全量真机镜像测试 163/163（最终 exe）"),
    ("stability", "stability: 稳定性说明（本阶段未重跑 40 分钟）"),
    ("probe/update-network-extra", "probe/update-network-extra"),
    ("release", "release: 发布时快照（README 中英 + notes-3.2.0 + 快照说明）"),
    ("scripts", "scripts: 探针/门禁/更新链/归档脚本"),
]

def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()

def sha256_file(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for chunk in iter(lambda: f.read(1 << 20), b''):
            h.update(chunk)
    return h.hexdigest()

def collect():
    files = set()
    for rel in EXTERNAL:
        p = os.path.join(ROOT, rel)
        if not os.path.isfile(p):
            raise SystemExit('missing external input: ' + rel)
        files.add(rel)
    ev_root = os.path.join(ROOT, EV)
    for dirpath, dirnames, filenames in os.walk(ev_root):
        dirnames.sort()
        for name in sorted(filenames):
            full = os.path.join(dirpath, name)
            rel = os.path.relpath(full, ROOT).replace(os.sep, '/')
            if os.path.dirname(rel) == EV and name in GENERATED:
                continue
            files.add(rel)
    return sorted(files)

def group_of(rel):
    if rel.startswith(EV + '/'):
        sub = rel[len(EV) + 1:]
        if '/' in sub:
            top = sub.split('/')[0]
            if top == 'probe':
                return 'probe/' + sub.split('/')[1]
            return top
        return 'evidence 顶层'
    if rel.startswith('docs/阶段14') or rel.startswith('docs/STAGE14'):
        return '报告: 中文/英文验收报告'
    if rel.startswith('dist/notes-'):
        return '发布说明: notes-3.2.0.release.md'
    return '冻结源文件: 源码/配置/ADR/README/日志/许可'

def label_of(group):
    for g, lab in GROUP_LABELS:
        if g == group:
            return lab
    return group

def main():
    no_zip = '--no-zip' in sys.argv
    files = collect()
    entries = []
    for rel in files:
        full = os.path.join(ROOT, rel)
        data = open(full, 'rb').read()
        entries.append({'rel': rel, 'size': len(data), 'sha': sha256_bytes(data), 'data': data})

    groups = {}
    for e in entries:
        g = group_of(e['rel'])
        groups.setdefault(g, []).append(e)

    order = [g for g, _ in GROUP_LABELS] + ['evidence 顶层', '报告: 中文/英文验收报告',
             '发布说明: notes-3.2.0.release.md', '冻结源文件: 源码/配置/ADR/README/日志/许可']
    group_names = [g for g in order if g in groups] + sorted(g for g in groups if g not in order)

    total_bytes = sum(e['size'] for e in entries)
    total_files = len(entries)
    BT = chr(96)

    inv = ['# Stage 14 payload inventory — %d files, %d bytes' % (total_files, total_bytes),
           '# <sha256>  <size>  <repo-relative path>']
    for e in entries:
        inv.append('%s  %10d  %s' % (e['sha'], e['size'], e['rel']))
    inv_text = '\n'.join(inv) + '\n'

    idx = ['# Stage 14 Evidence Index — DroidExtend 3.2.0', '',
           '阶段 14（补齐五个缺失功能：程序内更新、链路测速、光标绘制检测、USB 驱动安装）验收证据索引。由 ' + BT + 'docs/evidence/stage14/scripts/build_stage14_archive.py' + BT + ' 生成。', '',
           '## 摘要', '',
           '| 项 | 值 |', '|---|---|',
           '| 生成时间 | 2026-12-20 |',
           '| 归档载荷文件数 | %d（另有 SUMMARY.md、EVIDENCE-INDEX.md、INVENTORY.txt 与 MANIFEST.sha256） |' % total_files,
           '| 归档载荷总字节 | %s |' % format(total_bytes, ','),
           '| 目标版本 | 3.2.0（正式版；versionCode 80；24 处版本字面量） |',
           '| 复核 | ' + BT + 'verifier-report.md' + BT + '（46,556 B，' + BT + '28decc61…' + BT + '，带条件 PASS，BLOCKER 0 / MAJOR 0，2026-12-20 16:50 第三稿） |',
           '| 发布事实 | 发布前快照；发布后回填 docs 报告 §5.2、' + BT + 'release/release-record.md' + BT + '、日志 §80.3 与 README |', '',
           '## 分组统计', '',
           '| 分组 | 文件数 | 字节 |', '|---|---|---|']
    for g in group_names:
        es = groups[g]
        idx.append('| %s | %d | %s |' % (label_of(g), len(es), format(sum(e['size'] for e in es), ',')))
    for g in group_names:
        idx += ['', '## ' + label_of(g), '', '| 文件 | 字节 | SHA-256 |', '|---|---|---|']
        for e in sorted(groups[g], key=lambda x: x['rel']):
            idx.append('| ' + BT + e['rel'] + BT + ' | ' + format(e['size'], ',') + ' | ' + BT + e['sha'] + BT + ' |')
    idx_text = '\n'.join(idx) + '\n'

    groups_md = '\n'.join('| %s | %d | %s |' % (label_of(g), len(groups[g]), format(sum(e['size'] for e in groups[g]), ',')) for g in group_names)
    summary = '''# Stage 14 Evidence Summary — DroidExtend 3.2.0

生成：2026-12-20；目标版本 3.2.0（正式版，versionCode 80）；基线 3.1.0 / 阶段 13。

归档载荷 {n} 个文件、{b} 字节（不含 MANIFEST 与生成时自计的 INVENTORY）；生成文件 SUMMARY.md/EVIDENCE-INDEX.md/INVENTORY.txt 一并入包。

| 分组 | 文件数 | 字节 |
|---|---|---|
{gm}

## 关键结论（2026-12-20 16:51 冻结，发布前）

- 需求（m72225/m72237）：3.0.2 点「检查更新」报 E_UNIMPLEMENTED；用户要求所有历史功能像 2.4.x 一样完整可用。本阶段补齐 5 个 act：checkUpdate、installUpdate、linkspeed、cursorCheck、installUsbDriver。用户仍装 3.0.2，需手动安装一次 3.2.0 后程序内更新才可用。
- 实现：dx-update（WinHTTP FFI + IE 系统代理兜底、GitHub Releases 查询/预发布排序/资产选择/SHA-256+size+MZ+白名单/进度与取消/apply_update.ps1 交接）；dx-app cli/tools.rs（链路测速 6 s + 码率上限自动下调、15 个系统光标读取与报告 ZIP、USB 驱动安装/指引）；gui.rs 更新检查/下载/自动检查/托盘通知/quit_for_update；dx-shell wants_quit 轮询；stage7_cli 新测试；assets changelog/manual；APP_DATE=2026-12-20。
- 门禁（gates/，gates-final 15:47–15:48 + tests-en 16:32）：fmt/clippy/verify-version/tests-en-stage7 均 exit 0；cargo test --workspace 39 suites / 1,458 passed / 0 failed / 4 ignored；DX_SYSTEM_LANG=en 全量 39/1,458/0/4；verify-version 3.2.0 / vc80 / 24 literals。首轮 gates 的 xtask-check 因 rust\\target\\xtask-tmp 低完整性目录导致 dx-update 安装测试挂起（ENV-1 环境限制，非产品缺陷；最终轮未重跑 xtask check，如实记录）。
- 冻结产物（build/ARTIFACTS.txt）：exe 5,450,240 B d8b829f3…（15:32:25，fmt 后两次构建同哈希）；APK 157,987 B 37064405…（vc80/3.2.0）；Setup 28,322,162 B 74f1c6d5…（16:45:36 冻结，内嵌 16:41 README）；3.0.9 测试构建 5,450,240 B 7f36b6db…。
- 探针（最终 exe d8b829f3）：probe_ui_actions_final.py 19/19（自动检查/手动检查/光标报告 15 光标 47 条目/USB 缺包提示+打开页面/测速/优雅退出；首轮 17/19 因既有 Edge 窗口 OBS-8）；probe_linkspeed_final.py 8/8（505.4 Mbps → 建议上限 379，单条自动下调日志，settings bitrate=379）。
- 全量真机镜像 e2e（15:49:12–15:55:35，最终 exe）：163/163（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22）。
- 真实更新链（16:19:44–16:21:40）：3.0.9 测试构建 → 已发布 3.1.0，27/28（唯一 FAIL 为已发布 3.1.0 旧构建无自动检查日志，预期 N/A）；下载 28,168,109 B Setup → SHA-256 校验 → apply_update.ps1 → 1 次 UAC → 静默安装 → 重启 3.1.0（a3d1daaf…）→ 清理安装包与脚本；settings 保留。3.2.0 发布后补测 3.0.9→3.2.0。
- 稳定性：按用户要求缩短验证，未重跑 40 分钟（沿用阶段 13 的 1,260 s/2,400 s 提前结束记录，见 stability/README.md）。
- 复核：verifier-report.md 带条件 PASS（BLOCKER 0、MAJOR 0；原 MAJOR-1 归 ENV-1；MINOR-1 linkspeed 日志级别 info vs 旧 ok/err 文案一致；MINOR-2 3.2.0 发布后补测与归档边界；OBS-1..8 + NIT-1）。独立复跑 dx-update+dx-app 256 passed / 0 failed / 4 ignored。
- 发布：发布前快照；release commit/tag/URL、6 资产 SHA256 与 CI 结论发布后回填 docs 报告 §5.2、release/release-record.md 与开发日志 §80.3，不重写本 ZIP。
'''.format(n=total_files, b=format(total_bytes, ','), gm=groups_md)
    summary_bytes = summary.encode('utf-8')
    idx_bytes = idx_text.encode('utf-8')
    inv_bytes = inv_text.encode('utf-8')

    with open(os.path.join(ROOT, EV, 'INVENTORY.txt'), 'wb') as f:
        f.write(inv_bytes)
    with open(os.path.join(ROOT, EV, 'EVIDENCE-INDEX.md'), 'wb') as f:
        f.write(idx_bytes)
    with open(os.path.join(ROOT, EV, 'SUMMARY.md'), 'wb') as f:
        f.write(summary_bytes)

    all_entries = list(entries)
    for name, data in (('SUMMARY.md', summary_bytes), ('EVIDENCE-INDEX.md', idx_bytes), ('INVENTORY.txt', inv_bytes)):
        all_entries.append({'rel': EV + '/' + name, 'size': len(data), 'sha': sha256_bytes(data), 'data': data})
    all_entries.sort(key=lambda e: e['rel'])

    manifest_lines = ['%s  %10d  %s' % (e['sha'], e['size'], e['rel']) for e in all_entries]
    manifest = ('\n'.join(manifest_lines) + '\n').encode('utf-8')

    if not no_zip:
        zpath = os.path.join(ROOT, ZIP_OUT)
        os.makedirs(os.path.dirname(zpath), exist_ok=True)
        with zipfile.ZipFile(zpath, 'w', compression=zipfile.ZIP_DEFLATED) as z:
            for e in all_entries:
                zi = zipfile.ZipInfo(e['rel'], date_time=FIXED)
                zi.compress_type = zipfile.ZIP_DEFLATED
                zi.create_system = 0
                zi.external_attr = (0o100644 << 16)
                z.writestr(zi, e['data'], compress_type=zipfile.ZIP_DEFLATED)
            zi = zipfile.ZipInfo('MANIFEST.sha256', date_time=FIXED)
            zi.compress_type = zipfile.ZIP_DEFLATED
            zi.create_system = 0
            zi.external_attr = (0o100644 << 16)
            z.writestr(zi, manifest, compress_type=zipfile.ZIP_DEFLATED)
        zsize = os.path.getsize(zpath)
        zsha = sha256_file(zpath)
        print('ZIP %s entries=%d size=%d sha256=%s' % (ZIP_OUT, len(all_entries) + 1, zsize, zsha))

    print('payload files=%d bytes=%d; manifest entries=%d' % (total_files, total_bytes, len(all_entries)))
    for g in group_names:
        print('  %-24s files=%3d bytes=%d' % (g, len(groups[g]), sum(e['size'] for e in groups[g])))

if __name__ == '__main__':
    main()
