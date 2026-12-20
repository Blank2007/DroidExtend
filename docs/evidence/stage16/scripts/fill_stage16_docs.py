# -*- coding: utf-8 -*-
import hashlib, os, sys

ROOT = r"D:\dsh projects\droid-extend"
def P(*a): return os.path.join(ROOT, *a)
def rd(p): return open(p, "r", encoding="utf-8").read()
def wr(p, t): open(p, "w", encoding="utf-8", newline="\n").write(t)
def sha(p): return hashlib.sha256(open(p, "rb").read()).hexdigest()

SETUP_SIZE = "28,338,063"
SETUP_SHA = "0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697"

E2E_ZH_SHORT = "163/163（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；minor1 首轮 18/22 因用户真实开机自启计划任务 \DroidExtend 干扰，经 admin_service 备份并临时移除任务后重跑 22/22 并恢复任务；exe 50723fe4… + APK vc82）"
E2E_EN_SHORT = "163/163 (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; the first minor1 run scored 18/22 because of the user's real autostart scheduled task \DroidExtend, which was backed up and temporarily removed via admin_service before rerunning to 22/22 and restoring the task; exe 50723fe4… + APK vc82)"
UPG_ZH_SHORT = "通过 20/20（最终 Setup 28,338,063 B 0b337d7b… 经 admin_service 以 /SILENT /NORESTART 覆盖 D:\DroidExtend，3.2.1→3.2.2，Setup rc=0 2.70 s；注册表、快捷方式 gui、图标资源、APK 与无新目录均核对通过）"
UPG_EN_SHORT = "passed 20/20 (final Setup 28,338,063 B 0b337d7b… installed via admin_service with /SILENT /NORESTART over D:\DroidExtend, 3.2.1→3.2.2, Setup rc=0 in 2.70 s; registry, shortcut argument gui, icon resource, APK and no new directory all verified)"
VER_ZH = "带条件 PASS（BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8 / NIT 0；报告 docs/evidence/stage16/verifier-report.md）"
VER_EN = "conditional PASS (BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8 / NIT 0; report docs/evidence/stage16/verifier-report.md)"

E2E_ZH_LONG = "**163/163**（mirror60 47/47、mirror30 24/24、mirror120 24/24、auto 26/26、ui 20/20、minor1 22/22；2026-12-21 01:58:48–02:04:54，随后 minor1 重跑 02:08:57–02:09:20；exe \`50723fe4…\` + APK vc82；minor1 首轮 18/22 系用户真实开机自启计划任务 \`\\DroidExtend\` 干扰，经 admin_service 备份并临时移除任务后重跑 22/22，随后恢复任务；合并 summary.json 为 163/163；证据 evidence/real-full/、e2e-final.log、e2e-minor1-rerun.log）"
E2E_EN_LONG = "**163/163** (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-21 01:58:48–02:04:54, then minor1 rerun 02:08:57–02:09:20; exe \`50723fe4…\` + APK vc82; the first minor1 run scored 18/22 because of the user's real autostart scheduled task \`\\DroidExtend\`, which was backed up and temporarily removed via admin_service before rerunning to 22/22 and restoring the task; merged summary.json reports 163/163; evidence in evidence/real-full/, e2e-final.log and e2e-minor1-rerun.log)"
UPG_ZH_LONG = "通过 20/20（最终 Setup 28,338,063 B \`0b337d7b…\` 经 admin_service 以 /SILENT /NORESTART 覆盖 D:\DroidExtend：3.2.1→3.2.2，Setup rc=0 用时 2.70 s；注册表 DisplayVersion 3.2.2、InstallLocation/App Path 仍 D:\DroidExtend、无新目录、桌面快捷方式参数 gui、exe 图标资源 1 组、安装的 APK 4f679f7b…、3.2.2 非提权启动 0.20 s 出窗、1.78 s 干净退出；证据 docs/evidence/stage16/upgrade/）"
UPG_EN_LONG = "passed 20/20 (final Setup 28,338,063 B \`0b337d7b…\` installed via admin_service with /SILENT /NORESTART over D:\DroidExtend: 3.2.1→3.2.2, Setup rc=0 in 2.70 s; registry DisplayVersion 3.2.2, InstallLocation/App Path still D:\DroidExtend, no new directory, desktop shortcut argument gui, exe icon resource group count 1, installed APK 4f679f7b…, non-elevated 3.2.2 launch window in 0.20 s and clean exit in 1.78 s; evidence docs/evidence/stage16/upgrade/)"
VER_ZH_LONG = "独立 verifier 复核结论：带条件 PASS（BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8 / NIT 0；详见 \`docs/evidence/stage16/verifier-report.md\`）。"
VER_EN_LONG = "Independent verifier verdict: conditional PASS (BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8 / NIT 0; see \`docs/evidence/stage16/verifier-report.md\`)."

