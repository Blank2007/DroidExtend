//! Tests for the APK module: ZIP and binary XML parsing, version decisions,
//! adb command construction, install hints and the `prepare_apk` flow.

use std::path::Path;
use std::time::Duration;

use dx_core::DxError;

use super::test_support::{
    attr, crc32, deflate, manifest_zip, manifest_zip_deflated, simple_manifest, start_tag_chunk,
    test_adb, AxmlBuilder, TempApk, TempDir, ZipBuilder, ZipEntry, ZipOverrides, MANIFEST_NAME,
    NO_INDEX, TYPE_INT_DEC, TYPE_INT_HEX, TYPE_STRING,
};
use super::{
    axml, decide_apk_action, install_apk, install_hint, parse_installed_version, prepare_apk,
    read_apk_version, try_read_apk_version, uninstall_app, ApkDecision, ApkOutcome, ApkPolicy,
    ApkPrepReport, ApkVersion, InstallResult, PromptOutcome, UpdateOffer, UpdatePrompt,
};
use crate::messages::{
    adb_no_answer, apk_install_failed, cancelled, prepare_cancelled, CollectingSink, DeviceEvent,
    DeviceFailure, Language, LocalizedMessage,
};
use crate::transport::{CancelToken, FakeReply, FakeTransport};
use crate::DEFAULT_PACKAGE;

// Frozen hint wording (mirrors messages.rs; kept literal so wording changes fail here first).
const PURE_ZH: &str = "华为/鸿蒙的「纯净模式」拦下了安装：到 设置 → 系统和更新 → 纯净模式 里关掉（或允许本次安装），再试一次。";
const PURE_EN: &str = "Huawei/HarmonyOS 'Pure mode' blocked the install.  Turn it off under Settings -> System and updates -> Pure mode (or allow this one install) and try again.";
const RESTRICTED_ZH: &str =
    "手机上的安装限制（纯净模式 / 家长控制 / 应用锁）拦下了安装，先解除限制再试。";
const RESTRICTED_EN: &str = "An install restriction on the phone (Pure mode, parental controls, app lock) blocked it -- lift the restriction and try again.";
const STORAGE_ZH: &str = "手机存储空间不够，清出几百 MB 再试。";
const STORAGE_EN: &str = "The phone is out of storage -- free a few hundred MB and try again.";

fn ver(code: Option<u32>, name: Option<&str>) -> ApkVersion {
    ApkVersion {
        code,
        name: name.map(str::to_string),
    }
}

fn axml_v67() -> Vec<u8> {
    simple_manifest(true, Some((67, TYPE_INT_DEC)), Some("3.0.0-beta.2"))
}

fn axml_v68() -> Vec<u8> {
    simple_manifest(true, Some((68, TYPE_INT_DEC)), Some("3.1.0"))
}

fn read_ok(bytes: &[u8]) -> ApkVersion {
    let apk = TempApk::new(bytes);
    try_read_apk_version(apk.path()).expect("APK should parse")
}

fn read_err(bytes: &[u8]) -> DxError {
    let apk = TempApk::new(bytes);
    try_read_apk_version(apk.path()).expect_err("APK should be rejected")
}

fn assert_corrupt_zip(bytes: &[u8], needle: &str) {
    let error = read_err(bytes);
    match &error {
        DxError::Other(message) => {
            assert!(
                message.starts_with("APK zip: "),
                "expected a corrupt APK zip error, got {message:?}"
            );
            assert!(
                message.contains(needle),
                "message {message:?} should contain {needle:?}"
            );
        }
        other => panic!("expected DxError::Other, got {other:?}"),
    }
}

fn assert_zip_too_large(bytes: &[u8], needle: &str) {
    let error = read_err(bytes);
    match &error {
        DxError::Other(message) => {
            assert!(
                message.starts_with("APK too large: "),
                "expected an oversized APK error, got {message:?}"
            );
            assert!(
                message.contains(needle),
                "message {message:?} should contain {needle:?}"
            );
        }
        other => panic!("expected DxError::Other, got {other:?}"),
    }
}

fn assert_unsupported(bytes: &[u8], needle: &str) {
    let error = read_err(bytes);
    match &error {
        DxError::Unsupported(reason) => {
            assert!(
                reason.contains(needle),
                "reason {reason:?} should contain {needle:?}"
            );
        }
        other => panic!("expected DxError::Unsupported, got {other:?}"),
    }
}

fn parse_ok(data: &[u8]) -> (Option<u32>, Option<String>) {
    match axml::parse_manifest(data) {
        Ok(parsed) => parsed,
        Err(error) => panic!("manifest should parse: {error}"),
    }
}

fn parse_err(data: &[u8]) -> String {
    match axml::parse_manifest(data) {
        Ok(parsed) => panic!("manifest should fail: {parsed:?}"),
        Err(error) => error.to_string(),
    }
}

fn out(code: Option<i32>, text: &str) -> FakeReply {
    FakeReply::Output {
        code,
        text: text.to_string(),
    }
}

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}

fn install_args(serial: &str, apk: &Path, reinstall: bool) -> Vec<String> {
    let mut args = s(&["-s", serial, "install"]);
    if reinstall {
        args.push("-r".to_string());
    }
    args.push(apk.to_string_lossy().into_owned());
    args
}

fn timeouts(fake: &FakeTransport) -> Vec<Duration> {
    fake.calls().iter().map(|call| call.timeout).collect()
}

struct FakePrompt {
    outcome: PromptOutcome,
    offers: Vec<UpdateOffer>,
}

impl FakePrompt {
    fn new(outcome: PromptOutcome) -> Self {
        Self {
            outcome,
            offers: Vec::new(),
        }
    }
}

impl UpdatePrompt for FakePrompt {
    fn confirm(&mut self, offer: &UpdateOffer) -> PromptOutcome {
        self.offers.push(offer.clone());
        self.outcome
    }
}

fn expect_report(result: Result<ApkPrepReport, DeviceFailure>) -> ApkPrepReport {
    match result {
        Ok(report) => report,
        Err(failure) => panic!("expected Ok, got {failure:?}"),
    }
}

fn expect_failure(result: Result<ApkPrepReport, DeviceFailure>) -> DeviceFailure {
    match result {
        Ok(report) => panic!("expected Err, got {report:?}"),
        Err(failure) => failure,
    }
}

fn policy(apk_path: Option<&Path>, reinstall: bool, approve_on_timeout: bool) -> ApkPolicy {
    ApkPolicy {
        apk_path: apk_path.map(Path::to_path_buf),
        reinstall,
        approve_on_timeout,
        ..ApkPolicy::default()
    }
}

fn run_prepare(
    replies: Vec<FakeReply>,
    root: &Path,
    policy: ApkPolicy,
    prompt: &mut FakePrompt,
) -> (
    Result<ApkPrepReport, DeviceFailure>,
    Vec<DeviceEvent>,
    FakeTransport,
) {
    let (adb, fake) = test_adb(replies, root);
    let sink = CollectingSink::new();
    let cancel = CancelToken::new();
    let result = prepare_apk(&adb, "s1", &policy, prompt, &sink, &cancel);
    (result, sink.events(), fake)
}

fn installed_present_replies() -> Vec<FakeReply> {
    vec![
        out(Some(0), "package:/data/app/com.droidextend/base.apk\n"),
        out(
            Some(0),
            "versionCode=67 minSdk=26\nversionName=3.0.0-beta.2\n",
        ),
    ]
}

fn older_event() -> DeviceEvent {
    DeviceEvent::ApkOlder {
        installed_code: 67,
        installed_name: Some("3.0.0-beta.2".to_string()),
        local_code: 68,
        local_name: Some("3.1.0".to_string()),
    }
}

fn installing_event(version: &str) -> DeviceEvent {
    DeviceEvent::ApkInstalling {
        version: version.to_string(),
        reinstall: false,
    }
}

fn offer() -> UpdateOffer {
    UpdateOffer {
        installed_code: 67,
        installed_name: Some("3.0.0-beta.2".to_string()),
        local_code: 68,
        local_name: Some("3.1.0".to_string()),
    }
}

// ---------------------------------------------------------------------------
// CRC32 and binary XML parsing
// ---------------------------------------------------------------------------

#[test]
fn crc32_matches_known_vectors() {
    assert_eq!(crc32(b""), 0);
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b"a"), 0xE8B7_BE43);
    assert_eq!(
        crc32(b"The quick brown fox jumps over the lazy dog"),
        0x414F_A339
    );
}

#[test]
fn axml_reads_version_code_and_name_in_both_encodings() {
    let utf8 = simple_manifest(true, Some((67, TYPE_INT_DEC)), Some("3.0.0-beta.2"));
    assert_eq!(
        parse_ok(&utf8),
        (Some(67), Some("3.0.0-beta.2".to_string()))
    );
    let utf16 = simple_manifest(false, Some((9, TYPE_INT_HEX)), Some("1.5.1"));
    assert_eq!(parse_ok(&utf16), (Some(9), Some("1.5.1".to_string())));
    let no_attrs = simple_manifest(true, None, None);
    assert_eq!(parse_ok(&no_attrs), (None, None));
}

#[test]
fn axml_accepts_hexadecimal_and_zero_version_codes() {
    let hex = simple_manifest(true, Some((0x0102_0304, TYPE_INT_HEX)), None);
    assert_eq!(parse_ok(&hex), (Some(0x0102_0304), None));
    let zero = simple_manifest(true, Some((0, TYPE_INT_DEC)), None);
    assert_eq!(parse_ok(&zero), (Some(0), None));
}

#[test]
fn axml_version_name_falls_back_to_data_index_when_raw_is_negative() {
    let mut builder = AxmlBuilder::new(true);
    let manifest_index = builder.string("manifest");
    let name_index = builder.string("versionName");
    let value_index = builder.string("1.2.3");
    builder.push_chunk(start_tag_chunk(
        manifest_index,
        &[attr(name_index, -1, TYPE_STRING, value_index)],
    ));
    assert_eq!(
        parse_ok(&builder.build()),
        (None, Some("1.2.3".to_string()))
    );
    let non_string = {
        let mut builder = AxmlBuilder::new(true);
        let manifest_index = builder.string("manifest");
        let name_index = builder.string("versionName");
        builder.push_chunk(start_tag_chunk(
            manifest_index,
            &[attr(name_index, -1, TYPE_INT_DEC, 5)],
        ));
        builder.build()
    };
    assert_eq!(parse_ok(&non_string), (None, None));
}

#[test]
fn axml_version_name_uses_raw_index_when_present() {
    let mut builder = AxmlBuilder::new(true);
    let manifest_index = builder.string("manifest");
    let name_index = builder.string("versionName");
    let raw_index = builder.string("raw-name");
    let data_index = builder.string("data-name");
    builder.push_chunk(start_tag_chunk(
        manifest_index,
        &[attr(name_index, raw_index as i32, TYPE_STRING, data_index)],
    ));
    assert_eq!(
        parse_ok(&builder.build()),
        (None, Some("raw-name".to_string()))
    );
}

