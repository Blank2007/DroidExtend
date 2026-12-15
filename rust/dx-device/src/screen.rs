//! Screen size and orientation parsing plus the matching adb queries.
//!
//! The legacy host derived portrait/landscape from two shell greps and the
//! `wm size` output. The parsing functions here are pure so they can be tested
//! without a device; the [`Adb`] methods run the exact legacy commands.

use std::time::Duration;

use dx_core::DxError;

use crate::adb::Adb;
use crate::transport::CancelToken;

/// Timeout of the `wm size` and screen-orientation shell commands.
const SCREEN_TIMEOUT: Duration = Duration::from_secs(20);
/// Legacy first probe: window displays initial/current line.
const WINDOW_DISPLAYS_GREP: &str = "dumpsys window displays | grep -m2 -E 'init=|cur='";
/// Legacy fallback probe: input surface orientation line.
const SURFACE_ORIENTATION_GREP: &str = "dumpsys input | grep -m1 SurfaceOrientation";

/// Parse the physical screen size from `wm size` output.
///
/// The legacy priority is preserved: `Physical size:` first, then
/// `Override size:`, then any bare `WxH` pair. Once the `Physical size:` label
/// matches, an invalid value such as `0x2400` returns `None` without falling
/// through to the later patterns.
#[must_use]
pub fn parse_physical_size(output: &str) -> Option<(u32, u32)> {
    if let Some(size) = find_labeled_size(output, "Physical size:") {
        return positive(size);
    }
    if let Some(size) = find_labeled_size(output, "Override size:") {
        return positive(size);
    }
    find_bare_size(output).and_then(positive)
}

/// Parse the first `cur=WxH` pair from `dumpsys window displays` output.
///
/// Returns `Some(height > width)` for a non-square screen, `None` for a square
/// first match and `None` when no `cur=` pair exists.
#[must_use]
pub fn parse_screen_portrait_cur(output: &str) -> Option<bool> {
    let mut rest = output;
    while let Some(index) = rest.find("cur=") {
        let after = &rest[index + "cur=".len()..];
        if let Some((width, height)) = parse_compact_dimensions(after) {
            if width == height {
                return None;
            }
            return Some(height > width);
        }
        rest = &rest[index + 1..];
    }
    None
}

/// Parse `SurfaceOrientation: <n>` from `dumpsys input` output.
#[must_use]
pub fn parse_surface_orientation(output: &str) -> Option<u32> {
    const LABEL: &str = "SurfaceOrientation:";
    let mut rest = output;
    while let Some(index) = rest.find(LABEL) {
        let after = rest[index + LABEL.len()..].trim_start();
        if let Some((value, _)) = take_digits(after) {
            return Some(value);
        }
        rest = &rest[index + 1..];
    }
    None
}

/// Combine natural screen size and a SurfaceOrientation value.
///
/// A missing or square natural size, or a missing orientation, yields `None`.
/// Odd orientation values mean the display is rotated by 90/270 degrees, so
/// the portrait flag is the XOR of the natural portrait flag and `orientation % 2 == 1`.
#[must_use]
pub fn screen_portrait_from(natural: Option<(u32, u32)>, orientation: Option<u32>) -> Option<bool> {
    let (width, height) = natural?;
    if width == height {
        return None;
    }
    let orientation = orientation?;
    let natural_portrait = height > width;
    let turned = orientation % 2 == 1;
    Some(natural_portrait != turned)
}

impl Adb {
    /// Return the trimmed raw `wm size` output for `serial` (20s timeout).
    ///
    /// The exit code is ignored; transport errors propagate.
    pub fn display_info(&self, serial: &str, cancel: &CancelToken) -> dx_core::Result<String> {
        if cancel.is_cancelled() {
            return Err(DxError::cancelled());
        }
        let out = self.shell_one(serial, "wm size", SCREEN_TIMEOUT, cancel)?;
        Ok(out.text.trim().to_string())
    }

    /// Parse the physical screen size from `wm size` (20s timeout).
    ///
    /// A non-zero exit code yields `Ok(None)`; transport errors propagate.
    pub fn physical_size(
        &self,
        serial: &str,
        cancel: &CancelToken,
    ) -> dx_core::Result<Option<(u32, u32)>> {
        if cancel.is_cancelled() {
            return Err(DxError::cancelled());
        }
        let out = self.shell_one(serial, "wm size", SCREEN_TIMEOUT, cancel)?;
        if out.code != Some(0) {
            return Ok(None);
        }
        Ok(parse_physical_size(&out.text))
    }