errs = []

def rep(p, pairs):
    t = rd(p)
    for a, b in pairs:
        if a not in t:
            errs.append((os.path.basename(p), "missing", a[:70]))
        t = t.replace(a, b)
    wr(p, t)

def lines_map(p, rules):
    raw = rd(p).split("\n")
    for ln, (must, new) in rules.items():
        i = ln - 1
        if i >= len(raw) or must not in raw[i]:
            errs.append((os.path.basename(p), "line%d mismatch" % ln, raw[i][:80] if i < len(raw) else "<eof>"))
            continue
        raw[i] = new
    wr(p, "\n".join(raw))

# 1. notes (line based for zh/en)
notes = P("dist", "notes-3.2.2.release.md")
rules = {}
for ln in (25, 91):
    rules[ln] = ("DroidExtend-Setup-3.2.2.exe", "| \`DroidExtend-Setup-3.2.2.exe\` | 28,338,063 | \`0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697\` | " + ("Windows 安装程序（推荐；Inno Setup；安装后为 \`DroidExtend.exe\`；安装本身仍会弹一次 UAC） |" if ln == 25 else "Windows installer (recommended; Inno Setup; installs \`DroidExtend.exe\`; installation itself shows one UAC prompt) |"))
rules[46] = ("{{E2E_FINAL}}", "- **全量镜像 e2e**（exe \`50723fe4…\` + APK vc82）：" + E2E_ZH_SHORT + "。")
rules[47] = ("{{UPGRADE_TEST}}", "- **安装器 3.2.1→3.2.2 静默升级真机检查**：" + UPG_ZH_SHORT + "。")
rules[48] = ("{{VERIFIER}}", "- **verifier**：" + VER_ZH + "。")
rules[112] = ("{{E2E_FINAL}}", "- **Full mirror e2e** (exe \`50723fe4…\` + APK vc82): " + E2E_EN_SHORT + ".")
rules[113] = ("{{UPGRADE_TEST}}", "- **Installer 3.2.1→3.2.2 silent upgrade real-device check**: " + UPG_EN_SHORT + ".")
rules[114] = ("{{VERIFIER}}", "- **Verifier**: " + VER_EN + ".")
lines_map(notes, rules)
notes_t = rd(notes)
if "{{" in notes_t:
    errs.append(("notes", "leftover", [l for l in notes_t.split("\n") if "{{" in l]))
notes_size = os.path.getsize(notes); notes_sha = sha(notes)
NOTES_SIZE = "{:,}".format(notes_size)

# 2. ADR / devlog / changelog
rep(P("docs", "ADR.md"), [
    ("{{E2E_FINAL}}", E2E_ZH_SHORT), ("{{UPGRADE_TEST}}", UPG_ZH_SHORT), ("{{VERIFIER}}", VER_ZH),
    ("{{SETUP_SIZE}}", SETUP_SIZE), ("{{SETUP_HASH}}", SETUP_SHA),
    ("{{BACKFILL}}", "待发布后回填（见 §5.2）"),
])
rep(P("docs", "ADR.en.md"), [
    ("{{E2E_FINAL}}", E2E_EN_SHORT), ("{{UPGRADE_TEST}}", UPG_EN_SHORT), ("{{VERIFIER}}", VER_EN),
    ("{{SETUP_SIZE}}", SETUP_SIZE), ("{{SETUP_HASH}}", SETUP_SHA),
    ("{{BACKFILL}}", "to be backfilled after release (see section 5.2)"),
])
rep(P("开发日志.md"), [
    ("{{E2E_FINAL}}", E2E_ZH_SHORT), ("{{UPGRADE_TEST}}", UPG_ZH_SHORT), ("{{VERIFIER}}", VER_ZH),
    ("{{SETUP_SIZE}}", SETUP_SIZE), ("{{SETUP_HASH}}", SETUP_SHA),
    ("{{BACKFILL}}", "待发布后回填（见 §5.2）"),
])
rep(P("CHANGELOG.en.md"), [
    ("{{E2E_FINAL}}", E2E_EN_SHORT), ("{{UPGRADE_TEST}}", UPG_EN_SHORT), ("{{VERIFIER}}", VER_EN),
    ("{{SETUP_SIZE}}", SETUP_SIZE), ("{{SETUP_HASH}}", SETUP_SHA),
    ("{{BACKFILL}}", "to be backfilled after release (see section 5.2)"),
])