#[test]
fn axml_duplicate_and_invalid_attributes_follow_legacy_overrides() {
    let mut builder = AxmlBuilder::new(true);
    let manifest_index = builder.string("manifest");
    let code_index = builder.string("versionCode");
    let name_index = builder.string("versionName");
    let first = builder.string("first");
    let second = builder.string("second");
    builder.push_chunk(start_tag_chunk(
        manifest_index,
        &[
            attr(code_index, -1, TYPE_INT_DEC, 3),
            attr(code_index, -1, TYPE_INT_DEC, 70),
            attr(name_index, first as i32, TYPE_STRING, first),
            attr(name_index, second as i32, TYPE_STRING, second),
        ],
    ));
    assert_eq!(
        parse_ok(&builder.build()),
        (Some(70), Some("second".to_string()))
    );

    // A versionCode with the wrong type clears an earlier read.
    let mut builder = AxmlBuilder::new(true);
    let manifest_index = builder.string("manifest");
    let code_index = builder.string("versionCode");
    let name_index = builder.string("versionName");
    let name_value = builder.string("kept");
    builder.push_chunk(start_tag_chunk(
        manifest_index,
        &[
            attr(code_index, -1, TYPE_INT_DEC, 5),
            attr(code_index, -1, TYPE_STRING, 0),
            attr(name_index, name_value as i32, TYPE_STRING, name_value),
            attr(name_index, -1, TYPE_INT_DEC, 0),
        ],
    ));
    assert_eq!(parse_ok(&builder.build()), (None, Some("kept".to_string())));

    // A raw versionName index outside the pool clears an earlier read.
    let mut builder = AxmlBuilder::new(true);
    let manifest_index = builder.string("manifest");
    let name_index = builder.string("versionName");
    let name_value = builder.string("gone");
    builder.push_chunk(start_tag_chunk(
        manifest_index,
        &[
            attr(name_index, name_value as i32, TYPE_STRING, name_value),
            attr(name_index, 99, TYPE_STRING, name_value),
        ],
    ));
    assert_eq!(parse_ok(&builder.build()), (None, None));
}

#[test]
fn axml_round_trips_long_utf8_and_utf16_strings() {
    let long_utf8 = format!("v{}-版本", "x".repeat(200));
    assert!(long_utf8.len() > 127);
    let manifest = simple_manifest(true, Some((1, TYPE_INT_DEC)), Some(&long_utf8));
    assert_eq!(parse_ok(&manifest), (Some(1), Some(long_utf8)));

    let long_utf16 = "a".repeat(32_769);
    let manifest = simple_manifest(false, Some((2, TYPE_INT_HEX)), Some(&long_utf16));
    assert_eq!(parse_ok(&manifest), (Some(2), Some(long_utf16)));
}

#[test]
fn axml_round_trips_unicode_names_in_both_encodings() {
    let name = "版本🚀-τ";
    for utf8 in [true, false] {
        let manifest = simple_manifest(utf8, Some((3, TYPE_INT_DEC)), Some(name));
        assert_eq!(
            parse_ok(&manifest),
            (Some(3), Some(name.to_string())),
            "utf8={utf8}"
        );
    }
}

#[test]
fn axml_skips_unknown_chunks_and_other_start_tags() {
    let mut builder = AxmlBuilder::new(true);
    let manifest_index = builder.string("manifest");
    let application_index = builder.string("application");
    builder.push_chunk(vec![0x80, 0x01, 8, 0, 12, 0, 0, 0, 1, 2, 3, 4]);
    builder.push_chunk(start_tag_chunk(application_index, &[]));
    let code_index = builder.string("versionCode");
    builder.push_chunk(start_tag_chunk(
        manifest_index,
        &[attr(code_index, -1, TYPE_INT_DEC, 42)],
    ));
    assert_eq!(parse_ok(&builder.build()), (Some(42), None));
}

#[test]
fn axml_rejects_short_and_truncated_documents() {
    assert_eq!(
        parse_err(&[]),
        "binary XML is too short to contain a header"
    );
    assert_eq!(
        parse_err(&[0u8; 7]),
        "binary XML is too short to contain a header"
    );
    let manifest = axml_v67();
    assert_eq!(
        parse_ok(&manifest),
        (Some(67), Some("3.0.0-beta.2".to_string()))
    );
    for len in 0..manifest.len() {
        let error = parse_err(&manifest[..len]);
        assert!(!error.is_empty(), "prefix {len} should fail");
    }
}

#[test]
fn axml_rejects_malformed_structures() {
    // String pool offset table extending past the manifest.
    let mut data = axml_v67();
    data[16..20].copy_from_slice(&0xFFFFu32.to_le_bytes());
    let error = parse_err(&data);
    assert!(
        error.contains("string pool offset table (65535 entries)"),
        "{error}"
    );

    // UTF-16 length pointing past the end of the file.
    let mut data = simple_manifest(false, Some((5, TYPE_INT_DEC)), Some("1.0"));
    data[52..54].copy_from_slice(&0x7FFFu16.to_le_bytes());
    let error = parse_err(&data);
    assert!(
        error.contains("UTF-16 string: string data out of bounds"),
        "{error}"
    );

    // A chunk whose declared size runs past the end of the manifest.
    let mut builder = AxmlBuilder::new(true);
    let _manifest_index = builder.string("manifest");
    builder.push_chunk(vec![0x80, 0x01, 8, 0, 200, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let error = parse_err(&builder.build());
    assert!(
        error.contains("extends past the end of the manifest"),
        "{error}"
    );

    // A chunk smaller than its own header stops the scan.
    let mut builder = AxmlBuilder::new(true);
    let manifest_index = builder.string("manifest");
    builder.push_chunk(vec![0x80, 0x01, 8, 0, 4, 0, 0, 0]);
    builder.push_chunk(start_tag_chunk(manifest_index, &[]));
    assert_eq!(
        parse_err(&builder.build()),
        "<manifest> start tag not found"
    );

    // The <manifest> start tag name pointing at a missing string.
    let manifest = axml_v67();
    let tag_offset = manifest.len() - 76;
    for index in [42u32, NO_INDEX] {
        let mut data = manifest.clone();
        data[tag_offset + 20..tag_offset + 24].copy_from_slice(&index.to_le_bytes());
        assert_eq!(parse_err(&data), "<manifest> start tag not found");
    }

    // An attribute count that reaches past the end of the manifest.
    let mut data = manifest.clone();
    data[tag_offset + 28..tag_offset + 30].copy_from_slice(&3u16.to_le_bytes());
    let error = parse_err(&data);
    assert!(
        error.contains("attribute 2 of <manifest> extends past the end of the manifest"),
        "{error}"
    );
}

// ---------------------------------------------------------------------------
// ZIP reader
// ---------------------------------------------------------------------------

#[test]
fn zip_reads_stored_and_deflated_manifests() {
    let manifest = axml_v67();
    let stored = manifest_zip(&manifest);
    assert_eq!(read_ok(&stored), ver(Some(67), Some("3.0.0-beta.2")));
    let deflated = manifest_zip_deflated(&manifest);
    assert_eq!(read_ok(&deflated), ver(Some(67), Some("3.0.0-beta.2")));
    let utf16 = manifest_zip_deflated(&simple_manifest(
        false,
        Some((9, TYPE_INT_DEC)),
        Some("1.5.1"),
    ));
    assert_eq!(read_ok(&utf16), ver(Some(9), Some("1.5.1")));
}

#[test]
fn zip_reads_manifest_even_when_it_is_not_the_first_entry() {
    let manifest = axml_v67();
    let zip = ZipBuilder::new()
        .entry(ZipEntry::stored("classes.dex", b"dex"))
        .entry(ZipEntry::deflated(MANIFEST_NAME, &manifest))
        .entry(ZipEntry::stored("resources.arsc", b"arsc"))
        .build();
    assert_eq!(read_ok(&zip), ver(Some(67), Some("3.0.0-beta.2")));
}

#[test]
fn zip_uses_the_last_manifest_entry() {
    let first = axml_v67();
    let second = simple_manifest(true, Some((9, TYPE_INT_DEC)), Some("1.5.1"));
    let zip = ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, &first))
        .entry(ZipEntry::stored(MANIFEST_NAME, &second))
        .build();
    assert_eq!(read_ok(&zip), ver(Some(9), Some("1.5.1")));
}

#[test]
fn zip_reads_data_descriptor_entries() {
    let manifest = axml_v67();
    let stored = ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, &manifest).with_data_descriptor())
        .build();
    assert_eq!(read_ok(&stored), ver(Some(67), Some("3.0.0-beta.2")));
    let deflated = ZipBuilder::new()
        .entry(ZipEntry::deflated(MANIFEST_NAME, &manifest).with_data_descriptor())
        .build();
    assert_eq!(read_ok(&deflated), ver(Some(67), Some("3.0.0-beta.2")));
}

#[test]
fn zip_uses_central_directory_metadata_and_ignores_local_name_and_sizes() {
    let manifest = axml_v67();
    let zip = ZipBuilder::new()
        .entry(
            ZipEntry::stored(MANIFEST_NAME, &manifest)
                .with_local_name("renamed.xml")
                .with_local_sizes(0, 0),
        )
        .build();
    assert_eq!(read_ok(&zip), ver(Some(67), Some("3.0.0-beta.2")));
}

#[test]
fn zip_finds_the_eocd_before_a_comment_containing_signature_bytes() {
    let zip = ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, &axml_v67()))
        .comment(b"comment with PK\x05\x06 inside")
        .build();
    assert_eq!(read_ok(&zip), ver(Some(67), Some("3.0.0-beta.2")));
}

#[test]
fn zip_rejects_short_files_and_trailing_garbage() {
    assert_corrupt_zip(
        b"tiny",
        "end of central directory not found (file is too short)",
    );
    let mut zip = manifest_zip(&axml_v67());
    zip.extend_from_slice(b"trailing garbage");
    assert_corrupt_zip(&zip, "end of central directory not found");
}

#[test]
fn zip_rejects_archives_without_a_manifest() {
    assert_corrupt_zip(
        &ZipBuilder::new().build(),
        "ZIP archive contains no entries",
    );
    let zip = ZipBuilder::new()
        .entry(ZipEntry::stored("classes.dex", b"dex"))
        .build();
    assert_corrupt_zip(&zip, "missing AndroidManifest.xml in ZIP archive");
}

#[test]
fn zip_rejects_zip64_archives() {
    let manifest = axml_v67();
    let with_locator = ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, &manifest))
        .zip64_locator()
        .build();
    assert_unsupported(&with_locator, "APK zip64");
    for overrides in [
        ZipOverrides {
            eocd_entries_total: Some(u16::MAX),
            eocd_entries_on_disk: Some(u16::MAX),
            ..ZipOverrides::default()
        },
        ZipOverrides {
            eocd_central_size: Some(u32::MAX),
            ..ZipOverrides::default()
        },
        ZipOverrides {
            eocd_central_offset: Some(u32::MAX),
            ..ZipOverrides::default()
        },
    ] {
        let zip = ZipBuilder::new()
            .entry(ZipEntry::stored(MANIFEST_NAME, &manifest))
            .overrides(overrides)
            .build();
        assert_unsupported(&zip, "APK zip64");
    }
    for entry in [
        ZipEntry::stored(MANIFEST_NAME, &manifest).with_disk_start(u16::MAX),
        ZipEntry::stored(MANIFEST_NAME, &manifest).with_declared_sizes(u32::MAX, u32::MAX),
        ZipEntry::stored(MANIFEST_NAME, &manifest).with_local_offset(u32::MAX),
    ] {
        let zip = ZipBuilder::new().entry(entry).build();
        assert_unsupported(&zip, "APK zip64");
    }
}