    /// Determine whether the screen is currently in portrait orientation.
    ///
    /// Replicates the legacy two-step probe: first `dumpsys window displays`
    /// (`cur=WxH`), then `dumpsys input` (`SurfaceOrientation:`) combined with
    /// the physical size. Probe failures degrade to `Ok(None)`; cancellation and
    /// invalid input propagate as errors.
    pub fn screen_portrait(
        &self,
        serial: &str,
        cancel: &CancelToken,
    ) -> dx_core::Result<Option<bool>> {
        if cancel.is_cancelled() {
            return Err(DxError::cancelled());
        }
        match self.shell_one(serial, WINDOW_DISPLAYS_GREP, SCREEN_TIMEOUT, cancel) {
            Ok(out) if out.code == Some(0) => {
                if let Some(portrait) = parse_screen_portrait_cur(&out.text) {
                    return Ok(Some(portrait));
                }
            }
            Ok(_) => {}
            Err(error) if is_fatal_screen_error(&error) => return Err(error),
            Err(_) => {}
        }
        if cancel.is_cancelled() {
            return Err(DxError::cancelled());
        }
        let input = match self.shell_one(serial, SURFACE_ORIENTATION_GREP, SCREEN_TIMEOUT, cancel) {
            Ok(out) => out,
            Err(error) if is_fatal_screen_error(&error) => return Err(error),
            Err(_) => return Ok(None),
        };
        if input.code != Some(0) {
            return Ok(None);
        }
        let Some(orientation) = parse_surface_orientation(&input.text) else {
            return Ok(None);
        };
        let natural = match self.physical_size(serial, cancel) {
            Ok(size) => size,
            Err(error) if is_fatal_screen_error(&error) => return Err(error),
            Err(_) => return Ok(None),
        };
        Ok(screen_portrait_from(natural, Some(orientation)))
    }
}

fn is_fatal_screen_error(error: &DxError) -> bool {
    matches!(error, DxError::Cancelled | DxError::InvalidInput(_))
}

fn positive(size: (u32, u32)) -> Option<(u32, u32)> {
    let (width, height) = size;
    if width == 0 || height == 0 {
        None
    } else {
        Some((width, height))
    }
}

fn take_digits(text: &str) -> Option<(u32, &str)> {
    let end = text
        .find(|ch: char| !ch.is_ascii_digit())
        .unwrap_or(text.len());
    if end == 0 {
        return None;
    }
    let value = text[..end].parse::<u32>().ok()?;
    Some((value, &text[end..]))
}

fn parse_size_after_label(after_label: &str) -> Option<(u32, u32)> {
    let rest = after_label.trim_start();
    let (width, rest) = take_digits(rest)?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('x')?;
    let rest = rest.trim_start();
    let (height, _) = take_digits(rest)?;
    Some((width, height))
}

fn find_labeled_size(text: &str, label: &str) -> Option<(u32, u32)> {
    let mut rest = text;
    while let Some(index) = rest.find(label) {
        if let Some(size) = parse_size_after_label(&rest[index + label.len()..]) {
            return Some(size);
        }
        let step = rest[index..].chars().next().map_or(1, char::len_utf8);
        rest = &rest[index + step..];
    }
    None
}

fn parse_bare_size(text: &str) -> Option<(u32, u32)> {
    let (width, rest) = take_digits(text)?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('x')?;
    let rest = rest.trim_start();
    let (height, _) = take_digits(rest)?;
    Some((width, height))
}

fn find_bare_size(text: &str) -> Option<(u32, u32)> {
    for (index, ch) in text.char_indices() {
        if ch.is_ascii_digit() {
            if let Some(size) = parse_bare_size(&text[index..]) {
                return Some(size);
            }
        }
    }
    None
}