# 3. Chinese report
zh = P("docs", "阶段16-修复跨重启后虚拟屏无法启用与错误信息.md")
rules = {
 11: ("验收状态", "> - 验收状态：**条件 PASS（发布后回填）**——用户 3.2.1 日志反馈的「驱动操作没有成功：Microsoft PnP 工具」「准备拓展屏失败: vdd: 设备节点存在，但屏幕未激活」已修复；最终门禁 通过（fmt / clippy / tests / verify-version / EN 全绿；39 suites / 1473 passed / 0 failed / 4 ignored）、提权扩展屏真机探针 **21/21**（同一次开机内 pnputil 成功，\`fallback_used=False\`；跨重启 1167 另行真机验证 + 单测覆盖回退）、全量镜像 e2e " + E2E_ZH_SHORT + "、安装器 3.2.1→3.2.2 真机升级 " + UPG_ZH_SHORT + "、独立 verifier " + VER_ZH + "；3.2.2 待发布（发布事实见 §5.2）。"),
 14: ("证据索引", "> - 证据索引：[docs/evidence/stage16/EVIDENCE-INDEX.md](evidence/stage16/EVIDENCE-INDEX.md)；归档包 \`dist/Stage16-Evidence-and-Release.zip\`（哈希与发布事实见 §5.2）"),
 42: ("| 10 |", "| 10 | 版本与产物：3.2.2 / versionCode 82 / \`APP_DATE=2026-12-21\`；exe、APK、Setup 冻结 | 完成（exe、APK、Setup 均已冻结；Setup 28,338,063 B / \`0b337d7b…\`） | §3.5、§4.2、§7.3 |"),
 51: ("| 19 |", "| 19 | 发布 3.2.2（6 资产、正式版）与 CI | 待发布（发布事实见 §5.2） | §5.2 |"),
 52: ("| 20 |", "| 20 | 发布后回填（§5.2、报告与 ZIP 哈希） | 待发布后回填（见 §5.2） | §5.2 |"),
 56: ("- **产品**", "- **产品**：\`dist/dx-app-3.2.2.exe\`（5,573,632 B，SHA-256 \`50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649\`；已复制 \`stage\\DroidExtend.exe\`、\`stage16\\DroidExtend.exe\`）、\`dist/DroidExtend.apk\`（157,987 B，versionCode 82 / 3.2.2，Android 侧仅版本号变化；已 \`adb install -r\` 到手机 \`d1de99c4\`，\`dumpsys\` 确认 82/3.2.2）、\`dist/DroidExtend-Setup-3.2.2.exe\`（28,338,063 B，SHA-256 \`0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697\`，已冻结，内嵌定稿 README）。"),
 59: ("- **文档**", "- **文档**：本报告中英两份、\`dist/notes-3.2.2.release.md\`（" + NOTES_SIZE + " B，SHA-256 \`" + notes_sha + "\`）、ADR-018（中英）、开发日志与 CHANGELOG §82、README / README.en（及 \`rust/README.md\` / \`rust/README.en.md\`）、应用内 changelog 与 manual（中英）。"),
 60: ("- **证据**", "- **证据**：\`docs/evidence/stage16/\`（索引见 §7.1）与 \`dist/Stage16-Evidence-and-Release.zip\`（哈希见 §5.2）。"),
 151: ("| \`dist/DroidExtend-Setup-3.2.2.exe\`", "| \`dist/DroidExtend-Setup-3.2.2.exe\` | 28,338,063 | \`0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697\` | 已冻结（2026-12-21 02:17:28，内嵌定稿 README；冻结后不可重建） |"),
 153: ("| \`dist/Stage16-AcceptanceReport", "| \`dist/Stage16-AcceptanceReport-zh.md\` / \`-en.md\` | — | 发布后回填（见 §5.2） | 本报告发布快照 |"),
 154: ("| \`dist/Stage16-Evidence", "| \`dist/Stage16-Evidence-and-Release.zip\` | — | 见 §5.2 | 证据归档 |"),
 167: ("**{{E2E_FINAL}}**", E2E_ZH_LONG + "。"),
 173: ("- **结果**", "- **结果**：" + UPG_ZH_LONG + "。"),
 181: ("{{VERIFIER}}", VER_ZH_LONG),
 195: ("- **发布事实**", "- **发布事实**：待发布后回填（见下）。"),
 196: ("- **回填记录**", "- **回填记录**：待发布后回填（见下）。"),
 197: ("- **说明**", "- **说明**：本节、报告顶部状态与 §1.2、\`docs/evidence/stage16/release/\`（发布记录、GitHub API 快照与 CI 日志，发布后新增，不在 ZIP/MANIFEST 内）、README / README.en、ADR-018（中英）、开发日志 / CHANGELOG §82.3 在发布后回填；已发布的 \`dist/Stage16-*\` 快照与 \`dist/Stage16-Evidence-and-Release.zip\` 不改写。报告快照与 ZIP 的最终大小与 SHA-256 在发布后记录于本节。"),
 221: ("- **Setup 与升级真机待完成**", "- **Setup 与升级真机**：\`dist/DroidExtend-Setup-3.2.2.exe\` 已冻结（28,338,063 B，\`0b337d7b…\`）；3.2.1→3.2.2 静默升级真机通过 20/20（§4.5）。"),
 222: ("- **e2e 与 verifier 待回填**", "- **e2e 与 verifier**：全量镜像 e2e 163/163（§4.4），独立 verifier 带条件 PASS（§4.7）。"),
 243: ("| \`build/\`", "| \`build/\` | \`build_exe.log\`、\`build_apk.log\`、\`build_setup.log\` 与 \`verify-version\` 日志、产物哈希 |"),
 248: ("| \`upgrade/\`", "| \`upgrade/\` | 3.2.1→3.2.2 静默升级真机证据（20/20；\`result.json\`、\`probe.log\`、\`probe-upgrade.log\`） |"),
 282: ("5. 发布：", "5. 发布：3.2.2 正式版待发布（6 资产：Setup、\`DroidExtend.apk\`、\`dx-app-3.2.2.exe\`、\`Stage16-AcceptanceReport-zh.md\`、\`Stage16-AcceptanceReport-en.md\`、\`Stage16-Evidence-and-Release.zip\`），发布事实见 §5.2；发布后仅回填 docs，\`dist/\` 快照与 ZIP 不改写。"),
 283: ("6. 后续候选", "6. 后续候选：在需要时补跑 40 分钟稳定性；跨重启 1167 场景的自动化集成测试；代码签名与更新回执（ADR-008）；CLI 子命令日志统一（阶段 13 MINOR-1）；阶段 15 verifier 的 MINOR 项（\`SelectDirReuse\` 文案、\`UsePreviousTasks=no\` 副作用）；阶段 16 verifier 的 MINOR-1（产品自带回退脚本成功路径真机未触发，由单测/集成测试覆盖）。"),
}
lines_map(zh, rules)
rep(zh, [("{{SETUP_SIZE}}", SETUP_SIZE), ("{{SETUP_HASH}}", SETUP_SHA), ("{{E2E_FINAL}}", E2E_ZH_SHORT),
         ("{{UPGRADE_TEST}}", UPG_ZH_SHORT), ("{{VERIFIER}}", VER_ZH), ("{{NOTES_SIZE}}", NOTES_SIZE),
         ("{{NOTES_HASH}}", notes_sha), ("{{ZIP_HASH}}", "见 §5.2"), ("{{REPORT_HASHES}}", "发布后回填（见 §5.2）"),
         ("{{RELEASE_FACTS}}", "待发布后回填（见 §5.2）"), ("{{BACKFILL}}", "待发布后回填（见 §5.2）")])