#[test]
fn zip_rejects_multi_disk_archives() {
    let manifest = axml_v67();
    for overrides in [
        ZipOverrides {
            eocd_disk: Some(1),
            ..ZipOverrides::default()
        },
        ZipOverrides {
            eocd_central_disk: Some(1),
            ..ZipOverrides::default()
        },
        ZipOverrides {
            eocd_entries_on_disk: Some(0),
            ..ZipOverrides::default()
        },
    ] {
        let zip = ZipBuilder::new()
            .entry(ZipEntry::stored(MANIFEST_NAME, &manifest))
            .overrides(overrides)
            .build();
        assert_unsupported(&zip, "APK multi-disk zip");
    }
    let entry = ZipEntry::stored(MANIFEST_NAME, &manifest).with_disk_start(1);
    let zip = ZipBuilder::new().entry(entry).build();
    assert_unsupported(&zip, "APK multi-disk zip");
}

#[test]
fn zip_rejects_encrypted_entries() {
    let manifest = axml_v67();
    for entry in [
        ZipEntry::stored(MANIFEST_NAME, &manifest).with_flags(0x0001),
        ZipEntry::stored(MANIFEST_NAME, &manifest).with_flags(0x0040),
        ZipEntry::stored(MANIFEST_NAME, &manifest).with_local_flags(0x0001),
    ] {
        let zip = ZipBuilder::new().entry(entry).build();
        assert_unsupported(&zip, "APK encrypted entry");
    }
}

#[test]
fn zip_rejects_unsupported_compression_methods() {
    let manifest = axml_v67();
    let central = ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, &manifest).with_central_method(9))
        .build();
    assert_unsupported(&central, "APK compression method 9");
    let local = ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, &manifest).with_local_method(8))
        .build();
    assert_corrupt_zip(
        &local,
        "local header method 8 differs from central directory method 0",
    );
}

#[test]
fn zip_enforces_declared_size_limits() {
    let manifest = axml_v67();
    let too_big_compressed = ZipBuilder::new()
        .entry(
            ZipEntry::stored(MANIFEST_NAME, &manifest)
                .with_declared_sizes(4 * 1024 * 1024 + 1, 4 * 1024 * 1024 + 1),
        )
        .build();
    assert_zip_too_large(
        &too_big_compressed,
        "AndroidManifest.xml compressed size 4194305 bytes exceeds the 4194304 byte limit",
    );
    let too_big_uncompressed = ZipBuilder::new()
        .entry(
            ZipEntry::stored(MANIFEST_NAME, &manifest)
                .with_declared_sizes(manifest.len() as u32, 8 * 1024 * 1024 + 1),
        )
        .build();
    assert_zip_too_large(
        &too_big_uncompressed,
        "AndroidManifest.xml uncompressed size 8388609 bytes exceeds the 8388608 byte limit",
    );
}

#[test]
fn zip_rejects_oversized_central_directory() {
    let zip = ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, &axml_v67()))
        .overrides(ZipOverrides {
            eocd_central_size: Some(8 * 1024 * 1024 + 1),
            ..ZipOverrides::default()
        })
        .build();
    assert_zip_too_large(
        &zip,
        "ZIP central directory is 8388609 bytes (limit 8388608)",
    );
}

#[test]
fn zip_stops_deflate_bombs() {
    let zeros = vec![0u8; 9 * 1024 * 1024];
    let payload = deflate(&zeros);
    assert!(payload.len() < 64 * 1024, "zeros should compress small");
    let compressed_len = payload.len() as u32;
    let zip = ZipBuilder::new()
        .entry(ZipEntry::raw(
            MANIFEST_NAME,
            payload,
            8,
            crc32(&zeros),
            compressed_len,
            8 * 1024 * 1024,
        ))
        .build();
    assert_zip_too_large(
        &zip,
        "AndroidManifest.xml expands past the 8388608 byte limit",
    );
}

#[test]
fn zip_rejects_corrupt_entries() {
    let manifest = axml_v67();
    let crc = crc32(&manifest);

    let bad_crc = ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, &manifest).with_crc(crc ^ 1))
        .build();
    assert_corrupt_zip(&bad_crc, "CRC mismatch");

    let mismatched_sizes = ZipBuilder::new()
        .entry(
            ZipEntry::stored(MANIFEST_NAME, &manifest)
                .with_declared_sizes(manifest.len() as u32, manifest.len() as u32 + 1),
        )
        .build();
    assert_corrupt_zip(&mismatched_sizes, "stored entry has compressed size");

    let compressed = deflate(&manifest);
    let wrong_inflated_len = ZipBuilder::new()
        .entry(ZipEntry::raw(
            MANIFEST_NAME,
            compressed.clone(),
            8,
            crc,
            compressed.len() as u32,
            manifest.len() as u32 + 3,
        ))
        .build();
    assert_corrupt_zip(&wrong_inflated_len, "inflates to");

    let garbage_deflate = ZipBuilder::new()
        .entry(ZipEntry::raw(MANIFEST_NAME, vec![0xFF; 4], 8, 0, 4, 100))
        .build();
    assert_corrupt_zip(
        &garbage_deflate,
        "AndroidManifest.xml: deflate decoder status",
    );

    let truncated_payload = compressed[..compressed.len() / 2].to_vec();
    let truncated_len = truncated_payload.len() as u32;
    let truncated_deflate = ZipBuilder::new()
        .entry(ZipEntry::raw(
            MANIFEST_NAME,
            truncated_payload,
            8,
            crc,
            truncated_len,
            manifest.len() as u32,
        ))
        .build();
    assert_corrupt_zip(&truncated_deflate, "AndroidManifest.xml: ");

    let data_past_end = ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, &manifest).with_declared_sizes(2000, 2000))
        .build();
    assert_corrupt_zip(&data_past_end, "extends past the end of the file");

    let local_out_of_bounds = ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, &manifest).with_local_offset(999_999))
        .build();
    assert_corrupt_zip(&local_out_of_bounds, "local file header is out of bounds");

    let mut bad_local_sig = manifest_zip(&manifest);
    bad_local_sig[0] ^= 0xFF;
    assert_corrupt_zip(&bad_local_sig, "bad local file header signature");

    let bad_central_sig = ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, &manifest).with_bad_central_signature())
        .build();
    assert_corrupt_zip(
        &bad_central_sig,
        "bad central directory signature in entry 0",
    );

    let truncated_central = ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, &manifest))
        .overrides(ZipOverrides {
            eocd_entries_total: Some(2),
            eocd_entries_on_disk: Some(2),
            ..ZipOverrides::default()
        })
        .build();
    assert_corrupt_zip(&truncated_central, "truncated central directory entry 1");

    let central_past_end = ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, &manifest))
        .overrides(ZipOverrides {
            eocd_central_offset: Some(1_000_000_000),
            ..ZipOverrides::default()
        })
        .build();
    assert_corrupt_zip(&central_past_end, "central directory (offset 1000000000");
}

#[test]
fn zip_rejects_every_truncated_prefix() {
    let manifest = axml_v67();
    for zip in [manifest_zip(&manifest), manifest_zip_deflated(&manifest)] {
        assert_eq!(read_ok(&zip), ver(Some(67), Some("3.0.0-beta.2")));
        let full_len = zip.len();
        for len in 0..full_len {
            let apk = TempApk::new(&zip[..len]);
            let result = try_read_apk_version(apk.path());
            assert!(
                result.is_err(),
                "prefix len {len} of {full_len} should be rejected: {result:?}"
            );
        }
    }
}

#[test]
fn zip_accepts_the_maximum_entry_count() {
    let mut builder = ZipBuilder::new();
    for index in 0..4095 {
        builder = builder.entry(ZipEntry::stored(&format!("res/{index}.txt"), b"x"));
    }
    builder = builder.entry(ZipEntry::stored(MANIFEST_NAME, &axml_v67()));
    assert_eq!(
        read_ok(&builder.build()),
        ver(Some(67), Some("3.0.0-beta.2"))
    );
}

#[test]
fn zip_rejects_more_than_the_maximum_entry_count() {
    let mut builder = ZipBuilder::new();
    for index in 0..4096 {
        builder = builder.entry(ZipEntry::stored(&format!("res/{index}.txt"), b"x"));
    }
    builder = builder.entry(ZipEntry::stored(MANIFEST_NAME, &axml_v67()));
    assert_zip_too_large(&builder.build(), "ZIP has 4097 entries (limit 4096)");
}

// ---------------------------------------------------------------------------
// Error classification, version parsing, decisions, labels and hints
// ---------------------------------------------------------------------------

#[test]
fn try_read_apk_version_classifies_errors_and_read_apk_version_defaults() {
    let dir = TempDir::new("classify");
    let missing = dir.path().join("missing.apk");
    match try_read_apk_version(&missing) {
        Err(DxError::Io { context, source }) => {
            assert!(context.contains("open APK"), "{context}");
            assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
        }
        other => panic!("expected Io, got {other:?}"),
    }
    assert_eq!(read_apk_version(&missing), ApkVersion::default());

    let not_zip = TempApk::new(b"this is definitely not a zip archive");
    let error = try_read_apk_version(not_zip.path()).expect_err("not a zip");
    match &error {
        DxError::Other(message) => {
            assert!(message.starts_with("APK zip: "), "{message:?}");
        }
        other => panic!("expected Other, got {other:?}"),
    }
    assert_eq!(read_apk_version(not_zip.path()), ApkVersion::default());

    let bad_manifest = TempApk::new(&manifest_zip(b"not binary xml at all"));
    let error = try_read_apk_version(bad_manifest.path()).expect_err("bad manifest");
    match &error {
        DxError::Other(message) => {
            assert!(message.starts_with("APK manifest: "), "{message:?}");
        }
        other => panic!("expected Other, got {other:?}"),
    }
    assert_eq!(read_apk_version(bad_manifest.path()), ApkVersion::default());

    let huge = ZipBuilder::new()
        .entry(
            ZipEntry::stored(MANIFEST_NAME, &axml_v67())
                .with_declared_sizes(4 * 1024 * 1024 + 1, 4 * 1024 * 1024 + 1),
        )
        .build();
    let huge = TempApk::new(&huge);
    match try_read_apk_version(huge.path()) {
        Err(DxError::Other(message)) => {
            assert!(message.starts_with("APK too large: "), "{message:?}");
        }
        other => panic!("expected Other, got {other:?}"),
    }
    assert_eq!(read_apk_version(huge.path()), ApkVersion::default());

    let encrypted = ZipBuilder::new()
        .entry(ZipEntry::stored(MANIFEST_NAME, &axml_v67()).with_flags(0x0001))
        .build();
    let encrypted = TempApk::new(&encrypted);
    match try_read_apk_version(encrypted.path()) {
        Err(DxError::Unsupported(reason)) => assert_eq!(reason, "APK encrypted entry"),
        other => panic!("expected Unsupported, got {other:?}"),
    }
    assert_eq!(read_apk_version(encrypted.path()), ApkVersion::default());

    let valid = TempApk::new(&manifest_zip(&axml_v67()));
    assert_eq!(
        read_apk_version(valid.path()),
        ver(Some(67), Some("3.0.0-beta.2"))
    );
    assert!(dir.path().is_dir());
    let _ = try_read_apk_version(dir.path());
    assert_eq!(read_apk_version(dir.path()), ApkVersion::default());
}

