//! Pure mode-selection and positioning rules.
//!
//! These are the decisions the old `win_display.py` / `session.py` made around
//! the Win32 calls: which advertised mode a requested size maps to, and where a
//! virtual display is placed relative to the primary monitor.  Keeping them
//! free of Win32 calls makes them cheap to test edge cases against.

use crate::types::{ApplyRequest, DisplayMode, MonitorRow, Position};

/// Pick the advertised mode that best matches a requested size and refresh rate.
///
/// Exact size wins; otherwise the size closest in *area* (log ratio), with the
/// aspect ratio as a tie-breaker.  The refresh rate is then the advertised rate
/// closest to the requested one.  This is what `attach` uses when a stored mode
/// or a caller hint names a resolution the driver does not expose.
pub fn closest_mode(
    modes: &[DisplayMode],
    width: u32,
    height: u32,
    hz: u32,
) -> Option<DisplayMode> {
    let sizes = unique_sizes(modes);
    let want_area = f64::from(width.max(1)) * f64::from(height.max(1));
    let want_aspect = f64::from(width.max(1)) / f64::from(height.max(1));
    let best_size = sizes.into_iter().min_by(|a, b| {
        let ka = size_key(*a, width, height, want_area, want_aspect);
        let kb = size_key(*b, width, height, want_area, want_aspect);
        ka.partial_cmp(&kb).unwrap_or(std::cmp::Ordering::Equal)
    })?;
    pick_rate(modes, best_size, hz)
}

/// Pick the advertised mode for a hint / recommendation.
///
/// Like [`closest_mode`] but preserves the aspect ratio first and the area
/// second, so a 16:10 phone display is not silently turned into a 16:9 one.
pub fn best_mode(modes: &[DisplayMode], width: u32, height: u32, hz: u32) -> Option<DisplayMode> {
    let sizes = unique_sizes(modes);
    let want_area = f64::from(width.max(1)) * f64::from(height.max(1));
    let want_aspect = f64::from(width.max(1)) / f64::from(height.max(1));
    let best_size = sizes.into_iter().min_by(|a, b| {
        let ka = (
            (f64::from(a.0) / f64::from(a.1) - want_aspect).abs(),
            (f64::from(a.0) * f64::from(a.1) - want_area).abs(),
        );
        let kb = (
            (f64::from(b.0) / f64::from(b.1) - want_aspect).abs(),
            (f64::from(b.0) * f64::from(b.1) - want_area).abs(),
        );
        ka.partial_cmp(&kb).unwrap_or(std::cmp::Ordering::Equal)
    })?;
    pick_rate(modes, best_size, hz)
}

fn size_key(
    size: (u32, u32),
    width: u32,
    height: u32,
    want_area: f64,
    want_aspect: f64,
) -> (u8, f64, f64) {
    if size.0 == width && size.1 == height {
        return (0, 0.0, 0.0);
    }
    let area = f64::from(size.0.max(1)) * f64::from(size.1.max(1));
    let aspect = f64::from(size.0.max(1)) / f64::from(size.1.max(1));
    (
        1,
        (area / want_area).ln().abs(),
        (aspect - want_aspect).abs(),
    )
}

fn unique_sizes(modes: &[DisplayMode]) -> Vec<(u32, u32)> {
    let mut sizes: Vec<(u32, u32)> = Vec::new();
    for m in modes {
        if m.width > 0 && m.height > 0 && !sizes.contains(&(m.width, m.height)) {
            sizes.push((m.width, m.height));
        }
    }
    sizes
}

fn pick_rate(modes: &[DisplayMode], size: (u32, u32), hz: u32) -> Option<DisplayMode> {
    let mut rates: Vec<u32> = modes
        .iter()
        .filter(|m| m.width == size.0 && m.height == size.1)
        .map(|m| m.hz)
        .collect();
    if rates.is_empty() {
        return None;
    }
    rates.sort_unstable();
    rates.dedup();
    let want = if hz == 0 { 60 } else { hz };
    let rate = *rates
        .iter()
        .min_by_key(|&&r| (r.abs_diff(want), std::cmp::Reverse(r)))
        .unwrap_or(&rates[0]);
    Some(DisplayMode::new(size.0, size.1, rate))
}

/// Placement of a new display relative to the primary monitor.
///
/// `right`: to the right with its top aligned to the primary's top; `left`: to
/// the left; `above`: above; `below`: below; `custom`: absolute coordinates in
/// the primary screen's space.  `gap` is the number of pixels between edges.
pub fn position_for(
    primary: &MonitorRow,
    width: u32,
    height: u32,
    position: Position,
    gap: i32,
) -> (i32, i32) {
    let w = width as i32;
    let h = height as i32;
    match position {
        Position::Right => (primary.rect.right.saturating_add(gap), primary.rect.top),
        Position::Left => (
            primary.rect.left.saturating_sub(w).saturating_sub(gap),
            primary.rect.top,
        ),
        Position::Above => (
            primary.rect.left,
            primary.rect.top.saturating_sub(h).saturating_sub(gap),
        ),
        Position::Below => (primary.rect.left, primary.rect.bottom.saturating_add(gap)),
        Position::Custom(x, y) => (x, y),
    }
}

