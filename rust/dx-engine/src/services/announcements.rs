//! Announcement service: GitHub repository announcements through `dx-update`.
//!
//! The service owns the cache, visibility filtering (expiry + version range)
//! and the read state. `announcements_check` blocks while it fetches (bounded
//! by the `dx-update` fetch budget) and always answers with the current
//! `AnnouncementsState`: a failed fetch keeps the previous items and reports
//! the diagnostic through `last_error`, mirroring the UI behaviour.
//!
//! Read state is stored per announcement id (`read`); unknown ids in
//! `announcements_read` are ignored as documented by the protocol.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use dx_core::clock::now_unix_ms;
use dx_engine_protocol::{AnnouncementItem, AnnouncementLevel, AnnouncementsState, Event};
use dx_update::announce;

use super::settings::SettingsService;
use super::Core;

/// Localized announcement data cached by the service.
struct AnnState {
    items: Vec<announce::Item>,
    seen: BTreeMap<String, String>,
    fetched_at_ms: Option<u64>,
    last_check_ms: Option<u64>,
    last_error: Option<String>,
}

/// Announcement service.
pub struct AnnouncementService {
    core: Arc<Core>,
    settings: Arc<SettingsService>,
    state: Mutex<AnnState>,
}

/// Maps the `dx-update` severity onto the protocol enum.
fn map_level(level: announce::Level) -> AnnouncementLevel {
    match level {
        announce::Level::Info => AnnouncementLevel::Info,
        announce::Level::Important => AnnouncementLevel::Important,
        announce::Level::Warning => AnnouncementLevel::Warning,
    }
}

/// Empty strings become `None` in the DTO.
fn non_empty(text: &str) -> Option<String> {
    if text.trim().is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

/// Maps one visible `dx-update` item onto the protocol DTO.
fn map_item(item: &announce::Item, seen: &BTreeMap<String, String>) -> AnnouncementItem {
    AnnouncementItem {
        id: item.id.clone(),
        level: map_level(item.level),
        title: item.title.clone(),
        title_en: non_empty(&item.title_en),
        body: item.body.clone(),
        body_en: non_empty(&item.body_en),
        link: item.link.clone(),
        link_text: non_empty(&item.link_text),
        link_text_en: non_empty(&item.link_text_en),
        published_at: item.published_at.clone(),
        pinned: item.pinned,
        read: seen.contains_key(&item.id),
    }
}

impl AnnouncementService {
    /// Creates the service and loads the cached items and read state.
    #[must_use]
    pub fn new(core: Arc<Core>, settings: Arc<SettingsService>) -> Self {
        let data_dir = core.data_dir();
        let (items, fetched_at_ms) = match announce::load_cached_items(&data_dir) {
            Some((items, fetched_at)) => (items, Some(fetched_at.saturating_mul(1000))),
            None => (Vec::new(), None),
        };
        let stored = announce::read_state(&data_dir);
        let last_check_ms = if stored.last_check > 0 {
            Some(stored.last_check.saturating_mul(1000))
        } else {
            None
        };
        let last_error = non_empty(&stored.last_error);
        Self {
            core,
            settings,
            state: Mutex::new(AnnState {
                items,
                seen: stored.seen,
                fetched_at_ms,
                last_check_ms,
                last_error,
            }),
        }
    }

    /// Builds the protocol state from the cached items and read state.
    #[must_use]
    pub fn state(&self) -> AnnouncementsState {
        let guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let today = announce::today_utc();
        let visible = announce::visible(&guard.items, super::VERSION, &today);
        let items: Vec<AnnouncementItem> = visible
            .iter()
            .map(|item| map_item(item, &guard.seen))
            .collect();
        let unseen = items.iter().filter(|item| !item.read).count() as u32;
        AnnouncementsState {
            enabled: self.settings.current().check_announcements,
            items,
            unseen,
            last_check_ms: guard.last_check_ms,
            last_error: guard.last_error.clone(),
            fetched_at_ms: guard.fetched_at_ms,
        }
    }

    /// Fetches the repository announcements and updates the cache/read state.
    ///
    /// Blocking (bounded by the `dx-update` fetch budget). Never fails: a
    /// failed fetch keeps the previous items and records `last_error`.
    pub fn check(&self) -> AnnouncementsState {
        let outcome = announce::fetch();
        let now_ms = now_unix_ms();
        let now_secs = now_ms / 1000;
        let data_dir = self.core.data_dir();
        {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            guard.last_check_ms = Some(now_ms);
            if outcome.ok {
                if let Some(payload) = &outcome.payload {
                    let _ = announce::save_cache(&data_dir, &outcome.source, payload, now_secs);
                }
                guard.fetched_at_ms = Some(now_ms);
                guard.last_error = None;
                guard.items = outcome.items;
                let ids: Vec<String> = guard.items.iter().map(|item| item.id.clone()).collect();
                let today = announce::today_utc();
                let mut persisted = announce::State {
                    seen: guard.seen.clone(),
                    last_check: now_secs,
                    last_error: String::new(),
                };
                announce::prune_seen(&mut persisted, &ids, &today);
                guard.seen = persisted.seen.clone();
                let _ = announce::save_state(&data_dir, &persisted);
                self.core.logs().info(&format!(
                    "announcements updated: {} item(s)",
                    guard.items.len()
                ));
            } else {
                guard.last_error = Some(outcome.error.replace(['\r', '\n'], " "));
                let state = announce::State {
                    seen: guard.seen.clone(),
                    last_check: now_secs,
                    last_error: guard.last_error.clone().unwrap_or_default(),
                };
                let _ = announce::save_state(&data_dir, &state);
                self.core.logs().warn(&format!(
                    "announcement check failed: {}",
                    guard.last_error.as_deref().unwrap_or("-")
                ));
            }
        }
        let state = self.state();
        self.core.bump_rev();
        self.core
            .publish(Event::AnnouncementsChanged(Box::new(state.clone())));
        state
    }

    /// Marks the given announcement ids as read. Unknown ids are ignored.
    pub fn read(&self, ids: &[String]) -> AnnouncementsState {
        let mut changed = 0u32;
        let data_dir = self.core.data_dir();
        {
            let mut guard = self.state.lock().unwrap_or_else(|p| p.into_inner());
            for id in ids {
                let known = guard.items.iter().any(|item| &item.id == id);
                if known {
                    let mut persisted = announce::State {
                        seen: guard.seen.clone(),
                        last_check: guard.last_check_ms.unwrap_or(0) / 1000,
                        last_error: guard.last_error.clone().unwrap_or_default(),
                    };
                    if announce::mark_read(&mut persisted, id) {
                        guard.seen = persisted.seen;
                        changed += 1;
                    }
                }
            }
            if changed > 0 {
                let state = announce::State {
                    seen: guard.seen.clone(),
                    last_check: guard.last_check_ms.unwrap_or(0) / 1000,
                    last_error: guard.last_error.clone().unwrap_or_default(),
                };
                let _ = announce::save_state(&data_dir, &state);
            }
        }
        if changed > 0 {
            self.core
                .logs()
                .info(&format!("announcements marked read: {changed} item(s)"));
            let state = self.state();
            self.core.bump_rev();
            self.core
                .publish(Event::AnnouncementsChanged(Box::new(state.clone())));
            return state;
        }
        self.state()
    }
}