#[test]
fn parse_installed_version_reads_typical_dumpsys_output() {
    let output = "Packages:\n  Package [com.droidextend] (abc123):\n    userId=10234\n    versionCode=67 minSdk=26 targetSdk=34\n    versionName=3.0.0-beta.2\n";
    assert_eq!(
        parse_installed_version(output),
        ver(Some(67), Some("3.0.0-beta.2"))
    );
}

#[test]
fn parse_installed_version_fields_are_independent() {
    assert_eq!(parse_installed_version(""), ApkVersion::default());
    assert_eq!(parse_installed_version("versionCode=5"), ver(Some(5), None));
    assert_eq!(
        parse_installed_version("versionName=1.2.3"),
        ver(None, Some("1.2.3"))
    );
    assert_eq!(
        parse_installed_version("versionName=1.2.3\nversionCode=9"),
        ver(Some(9), Some("1.2.3"))
    );
    assert_eq!(
        parse_installed_version("versionCode=5\r\nversionName=1.0\r\n"),
        ver(Some(5), Some("1.0"))
    );
}

#[test]
fn parse_installed_version_takes_the_first_match() {
    let output = "versionCode=1\nversionCode=2\nversionName=first\nversionName=second\n";
    assert_eq!(parse_installed_version(output), ver(Some(1), Some("first")));
    assert_eq!(
        parse_installed_version("versionCode=abc\nversionCode=5"),
        ver(Some(5), None)
    );
    assert_eq!(
        parse_installed_version("versionName= 1.0\nversionName=2.0"),
        ver(None, Some("2.0"))
    );
}

#[test]
fn parse_installed_version_edge_cases() {
    assert_eq!(parse_installed_version("versionCode=0"), ver(Some(0), None));
    assert_eq!(
        parse_installed_version("versionCode=4294967295"),
        ver(Some(4_294_967_295), None)
    );
    assert_eq!(
        parse_installed_version("versionCode=4294967296\nversionCode=7"),
        ver(None, None)
    );
    assert_eq!(
        parse_installed_version("versionCode=99999999999999999999"),
        ver(None, None)
    );
    assert_eq!(parse_installed_version("versionCode= 5"), ver(None, None));
    assert_eq!(parse_installed_version("versionCode="), ver(None, None));
    assert_eq!(
        parse_installed_version("versionCode=12abc"),
        ver(Some(12), None)
    );
    assert_eq!(parse_installed_version("versionName="), ver(None, None));
    assert_eq!(
        parse_installed_version("versionName=1.0(2)"),
        ver(None, Some("1.0(2)"))
    );
    assert_eq!(
        parse_installed_version("versionName=1.0\u{3000}extra"),
        ver(None, Some("1.0"))
    );
}

#[test]
fn decide_apk_action_covers_every_branch() {
    let local67 = ver(Some(67), Some("3.0.0-beta.2"));
    let local68 = ver(Some(68), Some("3.1.0"));
    let installed67 = ver(Some(67), Some("3.0.0-beta.2"));
    let installed68 = ver(Some(68), Some("3.1.0"));

    assert_eq!(
        decide_apk_action(false, &local67, None, false),
        ApkDecision::NoApkFile
    );
    assert_eq!(
        decide_apk_action(false, &local67, Some(&installed67), true),
        ApkDecision::NoApkFile
    );
    assert_eq!(
        decide_apk_action(true, &local67, None, false),
        ApkDecision::InstallMissing {
            version_label: "3.0.0-beta.2".to_string()
        }
    );
    assert_eq!(
        decide_apk_action(true, &local67, None, true),
        ApkDecision::InstallMissing {
            version_label: "3.0.0-beta.2".to_string()
        }
    );
    assert_eq!(
        decide_apk_action(true, &local67, Some(&installed67), true),
        ApkDecision::Reinstall {
            version_label: "3.0.0-beta.2".to_string()
        }
    );
    assert_eq!(
        decide_apk_action(true, &local67, Some(&installed67), false),
        ApkDecision::UpToDate {
            installed_code: 67,
            installed_name: Some("3.0.0-beta.2".to_string()),
            local_name: Some("3.0.0-beta.2".to_string()),
        }
    );
    assert_eq!(
        decide_apk_action(true, &local67, Some(&installed68), false),
        ApkDecision::UpToDate {
            installed_code: 68,
            installed_name: Some("3.1.0".to_string()),
            local_name: Some("3.0.0-beta.2".to_string()),
        }
    );
    assert_eq!(
        decide_apk_action(true, &local68, Some(&installed67), false),
        ApkDecision::OlderOnPhone {
            installed_code: 67,
            installed_name: Some("3.0.0-beta.2".to_string()),
            local_code: 68,
            local_name: Some("3.1.0".to_string()),
        }
    );
}

#[test]
fn decide_apk_action_treats_missing_or_zero_codes_as_unknown_version() {
    let local67 = ver(Some(67), Some("3.0.0-beta.2"));
    let installed67 = ver(Some(67), Some("3.0.0-beta.2"));

    assert_eq!(
        decide_apk_action(
            true,
            &ver(None, Some("3.0.0-beta.2")),
            Some(&installed67),
            false
        ),
        ApkDecision::UnknownVersion {
            installed: installed67.clone(),
            local_code: None,
            installed_code: Some(67),
        }
    );
    assert_eq!(
        decide_apk_action(
            true,
            &ver(Some(0), Some("3.0.0-beta.2")),
            Some(&installed67),
            false
        ),
        ApkDecision::UnknownVersion {
            installed: installed67.clone(),
            local_code: Some(0),
            installed_code: Some(67),
        }
    );
    let installed_unknown = ver(None, Some("x"));
    assert_eq!(
        decide_apk_action(true, &local67, Some(&installed_unknown), false),
        ApkDecision::UnknownVersion {
            installed: installed_unknown.clone(),
            local_code: Some(67),
            installed_code: None,
        }
    );
    let installed_zero = ver(Some(0), None);
    assert_eq!(
        decide_apk_action(true, &local67, Some(&installed_zero), false),
        ApkDecision::UnknownVersion {
            installed: installed_zero.clone(),
            local_code: Some(67),
            installed_code: Some(0),
        }
    );
    let local_unknown = ver(None, None);
    assert_eq!(
        decide_apk_action(true, &local_unknown, Some(&installed67), false),
        ApkDecision::UnknownVersion {
            installed: installed67.clone(),
            local_code: None,
            installed_code: Some(67),
        }
    );
    assert_eq!(
        decide_apk_action(true, &local_unknown, Some(&installed67), true),
        ApkDecision::Reinstall {
            version_label: "?".to_string()
        }
    );
}

#[test]
fn apk_version_label_falls_back_to_question_mark() {
    assert_eq!(ver(Some(67), Some("3.0.0-beta.2")).label(), "3.0.0-beta.2");
    assert_eq!(ver(None, None).label(), "?");
    assert_eq!(ver(Some(67), Some("")).label(), "?");
}

#[test]
fn apk_policy_default_matches_contract() {
    let default = ApkPolicy::default();
    assert_eq!(DEFAULT_PACKAGE, "com.droidextend");
    assert_eq!(default.package, DEFAULT_PACKAGE);
    assert_eq!(default.apk_path, None);
    assert!(!default.reinstall);
    assert!(!default.approve_on_timeout);
}

#[test]
fn install_hint_returns_frozen_messages_for_every_language() {
    for lang in [Language::Auto, Language::Zh, Language::En] {
        assert_eq!(
            install_hint("Failure [INSTALL_FAILED_VERIFICATION_FAILURE]", lang),
            Some(LocalizedMessage::new(PURE_ZH, PURE_EN))
        );
        assert_eq!(
            install_hint("Failure [INSTALL_FAILED_USER_RESTRICTED]", lang),
            Some(LocalizedMessage::new(RESTRICTED_ZH, RESTRICTED_EN))
        );
        assert_eq!(
            install_hint("Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]", lang),
            Some(LocalizedMessage::new(STORAGE_ZH, STORAGE_EN))
        );
    }
}

#[test]
fn install_hint_is_case_insensitive_and_ordered() {
    assert_eq!(
        install_hint(
            "failure [install_failed_verification_failure]",
            Language::Zh
        ),
        Some(LocalizedMessage::new(PURE_ZH, PURE_EN))
    );
    assert_eq!(
        install_hint("install_failed_user_restricted", Language::Zh),
        Some(LocalizedMessage::new(RESTRICTED_ZH, RESTRICTED_EN))
    );
    assert_eq!(
        install_hint(
            "INSTALL_FAILED_INSUFFICIENT_STORAGE INSTALL_FAILED_USER_RESTRICTED INSTALL_FAILED_VERIFICATION_FAILURE",
            Language::Zh
        ),
        Some(LocalizedMessage::new(PURE_ZH, PURE_EN))
    );
    assert_eq!(
        install_hint(
            "INSTALL_FAILED_INSUFFICIENT_STORAGE INSTALL_FAILED_USER_RESTRICTED",
            Language::Zh
        ),
        Some(LocalizedMessage::new(RESTRICTED_ZH, RESTRICTED_EN))
    );
    assert_eq!(
        install_hint("Failure [INSTALL_FAILED_ALREADY_EXISTS]", Language::En),
        None
    );
    assert_eq!(install_hint("", Language::En), None);
}

// ---------------------------------------------------------------------------
// Adb commands: install, uninstall, is_installed, installed_version
// ---------------------------------------------------------------------------

const FAKE_APK: &str = "C:/fake/app.apk";

#[test]
fn adb_install_runs_install_and_reads_success() {
    let apk = Path::new(FAKE_APK);
    let (adb, fake) = test_adb(vec![out(Some(0), "Success\n")], Path::new("C:/fake-root"));
    let cancel = CancelToken::new();
    let result = adb
        .install("s1", apk, false, &cancel)
        .expect("install should succeed");
    assert!(result.ok);
    assert_eq!(result.code, Some(0));
    assert_eq!(result.output, "Success\n");
    assert!(!result.used_incompatible_fallback);
    assert_eq!(fake.call_args(), vec![install_args("s1", apk, false)]);
    assert_eq!(timeouts(&fake), vec![Duration::from_secs(180)]);
    assert_eq!(fake.remaining(), 0);
}

#[test]
fn adb_install_passes_reinstall_flag() {
    let apk = Path::new(FAKE_APK);
    let (adb, fake) = test_adb(vec![out(Some(0), "Success\n")], Path::new("C:/fake-root"));
    let result = adb
        .install("s1", apk, true, &CancelToken::new())
        .expect("install should succeed");
    assert!(result.ok);
    assert_eq!(fake.call_args(), vec![install_args("s1", apk, true)]);
}

#[test]
fn adb_install_requires_zero_exit_and_success_text() {
    let apk = Path::new(FAKE_APK);
    for (reply, expected_ok) in [
        (out(Some(0), "Success\n"), true),
        (out(Some(1), "Success\n"), false),
        (
            out(Some(0), "Failure [INSTALL_FAILED_ALREADY_EXISTS]\n"),
            false,
        ),
        (out(None, "Success\n"), false),
    ] {
        let (adb, fake) = test_adb(vec![reply], Path::new("C:/fake-root"));
        let result = adb
            .install("s1", apk, false, &CancelToken::new())
            .expect("install should return a result");
        assert_eq!(result.ok, expected_ok);
        assert!(!result.used_incompatible_fallback);
        assert_eq!(fake.call_args().len(), 1);
    }
}

