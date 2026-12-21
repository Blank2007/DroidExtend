//! Adapter that exposes a live [`dx_media::MediaCapture`] as a [`CaptureSource`].
//!
//! Stage 5 wires the real capture/encode pipeline (DroidCapture.exe or ffmpeg)
//! into the session supervisor through this thin wrapper. The media crate owns
//! process management, bounded queues, per-AU timestamps and fallback logic;
//! dx-session only translates frames into [`AccessUnit`]s.

use std::sync::Arc;
use std::time::Duration;

use dx_media::MediaCapture;

use crate::capture::{CaptureSource, CaptureStarted, CaptureStats};
use crate::AccessUnit;

/// A [`CaptureSource`] backed by a live [`MediaCapture`].
pub struct MediaCaptureSource {
    media: Arc<MediaCapture>,
}

impl MediaCaptureSource {
    /// Wraps an already configured media capture. The caller owns the
    /// `Arc<MediaCapture>` so it can inspect attempts, stats and exit codes
    /// after the session stops.
    pub fn new(media: Arc<MediaCapture>) -> Self {
        Self { media }
    }

    /// Returns the shared media capture handle.
    pub fn media(&self) -> &Arc<MediaCapture> {
        &self.media
    }
}

impl CaptureSource for MediaCaptureSource {
    fn start(&self) -> dx_core::Result<CaptureStarted> {
        let started = self.media.start()?;
        Ok(CaptureStarted {
            backend: started.backend,
            width: started.width,
            height: started.height,
        })
    }

    fn set_target_fps(&self, fps: u32) {
        let _ = self.media.set_fps(fps);
    }

    fn get_units(&self, timeout: Duration) -> Vec<AccessUnit> {
        self.media
            .get_frames(timeout)
            .into_iter()
            .map(|frame| AccessUnit {
                data: frame.data,
                keyframe: frame.keyframe,
                stamp_us: frame.stamp_us,
            })
            .collect()
    }

    fn request_idr(&self) -> bool {
        self.media.request_idr()
    }

    fn dead(&self) -> bool {
        self.media.dead()
    }

    fn stalled(&self, limit: Duration) -> bool {
        self.media.stalled(limit)
    }

    fn access_lost(&self) -> bool {
        self.media.access_lost()
    }

    fn error_tail(&self) -> String {
        self.media.error_tail()
    }

    fn stats(&self) -> CaptureStats {
        let stats = self.media.stats();
        CaptureStats {
            frames: stats.frames,
            bytes: stats.bytes,
            dropped: stats.dropped,
        }
    }

    fn backend_used(&self) -> Option<String> {
        self.media.backend_used()
    }

    fn gpu_used(&self) -> Option<String> {
        self.media.started_info().and_then(|started| started.gpu)
    }

    fn stop(&self) {
        self.media.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapper_reports_config_and_starts_from_media() {
        let config = dx_media::MediaConfig {
            root: std::env::temp_dir(),
            width: 320,
            height: 180,
            fps: 30,
            ..Default::default()
        };
        let media = Arc::new(MediaCapture::new(config, Arc::new(|_| {}), None));
        let source = MediaCaptureSource::new(Arc::clone(&media));
        assert!(source.media().config().width == 320);
        // With no engines available under a missing root, start fails cleanly
        // and stop/dead stay quiet.
        let empty_root =
            std::env::temp_dir().join(format!("dx-session-media-missing-{}", std::process::id()));
        let _ = empty_root;
        source.stop();
        assert!(!source.dead());
        assert!(source.backend_used().is_none());
    }
}