# 4. English report
en = P("docs", "STAGE16_FIX_CROSS_REBOOT_VDD_ENABLE_AND_ERRORS.en.md")
rules = {
 11: ("Verdict:", "> - Verdict: **conditional PASS (release pending; post-release facts to be backfilled)** — the user's 3.2.1 log reports 「驱动操作没有成功：Microsoft PnP 工具」 (driver operation failed: Microsoft PnP Tool) and 「准备拓展屏失败: vdd: 设备节点存在，但屏幕未激活」 (failed to prepare the extended screen: vdd: device node exists, but the screen is not active) are fixed; final gates passed (fmt / clippy / tests / verify-version / EN all green; 39 suites / 1473 passed / 0 failed / 4 ignored), elevated extended-screen real-device probe **21/21** (pnputil succeeded within the same boot, \`fallback_used=False\`; the cross-reboot 1167 case was separately verified on real hardware and fallback is covered by unit tests), full mirror e2e " + E2E_EN_SHORT + ", real-device installer upgrade 3.2.1→3.2.2 " + UPG_EN_SHORT + ", independent verifier " + VER_EN + "; 3.2.2 is pending release (release facts in §5.2)."),
 14: ("Evidence index", "> - Evidence index: [docs/evidence/stage16/EVIDENCE-INDEX.md](evidence/stage16/EVIDENCE-INDEX.md); archive \`dist/Stage16-Evidence-and-Release.zip\` (hash and release facts in §5.2)"),
 42: ("| 10 |", "| 10 | Version and artifacts: 3.2.2 / versionCode 82 / \`APP_DATE=2026-12-21\`; exe, APK and Setup frozen | Done (exe, APK and Setup all frozen; Setup 28,338,063 B / \`0b337d7b…\`) | §3.5, §4.2, §7.3 |"),
 51: ("| 19 |", "| 19 | Publish 3.2.2 (6 assets, stable) and CI | Pending release (see §5.2) | §5.2 |"),
 52: ("| 20 |", "| 20 | Post-release backfill (§5.2, report and ZIP hashes) | To be backfilled after release (see §5.2) | §5.2 |"),
 56: ("- **Product**", "- **Product**: \`dist/dx-app-3.2.2.exe\` (5,573,632 B, SHA-256 \`50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649\`; copied to \`stage\\DroidExtend.exe\` and \`stage16\\DroidExtend.exe\`), \`dist/DroidExtend.apk\` (157,987 B, versionCode 82 / 3.2.2; only the version number changed on Android; \`adb install -r\` on device \`d1de99c4\` done, \`dumpsys\` confirms 82/3.2.2), \`dist/DroidExtend-Setup-3.2.2.exe\` (28,338,063 B, SHA-256 \`0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697\`, frozen with the final README embedded)."),
 59: ("- **Documentation**", "- **Documentation**: this report in Chinese and English, \`dist/notes-3.2.2.release.md\` (" + NOTES_SIZE + " B, SHA-256 \`" + notes_sha + "\`), ADR-018 (zh/en), devlog and CHANGELOG §82, README / README.en (and \`rust/README.md\` / \`rust/README.en.md\`), in-app changelog and manual (zh/en)."),
 60: ("- **Evidence**", "- **Evidence**: \`docs/evidence/stage16/\` (index in §7.1) and \`dist/Stage16-Evidence-and-Release.zip\` (hash in §5.2)."),
 151: ("| \`dist/DroidExtend-Setup-3.2.2.exe\`", "| \`dist/DroidExtend-Setup-3.2.2.exe\` | 28,338,063 | \`0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697\` | Frozen (2026-12-21 02:17:28, embedding the final README; must not be rebuilt once frozen) |"),
 153: ("| \`dist/Stage16-AcceptanceReport", "| \`dist/Stage16-AcceptanceReport-zh.md\` / \`-en.md\` | — | Backfilled after release (see §5.2) | Release snapshots of this report |"),
 154: ("| \`dist/Stage16-Evidence", "| \`dist/Stage16-Evidence-and-Release.zip\` | — | See §5.2 | Evidence archive |"),
 167: ("**{{E2E_FINAL}}**", E2E_EN_LONG + "."),
 173: ("- **Result**", "- **Result**: " + UPG_EN_LONG + "."),
 181: ("{{VERIFIER}}", VER_EN_LONG),
 195: ("- **Release facts**", "- **Release facts**: To be backfilled after publication (see below)."),
 196: ("- **Backfill record**", "- **Backfill record**: To be backfilled after publication (see below)."),
 197: ("- **Note**", "- **Note**: this section, the report header status and §1.2, \`docs/evidence/stage16/release/\` (release record, GitHub API snapshots and CI logs, added after publication and not inside the ZIP/MANIFEST), README / README.en, ADR-018 (zh/en) and devlog / CHANGELOG §82.3 are backfilled after publication; the published \`dist/Stage16-*\` snapshots and \`dist/Stage16-Evidence-and-Release.zip\` are not rewritten. Final sizes and SHA-256 of the report snapshots and the ZIP are recorded in this section after publication."),
 221: ("- **Setup and real upgrade pending**", "- **Setup and real upgrade**: \`dist/DroidExtend-Setup-3.2.2.exe\` is frozen (28,338,063 B, \`0b337d7b…\`); the 3.2.1→3.2.2 silent real-device upgrade passed 20/20 (§4.5)."),
 222: ("- **e2e and verifier pending backfill**", "- **e2e and verifier**: full mirror e2e 163/163 (§4.4), independent verifier conditional PASS (§4.7)."),
 243: ("| \`build/\`", "| \`build/\` | \`build_exe.log\`, \`build_apk.log\`, \`build_setup.log\`, \`verify-version\` log and artifact hashes |"),
 248: ("| \`upgrade/\`", "| \`upgrade/\` | 3.2.1→3.2.2 silent real-device upgrade evidence (20/20; \`result.json\`, \`probe.log\`, \`probe-upgrade.log\`) |"),
 282: ("5. Release:", "5. Release: 3.2.2 stable is pending release (6 assets: Setup, \`DroidExtend.apk\`, \`dx-app-3.2.2.exe\`, \`Stage16-AcceptanceReport-zh.md\`, \`Stage16-AcceptanceReport-en.md\`, \`Stage16-Evidence-and-Release.zip\`), release facts in §5.2; after publication only docs are backfilled, \`dist/\` snapshots and the ZIP are not rewritten."),
 283: ("6. Follow-up candidates", "6. Follow-up candidates: a 40-minute stability rerun when needed; an automated integration test for the cross-reboot 1167 case; code signing and update receipts (ADR-008); CLI subcommand logging unification (stage 13 MINOR-1); Stage 15 verifier MINOR items (\`SelectDirReuse\` text, \`UsePreviousTasks=no\` side effect); Stage 16 verifier MINOR-1 (the successful path of the product's bundled fallback script was not triggered on real hardware and is covered by unit/integration tests)."),
}
lines_map(en, rules)
rep(en, [("{{SETUP_SIZE}}", SETUP_SIZE), ("{{SETUP_HASH}}", SETUP_SHA), ("{{E2E_FINAL}}", E2E_EN_SHORT),
         ("{{UPGRADE_TEST}}", UPG_EN_SHORT), ("{{VERIFIER}}", VER_EN), ("{{NOTES_SIZE}}", NOTES_SIZE),
         ("{{NOTES_HASH}}", notes_sha), ("{{ZIP_HASH}}", "see section 5.2"), ("{{REPORT_HASHES}}", "backfilled after release (see section 5.2)"),
         ("{{RELEASE_FACTS}}", "to be backfilled after release (see section 5.2)"), ("{{BACKFILL}}", "to be backfilled after release (see section 5.2)")])

# 5. leftovers check
for f in ["docs/ADR.md", "docs/ADR.en.md", "开发日志.md", "CHANGELOG.en.md", "dist/notes-3.2.2.release.md",
          "docs/阶段16-修复跨重启后虚拟屏无法启用与错误信息.md", "docs/STAGE16_FIX_CROSS_REBOOT_VDD_ENABLE_AND_ERRORS.en.md",
          "README.md", "README.en.md", "rust/README.md", "rust/README.en.md"]:
    t = rd(P(*f.split("/")))
    if "{{" in t:
        errs.append((f, "LEFTOVER", [l[:110] for l in t.split("\n") if "{{" in l]))

print("NOTES_SIZE=%d NOTES_SHA=%s" % (notes_size, notes_sha))
if errs:
    print("MISSES/ERRORS:")
    for e in errs: print(" ", e)
else:
    print("ALL_OK")