#[test]
fn adb_install_retries_after_update_incompatible() {
    let apk = Path::new(FAKE_APK);
    let (adb, fake) = test_adb(
        vec![
            out(
                Some(1),
                "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE: Package conflicts]\n",
            ),
            out(Some(0), "Success\n"),
            out(Some(0), "Success\n"),
        ],
        Path::new("C:/fake-root"),
    );
    let result = adb
        .install("s1", apk, false, &CancelToken::new())
        .expect("install should succeed after fallback");
    assert!(result.ok);
    assert_eq!(result.code, Some(0));
    assert_eq!(result.output, "Success\n");
    assert!(result.used_incompatible_fallback);
    assert_eq!(
        fake.call_args(),
        vec![
            install_args("s1", apk, false),
            s(&["-s", "s1", "uninstall", DEFAULT_PACKAGE]),
            install_args("s1", apk, false),
        ]
    );
    assert_eq!(
        timeouts(&fake),
        vec![
            Duration::from_secs(180),
            Duration::from_secs(90),
            Duration::from_secs(180),
        ]
    );
}

#[test]
fn adb_install_fallback_ignores_uninstall_failure_and_keeps_retry_output() {
    let apk = Path::new(FAKE_APK);
    let (adb, fake) = test_adb(
        vec![
            out(Some(1), "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]\n"),
            out(Some(1), "Failure [DELETE_FAILED_INTERNAL_ERROR]\n"),
            out(Some(1), "Failure [INSTALL_FAILED_OLDER_SDK]\n"),
        ],
        Path::new("C:/fake-root"),
    );
    let result = adb
        .install("s1", apk, true, &CancelToken::new())
        .expect("install should return a result");
    assert!(!result.ok);
    assert_eq!(result.code, Some(1));
    assert_eq!(result.output, "Failure [INSTALL_FAILED_OLDER_SDK]\n");
    assert!(result.used_incompatible_fallback);
    assert_eq!(
        fake.call_args(),
        vec![
            install_args("s1", apk, true),
            s(&["-s", "s1", "uninstall", DEFAULT_PACKAGE]),
            install_args("s1", apk, true),
        ]
    );
}

#[test]
fn adb_install_only_falls_back_for_the_exact_marker() {
    let apk = Path::new(FAKE_APK);
    let (adb, fake) = test_adb(
        vec![out(
            Some(1),
            "Failure [install_failed_update_incompatible]\n",
        )],
        Path::new("C:/fake-root"),
    );
    let result = adb
        .install("s1", apk, false, &CancelToken::new())
        .expect("install should return a result");
    assert!(!result.ok);
    assert!(!result.used_incompatible_fallback);
    assert_eq!(fake.call_args().len(), 1);
}

#[test]
fn adb_install_propagates_transport_errors() {
    let apk = Path::new(FAKE_APK);

    let (adb, fake) = test_adb(vec![FakeReply::Timeout], Path::new("C:/fake-root"));
    let error = adb
        .install("s1", apk, false, &CancelToken::new())
        .expect_err("timeout should be an error");
    match error {
        DxError::Timeout { what, ms } => {
            assert_eq!(what, "adb");
            assert_eq!(ms, 180_000);
        }
        other => panic!("expected Timeout, got {other:?}"),
    }
    assert_eq!(fake.call_args().len(), 1);

    let (adb, fake) = test_adb(
        vec![
            out(Some(1), "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]\n"),
            FakeReply::Adb("device offline".to_string()),
        ],
        Path::new("C:/fake-root"),
    );
    let error = adb
        .install("s1", apk, false, &CancelToken::new())
        .expect_err("uninstall transport error should propagate");
    match error {
        DxError::Adb { code, msg } => {
            assert_eq!(code, None);
            assert_eq!(msg, "device offline");
        }
        other => panic!("expected Adb, got {other:?}"),
    }
    assert_eq!(fake.call_args().len(), 2);
    assert_eq!(fake.remaining(), 0);

    let (adb, fake) = test_adb(
        vec![
            out(Some(1), "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]\n"),
            out(Some(0), "Success\n"),
            FakeReply::Timeout,
        ],
        Path::new("C:/fake-root"),
    );
    let error = adb
        .install("s1", apk, false, &CancelToken::new())
        .expect_err("retry timeout should propagate");
    match error {
        DxError::Timeout { what, ms } => {
            assert_eq!(what, "adb");
            assert_eq!(ms, 180_000);
        }
        other => panic!("expected Timeout, got {other:?}"),
    }
    assert_eq!(fake.call_args().len(), 3);
}

#[test]
fn adb_install_honours_a_pre_cancelled_token() {
    let apk = Path::new(FAKE_APK);
    let (adb, fake) = test_adb(vec![out(Some(0), "Success\n")], Path::new("C:/fake-root"));
    let cancel = CancelToken::new();
    cancel.cancel();
    let error = adb
        .install("s1", apk, false, &cancel)
        .expect_err("cancelled install should fail");
    assert!(matches!(error, DxError::Cancelled));
    assert_eq!(fake.call_args().len(), 1);
    assert_eq!(fake.remaining(), 1);
}

#[test]
fn adb_uninstall_reports_success_and_builds_expected_command() {
    let (adb, fake) = test_adb(vec![out(Some(0), "Success\n")], Path::new("C:/fake-root"));
    let (ok, output) = adb
        .uninstall("s1", "com.example.app", &CancelToken::new())
        .expect("uninstall should run");
    assert!(ok);
    assert_eq!(output, "Success\n");
    assert_eq!(
        fake.call_args(),
        vec![s(&["-s", "s1", "uninstall", "com.example.app"])]
    );
    assert_eq!(timeouts(&fake), vec![Duration::from_secs(90)]);
}

#[test]
fn adb_uninstall_requires_zero_exit_and_success_text() {
    for (reply, expected_ok) in [
        (out(Some(1), "Success\n"), false),
        (
            out(Some(0), "Failure [DELETE_FAILED_INTERNAL_ERROR]\n"),
            false,
        ),
        (out(None, "Success\n"), false),
    ] {
        let (adb, _fake) = test_adb(vec![reply], Path::new("C:/fake-root"));
        let (ok, _output) = adb
            .uninstall("s1", DEFAULT_PACKAGE, &CancelToken::new())
            .expect("uninstall should return a result");
        assert_eq!(ok, expected_ok);
    }
}

#[test]
fn adb_is_installed_checks_for_package_prefix_and_ignores_exit_code() {
    for (reply, expected) in [
        (
            out(Some(0), "package:/data/app/com.droidextend/base.apk\n"),
            true,
        ),
        (
            out(Some(1), "package:/data/app/com.droidextend/base.apk\n"),
            true,
        ),
        (out(Some(0), "com.droidextend\n"), false),
        (out(Some(1), ""), false),
    ] {
        let (adb, fake) = test_adb(vec![reply], Path::new("C:/fake-root"));
        let installed = adb
            .is_installed("s1", DEFAULT_PACKAGE, &CancelToken::new())
            .expect("pm path should run");
        assert_eq!(installed, expected);
        assert_eq!(
            fake.call_args(),
            vec![s(&["-s", "s1", "shell", "pm", "path", DEFAULT_PACKAGE])]
        );
        assert_eq!(timeouts(&fake), vec![Duration::from_secs(20)]);
    }
}

#[test]
fn adb_installed_version_parses_dumpsys_output() {
    let (adb, fake) = test_adb(
        vec![out(
            Some(0),
            "versionCode=67 minSdk=26\nversionName=3.0.0-beta.2\n",
        )],
        Path::new("C:/fake-root"),
    );
    let version = adb
        .installed_version("s1", DEFAULT_PACKAGE, &CancelToken::new())
        .expect("dumpsys should run");
    assert_eq!(version, ver(Some(67), Some("3.0.0-beta.2")));
    assert_eq!(
        fake.call_args(),
        vec![s(&[
            "-s",
            "s1",
            "shell",
            "dumpsys",
            "package",
            DEFAULT_PACKAGE
        ])]
    );
    assert_eq!(timeouts(&fake), vec![Duration::from_secs(30)]);
}

#[test]
fn adb_installed_version_returns_default_on_non_zero_exit() {
    for reply in [
        out(Some(1), "versionCode=67\nversionName=3.0.0\n"),
        out(None, ""),
    ] {
        let (adb, _fake) = test_adb(vec![reply], Path::new("C:/fake-root"));
        let version = adb
            .installed_version("s1", DEFAULT_PACKAGE, &CancelToken::new())
            .expect("dumpsys should return a result");
        assert_eq!(version, ApkVersion::default());
    }
}

// ---------------------------------------------------------------------------
// install_apk and uninstall_app
// ---------------------------------------------------------------------------

fn run_install(
    replies: Vec<FakeReply>,
    apk: &Path,
    package: &str,
    reinstall: bool,
) -> (
    Result<InstallResult, DeviceFailure>,
    Vec<DeviceEvent>,
    FakeTransport,
) {
    let (adb, fake) = test_adb(replies, Path::new("C:/fake-root"));
    let sink = CollectingSink::new();
    let cancel = CancelToken::new();
    let result = install_apk(&adb, "s1", apk, package, reinstall, &cancel, &sink);
    (result, sink.events(), fake)
}

fn expect_install_ok(result: Result<InstallResult, DeviceFailure>) -> InstallResult {
    match result {
        Ok(result) => result,
        Err(failure) => panic!("expected Ok install, got {failure:?}"),
    }
}

fn expect_install_err(result: Result<InstallResult, DeviceFailure>) -> DeviceFailure {
    match result {
        Ok(result) => panic!("expected Err install, got {result:?}"),
        Err(failure) => failure,
    }
}

#[test]
fn install_apk_emits_install_result_on_success() {
    let apk = Path::new(FAKE_APK);
    let (result, events, fake) = run_install(
        vec![out(Some(0), "Performing Streamed Install\nSuccess\n")],
        apk,
        DEFAULT_PACKAGE,
        false,
    );
    let result = expect_install_ok(result);
    assert!(result.ok);
    assert_eq!(result.code, Some(0));
    assert_eq!(result.output, "Performing Streamed Install\nSuccess\n");
    assert!(!result.used_incompatible_fallback);
    assert_eq!(
        events,
        vec![DeviceEvent::InstallResult {
            ok: true,
            last_line: "Success".to_string(),
        }]
    );
    assert_eq!(fake.call_args(), vec![install_args("s1", apk, false)]);
    assert_eq!(timeouts(&fake), vec![Duration::from_secs(180)]);
}

#[test]
fn install_apk_uses_the_last_non_empty_line() {
    let apk = Path::new(FAKE_APK);
    let (result, events, _fake) = run_install(
        vec![out(Some(0), "first line\nSuccess\n\n  \n")],
        apk,
        DEFAULT_PACKAGE,
        false,
    );
    assert!(expect_install_ok(result).ok);
    assert_eq!(
        events,
        vec![DeviceEvent::InstallResult {
            ok: true,
            last_line: "Success".to_string(),
        }]
    );
}