/// Resolve placement for a request, defaulting to the right of the primary.
pub fn apply_position(primary: &MonitorRow, req: &ApplyRequest) -> (i32, i32) {
    position_for(
        primary,
        req.width,
        req.height,
        req.position.clone(),
        req.gap,
    )
}

/// The primary monitor among live monitors, or the first one when none is flagged.
pub fn primary_monitor(live: &[MonitorRow]) -> Option<&MonitorRow> {
    live.iter().find(|m| m.primary).or_else(|| live.first())
}

/// Choose ``mirror`` target: the requested monitor name if it is live, else the primary.
pub fn mirror_target(live: &[MonitorRow], wanted: Option<&str>) -> Option<MonitorRow> {
    if let Some(name) = wanted {
        if let Some(found) = live.iter().find(|m| m.name.eq_ignore_ascii_case(name)) {
            return Some(found.clone());
        }
    }
    primary_monitor(live).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::DesktopRect;

    fn modes(list: &[(u32, u32, u32)]) -> Vec<DisplayMode> {
        list.iter()
            .map(|&(w, h, hz)| DisplayMode::new(w, h, hz))
            .collect()
    }

    fn primary() -> MonitorRow {
        MonitorRow {
            name: "DISPLAY1".to_string(),
            desc: "NVIDIA".to_string(),
            id: "PCI\\VEN_10DE".to_string(),
            primary: true,
            monitor: "BOE0D55".to_string(),
            rect: DesktopRect {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1600,
                width: 2560,
                height: 1600,
                hz: 300,
            },
        }
    }

    #[test]
    fn exact_size_and_rate_is_preferred() {
        let list = modes(&[(1920, 1080, 60), (1920, 1080, 120), (2560, 1600, 60)]);
        assert_eq!(
            closest_mode(&list, 1920, 1080, 120),
            Some(DisplayMode::new(1920, 1080, 120))
        );
        assert_eq!(
            best_mode(&list, 1920, 1080, 120),
            Some(DisplayMode::new(1920, 1080, 120))
        );
    }

    #[test]
    fn closest_mode_matches_area_first_best_mode_matches_aspect_first() {
        let list = modes(&[(1600, 2560, 60), (2560, 1600, 60), (1920, 1080, 60)]);
        // Requesting 2136x3200 (same aspect as 1600x2560) picks the closest area.
        assert_eq!(
            closest_mode(&list, 2136, 3200, 60),
            Some(DisplayMode::new(1600, 2560, 60))
        );
        // A 16:10 request near 16:9 area prefers the 16:10 mode in best_mode,
        // while closest_mode ranks area first and therefore takes 1920x1080
        // (2.07 Mpx vs 2.5 Mpx requested) over 2560x1600 (4.10 Mpx), exactly
        // like win_display._closest_mode in the Python host.
        assert_eq!(
            best_mode(&list, 2000, 1250, 60),
            Some(DisplayMode::new(2560, 1600, 60))
        );
        assert_eq!(
            closest_mode(&list, 2000, 1250, 60),
            Some(DisplayMode::new(1920, 1080, 60))
        );
    }

    #[test]
    fn refresh_rate_picks_nearest_advertised_rate() {
        let list = modes(&[
            (1920, 1080, 30),
            (1920, 1080, 60),
            (1920, 1080, 120),
            (1920, 1080, 144),
        ]);
        assert_eq!(closest_mode(&list, 1920, 1080, 90).map(|m| m.hz), Some(120));
        assert_eq!(closest_mode(&list, 1920, 1080, 0).map(|m| m.hz), Some(60));
    }

    #[test]
    fn empty_or_zero_modes_never_panic() {
        assert!(closest_mode(&[], 1920, 1080, 60).is_none());
        assert!(best_mode(&[], 1920, 1080, 60).is_none());
        let zeros = modes(&[(0, 0, 60)]);
        assert!(closest_mode(&zeros, 1920, 1080, 60).is_none());
    }

    #[test]
    fn positions_sit_adjacent_to_primary() {
        let p = primary();
        assert_eq!(position_for(&p, 1920, 1080, Position::Right, 0), (2560, 0));
        assert_eq!(position_for(&p, 1920, 1080, Position::Left, 0), (-1920, 0));
        assert_eq!(position_for(&p, 1920, 1080, Position::Above, 0), (0, -1080));
        assert_eq!(position_for(&p, 1920, 1080, Position::Below, 0), (0, 1600));
        assert_eq!(
            position_for(&p, 1920, 1080, Position::Custom(100, -50), 0),
            (100, -50)
        );
        assert_eq!(position_for(&p, 1920, 1080, Position::Right, 12), (2572, 0));
    }

    #[test]
    fn mirror_target_falls_back_to_primary() {
        let live = vec![primary()];
        assert_eq!(
            mirror_target(&live, Some("DISPLAY7")).map(|m| m.name),
            Some("DISPLAY1".to_string())
        );
        assert_eq!(
            mirror_target(&live, Some("DISPLAY1")).map(|m| m.name),
            Some("DISPLAY1".to_string())
        );
        assert!(mirror_target(&[], None).is_none());
    }
}