fn parse_compact_dimensions(text: &str) -> Option<(u32, u32)> {
    let (width, rest) = take_digits(text)?;
    let rest = rest.strip_prefix('x')?;
    let (height, _) = take_digits(rest)?;
    Some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Arc;

    use crate::adb::AdbConfig;
    use crate::transport::{FakeReply, FakeTransport};

    const SERIAL: &str = "SER123";

    fn output(code: i32, text: &str) -> FakeReply {
        FakeReply::Output {
            code: Some(code),
            text: text.to_string(),
        }
    }

    fn fake_adb(replies: Vec<FakeReply>) -> (Adb, FakeTransport) {
        let transport = FakeTransport::new(replies);
        let adb = Adb::with_transport(
            Arc::new(transport.clone()),
            PathBuf::from("adb.exe"),
            AdbConfig::from_root(PathBuf::from("root")),
        );
        (adb, transport)
    }

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn parse_physical_size_matches_labeled_and_bare_forms() {
        assert_eq!(
            parse_physical_size("Physical size: 1080x2400\n"),
            Some((1080, 2400))
        );
        assert_eq!(
            parse_physical_size("Override size: 720x1600"),
            Some((720, 1600))
        );
        assert_eq!(parse_physical_size("1080x2400"), Some((1080, 2400)));
        assert_eq!(
            parse_physical_size("Physical size: 1440x3200\nOverride size: 720x1600"),
            Some((1440, 3200))
        );
        assert_eq!(
            parse_physical_size("Physical size: 1440x3200\nPhysical size: 1080x2400"),
            Some((1440, 3200))
        );
        assert_eq!(
            parse_physical_size("Override size: 720x1600\nOverride size: 1080x2400"),
            Some((720, 1600))
        );
    }

    #[test]
    fn parse_physical_size_falls_through_only_when_label_does_not_match() {
        assert_eq!(
            parse_physical_size("Physical size: unknown\nOverride size: 720x1600"),
            Some((720, 1600))
        );
        assert_eq!(
            parse_physical_size("Physical size: unknown\n1080x2400"),
            Some((1080, 2400))
        );
        assert_eq!(parse_physical_size("no dimensions here"), None);
        assert_eq!(parse_physical_size(""), None);
    }

    #[test]
    fn parse_physical_size_rejects_zero_without_falling_through() {
        assert_eq!(parse_physical_size("Physical size: 0x2400"), None);
        assert_eq!(
            parse_physical_size("Physical size: 0x2400\nOverride size: 720x1600"),
            None
        );
        assert_eq!(parse_physical_size("Physical size: 1080x0"), None);
        assert_eq!(parse_physical_size("0x2400"), None);
    }

    #[test]
    fn parse_physical_size_handles_whitespace_and_crlf() {
        assert_eq!(
            parse_physical_size("Physical size: \r\n 1080 x 2400\r\n"),
            Some((1080, 2400))
        );
        assert_eq!(
            parse_physical_size("  Override size:\t720\tx\t1600 \n"),
            Some((720, 1600))
        );
        assert_eq!(
            parse_physical_size("  \n 1080 x 2400 \n"),
            Some((1080, 2400))
        );
    }

    #[test]
    fn parse_screen_portrait_cur_uses_first_pair() {
        assert_eq!(
            parse_screen_portrait_cur("cur=1080x2400 init=1080x2400"),
            Some(true)
        );
        assert_eq!(parse_screen_portrait_cur("cur=2400x1080"), Some(false));
        assert_eq!(
            parse_screen_portrait_cur("cur=2400x1080 cur=1080x2400"),
            Some(false)
        );
        assert_eq!(parse_screen_portrait_cur("cur=1080x1080"), None);
        assert_eq!(
            parse_screen_portrait_cur("cur=1080x1080 cur=2400x1080"),
            None
        );
        assert_eq!(
            parse_screen_portrait_cur("init=1080x2400 init=1080x2400"),
            None
        );
        assert_eq!(
            parse_screen_portrait_cur("cur=bad cur=2400x1080"),
            Some(false)
        );
    }

    #[test]
    fn parse_surface_orientation_reads_number() {
        assert_eq!(parse_surface_orientation("SurfaceOrientation: 0"), Some(0));
        assert_eq!(
            parse_surface_orientation("SurfaceOrientation: 3\n"),
            Some(3)
        );
        assert_eq!(
            parse_surface_orientation("junk\nSurfaceOrientation: 12"),
            Some(12)
        );
        assert_eq!(parse_surface_orientation("SurfaceOrientation: none"), None);
        assert_eq!(parse_surface_orientation(""), None);
    }

    #[test]
    fn screen_portrait_from_truth_table() {
        let portrait = Some((1080, 2400));
        let landscape = Some((2400, 1080));
        assert_eq!(screen_portrait_from(portrait, Some(0)), Some(true));
        assert_eq!(screen_portrait_from(portrait, Some(1)), Some(false));
        assert_eq!(screen_portrait_from(portrait, Some(2)), Some(true));
        assert_eq!(screen_portrait_from(portrait, Some(3)), Some(false));
        assert_eq!(screen_portrait_from(landscape, Some(0)), Some(false));
        assert_eq!(screen_portrait_from(landscape, Some(1)), Some(true));
        assert_eq!(screen_portrait_from(portrait, Some(5)), Some(false));
        assert_eq!(screen_portrait_from(portrait, None), None);
        assert_eq!(screen_portrait_from(None, Some(0)), None);
        assert_eq!(screen_portrait_from(Some((1080, 1080)), Some(0)), None);
    }

    #[test]
    fn display_info_trims_output_and_ignores_exit_code() {
        let (adb, transport) = fake_adb(vec![output(0, "  Physical size: 1080x2400 \r\n")]);
        let token = CancelToken::new();
        let text = adb.display_info(SERIAL, &token).expect("display info");
        assert_eq!(text, "Physical size: 1080x2400");
        assert_eq!(
            transport.call_args(),
            vec![args(&["-s", SERIAL, "shell", "wm size"])]
        );
        assert_eq!(transport.calls()[0].timeout, Duration::from_secs(20));

        let (adb, transport) = fake_adb(vec![output(1, "boom")]);
        let text = adb.display_info(SERIAL, &token).expect("nonzero ignored");
        assert_eq!(text, "boom");
        assert_eq!(transport.calls().len(), 1);
    }

    #[test]
    fn display_info_propagates_transport_errors_and_cancel() {
        let (adb, transport) = fake_adb(vec![FakeReply::Timeout]);
        let token = CancelToken::new();
        assert!(matches!(
            adb.display_info(SERIAL, &token).expect_err("timeout"),
            DxError::Timeout { .. }
        ));
        assert_eq!(transport.calls().len(), 1);

        let token = CancelToken::new();
        token.cancel();
        let (adb, transport) = fake_adb(vec![output(0, "Physical size: 1080x2400")]);
        assert!(matches!(
            adb.display_info(SERIAL, &token).expect_err("cancelled"),
            DxError::Cancelled
        ));
        assert!(transport.calls().is_empty());
    }

    #[test]
    fn physical_size_parses_and_handles_nonzero_exit() {
        let (adb, transport) = fake_adb(vec![output(0, "Physical size: 1080x2400\n")]);
        let token = CancelToken::new();
        assert_eq!(
            adb.physical_size(SERIAL, &token).expect("physical size"),
            Some((1080, 2400))
        );
        assert_eq!(
            transport.call_args(),
            vec![args(&["-s", SERIAL, "shell", "wm size"])]
        );
        assert_eq!(transport.calls()[0].timeout, Duration::from_secs(20));

        let (adb, _) = fake_adb(vec![output(1, "error")]);
        assert_eq!(adb.physical_size(SERIAL, &token).expect("nonzero"), None);

        let (adb, _) = fake_adb(vec![FakeReply::Io("spawn failed".into())]);
        assert!(matches!(
            adb.physical_size(SERIAL, &token).expect_err("io"),
            DxError::Io { .. }
        ));
    }

    #[test]
    fn screen_portrait_uses_cur_when_present() {
        let (adb, transport) = fake_adb(vec![output(0, "init=1080x2400 cur=2400x1080")]);
        let token = CancelToken::new();
        assert_eq!(
            adb.screen_portrait(SERIAL, &token).expect("portrait"),
            Some(false)
        );
        assert_eq!(
            transport.call_args(),
            vec![args(&[
                "-s",
                SERIAL,
                "shell",
                "dumpsys window displays | grep -m2 -E 'init=|cur='"
            ])]
        );
        assert_eq!(transport.calls()[0].timeout, Duration::from_secs(20));
    }

    #[test]
    fn screen_portrait_falls_back_to_surface_orientation() {
        let (adb, transport) = fake_adb(vec![
            output(0, "init=1080x2400 init=1080x2400"),
            output(0, "SurfaceOrientation: 1\n"),
            output(0, "Physical size: 1080x2400\n"),
        ]);
        let token = CancelToken::new();
        assert_eq!(
            adb.screen_portrait(SERIAL, &token).expect("fallback"),
            Some(false)
        );
        assert_eq!(
            transport.call_args(),
            vec![
                args(&[
                    "-s",
                    SERIAL,
                    "shell",
                    "dumpsys window displays | grep -m2 -E 'init=|cur='"
                ]),
                args(&[
                    "-s",
                    SERIAL,
                    "shell",
                    "dumpsys input | grep -m1 SurfaceOrientation"
                ]),
                args(&["-s", SERIAL, "shell", "wm size"]),
            ]
        );
        assert!(transport
            .calls()
            .iter()
            .all(|call| call.timeout == Duration::from_secs(20)));
    }

    #[test]
    fn screen_portrait_degrades_to_none_on_probe_failures() {
        let token = CancelToken::new();

        let (adb, transport) = fake_adb(vec![output(1, ""), output(1, "")]);
        assert_eq!(adb.screen_portrait(SERIAL, &token).expect("rc"), None);
        assert_eq!(transport.calls().len(), 2);

        let (adb, transport) = fake_adb(vec![output(0, "init=1080x2400"), output(0, "nothing")]);
        assert_eq!(adb.screen_portrait(SERIAL, &token).expect("missing"), None);
        assert_eq!(transport.calls().len(), 2);

        let (adb, _) = fake_adb(vec![
            output(0, "init=1080x2400"),
            output(0, "SurfaceOrientation: 0"),
            output(1, "error"),
        ]);
        assert_eq!(adb.screen_portrait(SERIAL, &token).expect("wm fail"), None);

        let (adb, _) = fake_adb(vec![
            output(0, "init=1080x2400"),
            output(0, "SurfaceOrientation: 0"),
            output(0, "Physical size: 1080x1080"),
        ]);
        assert_eq!(adb.screen_portrait(SERIAL, &token).expect("square"), None);
    }

    #[test]
    fn screen_portrait_degrades_to_none_on_transport_errors() {
        let token = CancelToken::new();
        let (adb, transport) = fake_adb(vec![FakeReply::Io("boom".into()), output(0, "nothing")]);
        assert_eq!(adb.screen_portrait(SERIAL, &token).expect("io"), None);
        assert_eq!(transport.calls().len(), 2);

        let (adb, transport) = fake_adb(vec![output(0, "init=1080x2400"), FakeReply::Timeout]);
        assert_eq!(adb.screen_portrait(SERIAL, &token).expect("timeout"), None);
        assert_eq!(transport.calls().len(), 2);

        let (adb, _) = fake_adb(vec![
            output(0, "init=1080x2400"),
            output(0, "SurfaceOrientation: 0"),
            FakeReply::Adb("device offline".into()),
        ]);
        assert_eq!(
            adb.screen_portrait(SERIAL, &token).expect("adb error"),
            None
        );
    }

    #[test]
    fn screen_portrait_propagates_cancellation_and_invalid_serial() {
        let token = CancelToken::new();
        token.cancel();
        let (adb, transport) = fake_adb(vec![output(0, "cur=1080x2400")]);
        assert!(matches!(
            adb.screen_portrait(SERIAL, &token).expect_err("pre-cancel"),
            DxError::Cancelled
        ));
        assert!(transport.calls().is_empty());

        let (adb, _) = fake_adb(vec![FakeReply::Cancelled]);
        let token = CancelToken::new();
        assert!(matches!(
            adb.screen_portrait(SERIAL, &token)
                .expect_err("first cancel"),
            DxError::Cancelled
        ));

        let (adb, _) = fake_adb(vec![output(0, "init=1080x2400"), FakeReply::Cancelled]);
        let token = CancelToken::new();
        assert!(matches!(
            adb.screen_portrait(SERIAL, &token)
                .expect_err("second cancel"),
            DxError::Cancelled
        ));

        let (adb, _) = fake_adb(vec![
            output(0, "init=1080x2400"),
            output(0, "SurfaceOrientation: 0"),
            FakeReply::Cancelled,
        ]);
        let token = CancelToken::new();
        assert!(matches!(
            adb.screen_portrait(SERIAL, &token)
                .expect_err("third cancel"),
            DxError::Cancelled
        ));

        let (adb, transport) = fake_adb(Vec::new());
        let token = CancelToken::new();
        assert!(matches!(
            adb.screen_portrait("", &token).expect_err("empty serial"),
            DxError::InvalidInput(_)
        ));
        assert!(transport.calls().is_empty());
    }
}