#[test]
fn install_apk_reports_failure_without_hint() {
    let apk = Path::new(FAKE_APK);
    let line = "Failure [INSTALL_FAILED_ALREADY_EXISTS: existing package com.droidextend]";
    let (result, events, _fake) = run_install(
        vec![out(Some(1), &format!("{line}\n"))],
        apk,
        DEFAULT_PACKAGE,
        false,
    );
    let failure = expect_install_err(result);
    assert_eq!(
        events,
        vec![DeviceEvent::InstallResult {
            ok: false,
            last_line: line.to_string(),
        }]
    );
    assert_eq!(failure.user, apk_install_failed(line));
    assert_eq!(failure.user.zh, format!("APK 安装失败：{line}"));
    assert_eq!(failure.user.en, format!("APK install failed: {line}"));
    assert!(failure.source.is_none());
    assert_eq!(failure.detail.as_deref(), Some(line));
}

#[test]
fn install_apk_reports_failure_with_install_hint() {
    let apk = Path::new(FAKE_APK);
    let line = "Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]";
    let (result, events, _fake) = run_install(
        vec![out(Some(1), &format!("{line}\n"))],
        apk,
        DEFAULT_PACKAGE,
        false,
    );
    let failure = expect_install_err(result);
    assert_eq!(
        events,
        vec![
            DeviceEvent::InstallResult {
                ok: false,
                last_line: line.to_string(),
            },
            DeviceEvent::InstallHint {
                message: LocalizedMessage::new(STORAGE_ZH, STORAGE_EN),
            },
        ]
    );
    assert_eq!(
        failure.user,
        LocalizedMessage::new(
            format!("APK 安装失败：{STORAGE_ZH}"),
            format!("APK install failed: {STORAGE_EN}"),
        )
    );
    assert!(failure.source.is_none());
    assert_eq!(failure.detail.as_deref(), Some(line));
}

#[test]
fn install_apk_prefers_the_highest_priority_hint() {
    let apk = Path::new(FAKE_APK);
    let (result, events, _fake) = run_install(
        vec![out(
            Some(1),
            "Failure [INSTALL_FAILED_USER_RESTRICTED] [INSTALL_FAILED_INSUFFICIENT_STORAGE]\n",
        )],
        apk,
        DEFAULT_PACKAGE,
        false,
    );
    let failure = expect_install_err(result);
    assert!(matches!(
        events.as_slice(),
        [DeviceEvent::InstallResult { ok: false, .. }, DeviceEvent::InstallHint { message }]
            if *message == LocalizedMessage::new(RESTRICTED_ZH, RESTRICTED_EN)
    ));
    assert_eq!(
        failure.user,
        LocalizedMessage::new(
            format!("APK 安装失败：{RESTRICTED_ZH}"),
            format!("APK install failed: {RESTRICTED_EN}"),
        )
    );

    let (result, events, _fake) = run_install(
        vec![out(Some(1), "failure [install_failed_user_restricted]\n")],
        apk,
        DEFAULT_PACKAGE,
        false,
    );
    let failure = expect_install_err(result);
    assert_eq!(
        events,
        vec![
            DeviceEvent::InstallResult {
                ok: false,
                last_line: "failure [install_failed_user_restricted]".to_string(),
            },
            DeviceEvent::InstallHint {
                message: LocalizedMessage::new(RESTRICTED_ZH, RESTRICTED_EN),
            },
        ]
    );
    assert_eq!(failure.user.zh, format!("APK 安装失败：{RESTRICTED_ZH}"));
}

#[test]
fn install_apk_handles_empty_failure_output() {
    let apk = Path::new(FAKE_APK);
    let (result, events, _fake) =
        run_install(vec![out(Some(1), " \n \n")], apk, DEFAULT_PACKAGE, false);
    let failure = expect_install_err(result);
    assert_eq!(
        events,
        vec![DeviceEvent::InstallResult {
            ok: false,
            last_line: String::new(),
        }]
    );
    assert_eq!(failure.user, apk_install_failed(""));
    assert_eq!(failure.user.zh, "APK 安装失败：");
    assert_eq!(failure.user.en, "APK install failed: ");
    assert!(failure.detail.is_none());
    assert!(failure.source.is_none());
}

#[test]
fn install_apk_retries_custom_package_after_update_incompatible() {
    let apk = Path::new(FAKE_APK);
    let (result, events, fake) = run_install(
        vec![
            out(Some(1), "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]\n"),
            out(Some(0), "Success\n"),
            out(Some(0), "Success\n"),
        ],
        apk,
        "com.example.custom",
        false,
    );
    let result = expect_install_ok(result);
    assert!(result.ok);
    assert!(result.used_incompatible_fallback);
    assert_eq!(
        events,
        vec![DeviceEvent::InstallResult {
            ok: true,
            last_line: "Success".to_string(),
        }]
    );
    assert_eq!(
        fake.call_args(),
        vec![
            install_args("s1", apk, false),
            s(&["-s", "s1", "uninstall", "com.example.custom"]),
            install_args("s1", apk, false),
        ]
    );
    assert_eq!(
        timeouts(&fake),
        vec![
            Duration::from_secs(180),
            Duration::from_secs(90),
            Duration::from_secs(180),
        ]
    );
}

#[test]
fn install_apk_maps_transport_timeout_to_device_failure() {
    let apk = Path::new(FAKE_APK);
    let (result, events, _fake) =
        run_install(vec![FakeReply::Timeout], apk, DEFAULT_PACKAGE, false);
    let failure = expect_install_err(result);
    assert!(events.is_empty());
    let source = failure.source.expect("timeout should keep its source");
    match &source {
        DxError::Timeout { what, ms } => {
            assert_eq!(*what, "adb");
            assert_eq!(*ms, 180_000);
        }
        other => panic!("expected Timeout, got {other:?}"),
    }
    assert_eq!(failure.user, adb_no_answer(&source.to_string()));
    assert!(failure.detail.is_none());
}

#[test]
fn install_apk_maps_cancellation_to_device_failure() {
    let apk = Path::new(FAKE_APK);
    let (result, events, _fake) =
        run_install(vec![FakeReply::Cancelled], apk, DEFAULT_PACKAGE, false);
    let failure = expect_install_err(result);
    assert!(events.is_empty());
    assert!(matches!(failure.source, Some(DxError::Cancelled)));
    assert_eq!(failure.user, cancelled());
    assert_eq!(failure.user.zh, "操作已取消");
    assert_eq!(failure.user.en, "Operation cancelled");

    let (adb, fake) = test_adb(vec![out(Some(0), "Success\n")], Path::new("C:/fake-root"));
    let cancel = CancelToken::new();
    cancel.cancel();
    let sink = CollectingSink::new();
    let failure = install_apk(&adb, "s1", apk, DEFAULT_PACKAGE, false, &cancel, &sink)
        .expect_err("pre-cancelled install should fail");
    assert!(matches!(failure.source, Some(DxError::Cancelled)));
    assert_eq!(failure.user, cancelled());
    assert!(sink.events().is_empty());
    assert_eq!(fake.call_args().len(), 1);
    assert_eq!(fake.remaining(), 1);
}

#[test]
fn uninstall_app_delegates_to_adb_uninstall() {
    let (adb, fake) = test_adb(vec![out(Some(0), "Success\n")], Path::new("C:/fake-root"));
    let cancel = CancelToken::new();
    let (ok, output) =
        uninstall_app(&adb, "s1", "com.example.custom", &cancel).expect("uninstall should run");
    assert!(ok);
    assert_eq!(output, "Success\n");
    assert_eq!(
        fake.call_args(),
        vec![s(&["-s", "s1", "uninstall", "com.example.custom"])]
    );
    assert_eq!(timeouts(&fake), vec![Duration::from_secs(90)]);
}

// ---------------------------------------------------------------------------
// prepare_apk flows
// ---------------------------------------------------------------------------

#[test]
fn prepare_apk_reports_missing_apk_without_touching_the_phone() {
    let dir = TempDir::new("prepare-missing");
    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let (result, events, fake) =
        run_prepare(Vec::new(), dir.path(), ApkPolicy::default(), &mut prompt);
    let report = expect_report(result);
    assert_eq!(report.outcome, ApkOutcome::NoApkFile);
    assert_eq!(report.local, None);
    assert_eq!(report.installed, None);
    assert_eq!(report.apk_path, None);
    assert_eq!(events, vec![DeviceEvent::ApkFileMissing]);
    assert!(fake.calls().is_empty());
    assert!(prompt.offers.is_empty());
}

#[test]
fn prepare_apk_treats_missing_or_directory_explicit_path_as_no_apk_file() {
    let dir = TempDir::new("prepare-explicit");
    let missing = dir.path().join("nope.apk");
    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let (result, events, fake) = run_prepare(
        Vec::new(),
        dir.path(),
        policy(Some(&missing), false, false),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(report.outcome, ApkOutcome::NoApkFile);
    assert_eq!(report.apk_path, None);
    assert_eq!(events, vec![DeviceEvent::ApkFileMissing]);
    assert!(fake.calls().is_empty());

    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let (result, events, fake) = run_prepare(
        Vec::new(),
        dir.path(),
        policy(Some(dir.path()), false, false),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(report.outcome, ApkOutcome::NoApkFile);
    assert_eq!(report.apk_path, None);
    assert_eq!(events, vec![DeviceEvent::ApkFileMissing]);
    assert!(fake.calls().is_empty());
}

#[test]
fn prepare_apk_installs_missing_package_from_dist_apk() {
    let dir = TempDir::new("prepare-dist");
    let apk = dir.write("dist/DroidExtend.apk", &manifest_zip(&axml_v67()));
    let mut prompt = FakePrompt::new(PromptOutcome::No);
    let (result, events, fake) = run_prepare(
        vec![out(Some(0), ""), out(Some(0), "Success\n")],
        dir.path(),
        ApkPolicy::default(),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: ver(Some(67), Some("3.0.0-beta.2")),
            reinstall: false,
        }
    );
    assert_eq!(report.local, Some(ver(Some(67), Some("3.0.0-beta.2"))));
    assert_eq!(report.installed, None);
    assert_eq!(report.apk_path.as_deref(), Some(apk.as_path()));
    assert_eq!(
        events,
        vec![
            DeviceEvent::ApkInstallingMissing {
                version: "3.0.0-beta.2".to_string(),
            },
            DeviceEvent::InstallResult {
                ok: true,
                last_line: "Success".to_string(),
            },
        ]
    );
    assert_eq!(
        fake.call_args(),
        vec![
            s(&["-s", "s1", "shell", "pm", "path", DEFAULT_PACKAGE]),
            install_args("s1", &apk, false),
        ]
    );
    assert_eq!(
        timeouts(&fake),
        vec![Duration::from_secs(20), Duration::from_secs(180)]
    );
    assert!(prompt.offers.is_empty());
}

#[test]
fn prepare_apk_prefers_dist_apk_over_root_apk() {
    let dir = TempDir::new("prepare-precedence");
    let dist = dir.write("dist/DroidExtend.apk", &manifest_zip(&axml_v67()));
    dir.write(
        "DroidExtend.apk",
        &manifest_zip(&simple_manifest(
            true,
            Some((9, TYPE_INT_DEC)),
            Some("1.5.1"),
        )),
    );
    let mut prompt = FakePrompt::new(PromptOutcome::No);
    let (result, events, fake) = run_prepare(
        vec![out(Some(0), ""), out(Some(0), "Success\n")],
        dir.path(),
        ApkPolicy::default(),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: ver(Some(67), Some("3.0.0-beta.2")),
            reinstall: false,
        }
    );
    assert_eq!(report.apk_path.as_deref(), Some(dist.as_path()));
    assert_eq!(
        events[0],
        DeviceEvent::ApkInstallingMissing {
            version: "3.0.0-beta.2".to_string(),
        }
    );
    assert_eq!(fake.call_args()[1], install_args("s1", &dist, false));
}

