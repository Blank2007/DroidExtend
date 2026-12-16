//! Handshake quality note and frame-rate selection helpers.
//!
//! These mirror `Session._quality_note` and `Session._wanted_fps` from the
//! legacy Python host (`host/session.py`).

/// Build the one-line quality note sent in the DXS3 handshake header.
///
/// The phone shows this string in its overlay so the user can tell which
/// encoder and quality the PC picked. The encoder name is mapped to the short
/// label the old host used; unknown non-empty names are kept verbatim and an
/// empty name becomes `?`. The rate control is upper-cased; `VBR` appends
/// ` Q<quality>`, then ` · <bitrate_mbps>Mbps` follows, and a non-empty
/// backend adds ` · <backend>`.
#[must_use]
pub fn quality_note(
    encoder: &str,
    rate_control: &str,
    quality: u32,
    bitrate_mbps: u32,
    backend: Option<&str>,
) -> String {
    let name = match encoder {
        "h264_nvenc" => "NVENC",
        "hevc_nvenc" => "NVENC HEVC",
        "h264_amf" => "AMF",
        "hevc_amf" => "AMF HEVC",
        "libx264" => "x264",
        "libx265" => "x265",
        "" => "?",
        other => other,
    };
    let rc = rate_control.to_uppercase();
    let mut note = format!("{name} {rc}");
    if rc == "VBR" {
        note.push_str(&format!(" Q{quality}"));
    }
    note.push_str(&format!(" · {bitrate_mbps}Mbps"));
    if let Some(backend) = backend {
        if !backend.is_empty() {
            note.push_str(" · ");
            note.push_str(backend);
        }
    }
    note
}

/// Pick the stream frame rate: the user setting, capped by the phone panel.
///
/// Frames the phone cannot decode pile up in the socket and freeze the
/// picture, so the stream runs at `min(cfg_fps, client_hz)`. A phone that never
/// reported its panel rate (`client_hz == 0`) leaves the configured rate
/// untouched, and a zero configured rate is returned as-is.
#[must_use]
pub fn wanted_stream_fps(cfg_fps: u32, client_hz: u32) -> u32 {
    if cfg_fps == 0 || client_hz == 0 {
        cfg_fps
    } else {
        cfg_fps.min(client_hz)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_known_encoders() {
        assert_eq!(
            quality_note("h264_nvenc", "vbr", 20, 40, None),
            "NVENC VBR Q20 · 40Mbps"
        );
        assert_eq!(
            quality_note("hevc_nvenc", "cbr", 20, 40, None),
            "NVENC HEVC CBR · 40Mbps"
        );
        assert_eq!(
            quality_note("h264_amf", "VBR", 18, 25, None),
            "AMF VBR Q18 · 25Mbps"
        );
        assert_eq!(
            quality_note("hevc_amf", "cbr", 20, 40, None),
            "AMF HEVC CBR · 40Mbps"
        );
        assert_eq!(
            quality_note("libx264", "cbr", 20, 12, None),
            "x264 CBR · 12Mbps"
        );
        assert_eq!(
            quality_note("libx265", "vbr", 22, 18, None),
            "x265 VBR Q22 · 18Mbps"
        );
    }

    #[test]
    fn keeps_unknown_and_empty_encoder_names() {
        assert_eq!(
            quality_note("custom_enc", "cbr", 20, 8, None),
            "custom_enc CBR · 8Mbps"
        );
        assert_eq!(quality_note("", "vbr", 20, 8, None), "? VBR Q20 · 8Mbps");
    }

    #[test]
    fn appends_non_empty_backend_only() {
        assert_eq!(
            quality_note("h264_nvenc", "vbr", 20, 40, Some("native")),
            "NVENC VBR Q20 · 40Mbps · native"
        );
        assert_eq!(
            quality_note("h264_nvenc", "vbr", 20, 40, Some("")),
            "NVENC VBR Q20 · 40Mbps"
        );
    }

    #[test]
    fn upper_cases_rate_control() {
        assert_eq!(
            quality_note("h264_nvenc", "cbr", 20, 40, None),
            "NVENC CBR · 40Mbps"
        );
        assert_eq!(
            quality_note("libx264", "Vbr", 16, 10, None),
            "x264 VBR Q16 · 10Mbps"
        );
        assert!(!quality_note("libx264", "cbr", 16, 10, None).contains(" Q"));
    }

    #[test]
    fn wanted_fps_caps_by_panel_and_handles_zero() {
        assert_eq!(wanted_stream_fps(60, 120), 60);
        assert_eq!(wanted_stream_fps(120, 60), 60);
        assert_eq!(wanted_stream_fps(60, 0), 60);
        assert_eq!(wanted_stream_fps(0, 120), 0);
        assert_eq!(wanted_stream_fps(0, 0), 0);
        assert_eq!(wanted_stream_fps(90, 90), 90);
    }
}