#[test]
fn prepare_apk_falls_back_to_root_apk() {
    let dir = TempDir::new("prepare-root");
    let apk = dir.write(
        "DroidExtend.apk",
        &manifest_zip(&simple_manifest(
            true,
            Some((9, TYPE_INT_DEC)),
            Some("1.5.1"),
        )),
    );
    let mut prompt = FakePrompt::new(PromptOutcome::No);
    let (result, events, fake) = run_prepare(
        vec![out(Some(0), ""), out(Some(0), "Success\n")],
        dir.path(),
        ApkPolicy::default(),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: ver(Some(9), Some("1.5.1")),
            reinstall: false,
        }
    );
    assert_eq!(report.apk_path.as_deref(), Some(apk.as_path()));
    assert_eq!(
        events[0],
        DeviceEvent::ApkInstallingMissing {
            version: "1.5.1".to_string(),
        }
    );
    assert_eq!(fake.call_args()[1], install_args("s1", &apk, false));
}

#[test]
fn prepare_apk_installs_unreadable_local_manifest_with_unknown_label() {
    let dir = TempDir::new("prepare-unknown-local");
    dir.write(
        "dist/DroidExtend.apk",
        &manifest_zip(&simple_manifest(true, None, None)),
    );
    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let (result, events, _fake) = run_prepare(
        vec![out(Some(0), ""), out(Some(0), "Success\n")],
        dir.path(),
        ApkPolicy::default(),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(report.local, Some(ApkVersion::default()));
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: ApkVersion::default(),
            reinstall: false,
        }
    );
    assert_eq!(
        events[0],
        DeviceEvent::ApkInstallingMissing {
            version: "?".to_string(),
        }
    );
    assert_eq!(
        events[1],
        DeviceEvent::InstallResult {
            ok: true,
            last_line: "Success".to_string(),
        }
    );
}

#[test]
fn prepare_apk_reinstalls_when_configured() {
    let dir = TempDir::new("prepare-reinstall");
    let apk_path = dir.write("app.apk", &manifest_zip(&axml_v67()));
    let mut replies = installed_present_replies();
    replies.push(out(Some(0), "Success\n"));
    let mut prompt = FakePrompt::new(PromptOutcome::No);
    let (result, events, fake) = run_prepare(
        replies,
        dir.path(),
        policy(Some(&apk_path), true, false),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: ver(Some(67), Some("3.0.0-beta.2")),
            reinstall: true,
        }
    );
    assert_eq!(report.local, Some(ver(Some(67), Some("3.0.0-beta.2"))));
    assert_eq!(report.installed, Some(ver(Some(67), Some("3.0.0-beta.2"))));
    assert_eq!(report.apk_path.as_deref(), Some(apk_path.as_path()));
    assert_eq!(
        events,
        vec![
            DeviceEvent::ApkReinstalling {
                version: "3.0.0-beta.2".to_string(),
            },
            DeviceEvent::InstallResult {
                ok: true,
                last_line: "Success".to_string(),
            },
        ]
    );
    assert_eq!(
        fake.call_args(),
        vec![
            s(&["-s", "s1", "shell", "pm", "path", DEFAULT_PACKAGE]),
            s(&["-s", "s1", "shell", "dumpsys", "package", DEFAULT_PACKAGE]),
            install_args("s1", &apk_path, true),
        ]
    );
    assert_eq!(
        timeouts(&fake),
        vec![
            Duration::from_secs(20),
            Duration::from_secs(30),
            Duration::from_secs(180),
        ]
    );
    assert!(prompt.offers.is_empty());
}

#[test]
fn prepare_apk_reinstall_flag_still_installs_missing_package_without_r() {
    let apk = TempApk::new(&manifest_zip(&axml_v67()));
    let mut prompt = FakePrompt::new(PromptOutcome::No);
    let (result, events, fake) = run_prepare(
        vec![out(Some(0), ""), out(Some(0), "Success\n")],
        Path::new("C:/fake-root"),
        policy(Some(apk.path()), true, false),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: ver(Some(67), Some("3.0.0-beta.2")),
            reinstall: false,
        }
    );
    assert_eq!(
        events[0],
        DeviceEvent::ApkInstallingMissing {
            version: "3.0.0-beta.2".to_string(),
        }
    );
    assert_eq!(fake.call_args()[1], install_args("s1", apk.path(), false));
}

#[test]
fn prepare_apk_skips_when_codes_are_missing_or_zero() {
    let cases: Vec<(Vec<u8>, Vec<FakeReply>, ApkVersion, ApkVersion)> = vec![
        (
            manifest_zip(&simple_manifest(true, None, Some("3.0.0-beta.2"))),
            installed_present_replies(),
            ver(None, Some("3.0.0-beta.2")),
            ver(Some(67), Some("3.0.0-beta.2")),
        ),
        (
            manifest_zip(&simple_manifest(
                true,
                Some((0, TYPE_INT_DEC)),
                Some("3.0.0"),
            )),
            installed_present_replies(),
            ver(Some(0), Some("3.0.0")),
            ver(Some(67), Some("3.0.0-beta.2")),
        ),
        (
            manifest_zip(&axml_v67()),
            vec![
                out(Some(0), "package:/data/app/com.droidextend/base.apk\n"),
                out(Some(0), "versionCode=0\nversionName=0.1\n"),
            ],
            ver(Some(67), Some("3.0.0-beta.2")),
            ver(Some(0), Some("0.1")),
        ),
    ];
    for (apk_bytes, replies, expected_local, expected_installed) in cases {
        let apk = TempApk::new(&apk_bytes);
        let mut prompt = FakePrompt::new(PromptOutcome::Yes);
        let (result, events, fake) = run_prepare(
            replies,
            Path::new("C:/fake-root"),
            policy(Some(apk.path()), false, false),
            &mut prompt,
        );
        let report = expect_report(result);
        assert_eq!(report.outcome, ApkOutcome::SkippedUnknownVersion);
        assert_eq!(report.local, Some(expected_local));
        assert_eq!(report.installed, Some(expected_installed));
        assert_eq!(report.apk_path.as_deref(), Some(apk.path()));
        assert_eq!(events, vec![DeviceEvent::ApkSkipUnknownVersion]);
        assert_eq!(fake.call_args().len(), 2);
        assert!(prompt.offers.is_empty());
    }
}

#[test]
fn prepare_apk_reports_up_to_date_when_codes_are_equal_or_local_is_older() {
    let apk = TempApk::new(&manifest_zip(&axml_v67()));
    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let (result, events, fake) = run_prepare(
        installed_present_replies(),
        Path::new("C:/fake-root"),
        policy(Some(apk.path()), false, false),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(report.outcome, ApkOutcome::UpToDate { installed_code: 67 });
    assert_eq!(report.local, Some(ver(Some(67), Some("3.0.0-beta.2"))));
    assert_eq!(report.installed, Some(ver(Some(67), Some("3.0.0-beta.2"))));
    assert_eq!(report.apk_path.as_deref(), Some(apk.path()));
    assert_eq!(
        events,
        vec![DeviceEvent::ApkUpToDate {
            installed_code: 67,
            installed_name: Some("3.0.0-beta.2".to_string()),
            local_name: Some("3.0.0-beta.2".to_string()),
        }]
    );
    assert_eq!(fake.call_args().len(), 2);
    assert!(prompt.offers.is_empty());

    let apk = TempApk::new(&manifest_zip(&simple_manifest(
        true,
        Some((60, TYPE_INT_DEC)),
        Some("3.0.0-beta.1"),
    )));
    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let (result, events, fake) = run_prepare(
        installed_present_replies(),
        Path::new("C:/fake-root"),
        policy(Some(apk.path()), false, false),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(report.outcome, ApkOutcome::UpToDate { installed_code: 67 });
    assert_eq!(report.local, Some(ver(Some(60), Some("3.0.0-beta.1"))));
    assert_eq!(
        events,
        vec![DeviceEvent::ApkUpToDate {
            installed_code: 67,
            installed_name: Some("3.0.0-beta.2".to_string()),
            local_name: Some("3.0.0-beta.1".to_string()),
        }]
    );
    assert_eq!(fake.call_args().len(), 2);
    assert!(prompt.offers.is_empty());
}

#[test]
fn prepare_apk_asks_before_installing_older_phone_build() {
    let apk = TempApk::new(&manifest_zip(&axml_v68()));
    let mut replies = installed_present_replies();
    replies.push(out(Some(0), "Success\n"));
    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let (result, events, fake) = run_prepare(
        replies,
        Path::new("C:/fake-root"),
        policy(Some(apk.path()), false, false),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: ver(Some(68), Some("3.1.0")),
            reinstall: false,
        }
    );
    assert_eq!(report.local, Some(ver(Some(68), Some("3.1.0"))));
    assert_eq!(report.installed, Some(ver(Some(67), Some("3.0.0-beta.2"))));
    assert_eq!(report.apk_path.as_deref(), Some(apk.path()));
    assert_eq!(
        events,
        vec![
            older_event(),
            installing_event("3.1.0"),
            DeviceEvent::InstallResult {
                ok: true,
                last_line: "Success".to_string(),
            },
        ]
    );
    assert_eq!(prompt.offers, vec![offer()]);
    assert_eq!(
        fake.call_args(),
        vec![
            s(&["-s", "s1", "shell", "pm", "path", DEFAULT_PACKAGE]),
            s(&["-s", "s1", "shell", "dumpsys", "package", DEFAULT_PACKAGE]),
            install_args("s1", apk.path(), false),
        ]
    );
    assert_eq!(
        timeouts(&fake),
        vec![
            Duration::from_secs(20),
            Duration::from_secs(30),
            Duration::from_secs(180),
        ]
    );
}

#[test]
fn prepare_apk_declines_update_when_prompt_says_no() {
    let apk = TempApk::new(&manifest_zip(&axml_v68()));
    let mut prompt = FakePrompt::new(PromptOutcome::No);
    let (result, events, fake) = run_prepare(
        installed_present_replies(),
        Path::new("C:/fake-root"),
        policy(Some(apk.path()), false, false),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(report.outcome, ApkOutcome::UpdateDeclined);
    assert_eq!(report.local, Some(ver(Some(68), Some("3.1.0"))));
    assert_eq!(report.installed, Some(ver(Some(67), Some("3.0.0-beta.2"))));
    assert_eq!(report.apk_path.as_deref(), Some(apk.path()));
    assert_eq!(events, vec![older_event(), DeviceEvent::ApkUpdateDeclined]);
    assert_eq!(prompt.offers, vec![offer()]);
    assert_eq!(fake.call_args().len(), 2);
    assert_eq!(
        timeouts(&fake),
        vec![Duration::from_secs(20), Duration::from_secs(30)]
    );
}

#[test]
fn prepare_apk_timeout_declines_without_approve_on_timeout() {
    let apk = TempApk::new(&manifest_zip(&axml_v68()));
    let mut prompt = FakePrompt::new(PromptOutcome::TimedOut);
    let (result, events, fake) = run_prepare(
        installed_present_replies(),
        Path::new("C:/fake-root"),
        policy(Some(apk.path()), false, false),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(report.outcome, ApkOutcome::UpdateDeclined);
    assert_eq!(events, vec![older_event(), DeviceEvent::ApkUpdateDeclined]);
    assert_eq!(prompt.offers, vec![offer()]);
    assert_eq!(fake.call_args().len(), 2);
}

#[test]
fn prepare_apk_timeout_installs_with_approve_on_timeout() {
    let apk = TempApk::new(&manifest_zip(&axml_v68()));
    let mut replies = installed_present_replies();
    replies.push(out(Some(0), "Success\n"));
    let mut prompt = FakePrompt::new(PromptOutcome::TimedOut);
    let (result, events, fake) = run_prepare(
        replies,
        Path::new("C:/fake-root"),
        policy(Some(apk.path()), false, true),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: ver(Some(68), Some("3.1.0")),
            reinstall: false,
        }
    );
    assert_eq!(
        events,
        vec![
            older_event(),
            installing_event("3.1.0"),
            DeviceEvent::InstallResult {
                ok: true,
                last_line: "Success".to_string(),
            },
        ]
    );
    assert_eq!(prompt.offers, vec![offer()]);
    assert_eq!(fake.call_args().len(), 3);
}

#[test]
fn prepare_apk_prompt_unavailable_reports_prompt_failed() {
    let apk = TempApk::new(&manifest_zip(&axml_v68()));
    let mut prompt = FakePrompt::new(PromptOutcome::Unavailable);
    let (result, events, fake) = run_prepare(
        installed_present_replies(),
        Path::new("C:/fake-root"),
        policy(Some(apk.path()), false, true),
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(report.outcome, ApkOutcome::PromptFailed);
    assert_eq!(report.local, Some(ver(Some(68), Some("3.1.0"))));
    assert_eq!(report.installed, Some(ver(Some(67), Some("3.0.0-beta.2"))));
    assert_eq!(report.apk_path.as_deref(), Some(apk.path()));
    assert_eq!(
        events,
        vec![
            older_event(),
            DeviceEvent::ApkPromptFailed {
                detail: "prompt unavailable".to_string(),
            },
        ]
    );
    assert_eq!(prompt.offers, vec![offer()]);
    assert_eq!(fake.call_args().len(), 2);
}

#[test]
fn prepare_apk_propagates_install_failure_with_hint_and_events() {
    let apk = TempApk::new(&manifest_zip(&axml_v68()));
    let line = "Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]";
    let mut replies = installed_present_replies();
    replies.push(out(Some(1), &format!("{line}\n")));
    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let (result, events, _fake) = run_prepare(
        replies,
        Path::new("C:/fake-root"),
        policy(Some(apk.path()), false, false),
        &mut prompt,
    );
    let failure = expect_failure(result);
    assert_eq!(
        events,
        vec![
            older_event(),
            installing_event("3.1.0"),
            DeviceEvent::InstallResult {
                ok: false,
                last_line: line.to_string(),
            },
            DeviceEvent::InstallHint {
                message: LocalizedMessage::new(STORAGE_ZH, STORAGE_EN),
            },
        ]
    );
    assert_eq!(failure.user.zh, format!("APK 安装失败：{STORAGE_ZH}"));
    assert_eq!(failure.user.en, format!("APK install failed: {STORAGE_EN}"));
    assert_eq!(failure.detail.as_deref(), Some(line));
    assert!(failure.source.is_none());
}

#[test]
fn prepare_apk_propagates_install_failure_without_hint() {
    let dir = TempDir::new("prepare-install-fail");
    dir.write("dist/DroidExtend.apk", &manifest_zip(&axml_v67()));
    let line = "Failure [INSTALL_FAILED_ALREADY_EXISTS]";
    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let (result, events, _fake) = run_prepare(
        vec![out(Some(0), ""), out(Some(1), &format!("{line}\n"))],
        dir.path(),
        ApkPolicy::default(),
        &mut prompt,
    );
    let failure = expect_failure(result);
    assert_eq!(
        events,
        vec![
            DeviceEvent::ApkInstallingMissing {
                version: "3.0.0-beta.2".to_string(),
            },
            DeviceEvent::InstallResult {
                ok: false,
                last_line: line.to_string(),
            },
        ]
    );
    assert_eq!(failure.user, apk_install_failed(line));
    assert_eq!(failure.detail.as_deref(), Some(line));
    assert!(failure.source.is_none());
}

#[test]
fn prepare_apk_maps_query_transport_errors() {
    let apk = TempApk::new(&manifest_zip(&axml_v67()));

    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let (result, events, fake) = run_prepare(
        vec![FakeReply::Timeout],
        Path::new("C:/fake-root"),
        policy(Some(apk.path()), false, false),
        &mut prompt,
    );
    let failure = expect_failure(result);
    assert!(events.is_empty());
    let source = failure.source.expect("timeout should keep its source");
    match &source {
        DxError::Timeout { what, ms } => {
            assert_eq!(*what, "adb");
            assert_eq!(*ms, 20_000);
        }
        other => panic!("expected Timeout, got {other:?}"),
    }
    assert_eq!(failure.user, adb_no_answer(&source.to_string()));
    assert!(failure.detail.is_none());
    assert_eq!(fake.call_args().len(), 1);

    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let (result, events, fake) = run_prepare(
        vec![
            out(Some(0), "package:/data/app/com.droidextend/base.apk\n"),
            FakeReply::Adb("device offline".to_string()),
        ],
        Path::new("C:/fake-root"),
        policy(Some(apk.path()), false, false),
        &mut prompt,
    );
    let failure = expect_failure(result);
    assert!(events.is_empty());
    let source = failure.source.expect("adb error should keep its source");
    match &source {
        DxError::Adb { code, msg } => {
            assert_eq!(*code, None);
            assert_eq!(msg, "device offline");
        }
        other => panic!("expected Adb, got {other:?}"),
    }
    assert_eq!(failure.user, adb_no_answer(&source.to_string()));
    assert!(failure.detail.is_none());
    assert_eq!(fake.call_args().len(), 2);
}

#[test]
fn prepare_apk_maps_query_cancellation_to_prepare_cancelled() {
    let apk = TempApk::new(&manifest_zip(&axml_v67()));
    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let (result, events, fake) = run_prepare(
        vec![FakeReply::Cancelled],
        Path::new("C:/fake-root"),
        policy(Some(apk.path()), false, false),
        &mut prompt,
    );
    let failure = expect_failure(result);
    assert!(events.is_empty());
    assert!(matches!(failure.source, Some(DxError::Cancelled)));
    assert_eq!(failure.user, prepare_cancelled());
    assert_eq!(failure.user.zh, "准备已取消");
    assert_eq!(failure.user.en, "Preparation cancelled");
    assert_eq!(fake.call_args().len(), 1);

    let (adb, fake) = test_adb(installed_present_replies(), Path::new("C:/fake-root"));
    let cancel = CancelToken::new();
    cancel.cancel();
    let sink = CollectingSink::new();
    let failure = prepare_apk(
        &adb,
        "s1",
        &policy(Some(apk.path()), false, false),
        &mut prompt,
        &sink,
        &cancel,
    )
    .expect_err("pre-cancelled prepare should fail");
    assert!(matches!(failure.source, Some(DxError::Cancelled)));
    assert_eq!(failure.user, prepare_cancelled());
    assert!(sink.events().is_empty());
    assert_eq!(fake.call_args().len(), 1);
    assert_eq!(fake.remaining(), 2);
}

#[test]
fn prepare_apk_install_cancellation_uses_cancelled_message() {
    let apk = TempApk::new(&manifest_zip(&axml_v67()));
    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let (result, events, fake) = run_prepare(
        vec![out(Some(0), ""), FakeReply::Cancelled],
        Path::new("C:/fake-root"),
        policy(Some(apk.path()), false, false),
        &mut prompt,
    );
    let failure = expect_failure(result);
    assert!(matches!(failure.source, Some(DxError::Cancelled)));
    assert_eq!(failure.user, cancelled());
    assert_eq!(
        events,
        vec![DeviceEvent::ApkInstallingMissing {
            version: "3.0.0-beta.2".to_string(),
        }]
    );
    assert_eq!(fake.call_args().len(), 2);
}

#[test]
fn prepare_apk_uses_custom_package_for_queries_and_fallback_uninstall() {
    let apk = TempApk::new(&manifest_zip(&axml_v67()));
    let custom = ApkPolicy {
        package: "com.example.custom".to_string(),
        apk_path: Some(apk.path().to_path_buf()),
        reinstall: false,
        approve_on_timeout: false,
    };
    let mut prompt = FakePrompt::new(PromptOutcome::Yes);
    let (result, events, fake) = run_prepare(
        vec![
            out(Some(0), ""),
            out(Some(1), "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]\n"),
            out(Some(0), "Success\n"),
            out(Some(0), "Success\n"),
        ],
        Path::new("C:/fake-root"),
        custom,
        &mut prompt,
    );
    let report = expect_report(result);
    assert_eq!(
        report.outcome,
        ApkOutcome::Installed {
            version: ver(Some(67), Some("3.0.0-beta.2")),
            reinstall: false,
        }
    );
    assert_eq!(
        events,
        vec![
            DeviceEvent::ApkInstallingMissing {
                version: "3.0.0-beta.2".to_string(),
            },
            DeviceEvent::InstallResult {
                ok: true,
                last_line: "Success".to_string(),
            },
        ]
    );
    assert_eq!(
        fake.call_args(),
        vec![
            s(&["-s", "s1", "shell", "pm", "path", "com.example.custom"]),
            install_args("s1", apk.path(), false),
            s(&["-s", "s1", "uninstall", "com.example.custom"]),
            install_args("s1", apk.path(), false),
        ]
    );
    assert_eq!(
        timeouts(&fake),
        vec![
            Duration::from_secs(20),
            Duration::from_secs(180),
            Duration::from_secs(90),
            Duration::from_secs(180),
        ]
    );
}

// ---------------------------------------------------------------------------
// Oracle check against real repository APKs (skipped when absent)
// ---------------------------------------------------------------------------

#[test]
fn reads_repository_apk_versions_when_present() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let apk = root.join("dist/DroidExtend.apk");
    if apk.is_file() {
        assert_eq!(read_apk_version(&apk), ver(Some(75), Some("3.0.0-beta.10")));
        assert_eq!(
            try_read_apk_version(&apk).expect("oracle APK should parse"),
            ver(Some(75), Some("3.0.0-beta.10"))
        );
    } else {
        eprintln!("skipping dist/DroidExtend.apk oracle: file not present");
    }
    let unsigned = root.join("dist/DroidExtend-unsigned.apk");
    if unsigned.is_file() {
        assert_eq!(
            try_read_apk_version(&unsigned).expect("unsigned oracle APK should parse"),
            ver(Some(9), Some("1.5.1"))
        );
    } else {
        eprintln!("skipping dist/DroidExtend-unsigned.apk oracle: file not present");
    }
}
