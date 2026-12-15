//! Cross-platform native desktop notifications with per-tab rate limiting.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::models::TabId;

/// Minimum interval between desktop notification banners for the same tab so
/// rapid terminal bells or agent pings don't flood the OS notification center.
const DESKTOP_COOLDOWN: Duration = Duration::from_secs(3);

/// Maximum character length for a desktop notification body.
const MAX_BODY_CHARS: usize = 200;

/// Tracks per-tab desktop notification cooldowns.
#[derive(Default)]
pub struct NotificationThrottler {
    last_sent: HashMap<TabId, Instant>,
}

impl NotificationThrottler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` and records `now` if a desktop notification is allowed for `tab_id`.
    pub fn should_send(&mut self, tab_id: TabId, now: Instant) -> bool {
        if let Some(&prev) = self.last_sent.get(&tab_id)
            && now.duration_since(prev) < DESKTOP_COOLDOWN
        {
            return false;
        }
        self.last_sent.insert(tab_id, now);
        true
    }

    /// Drops tracking state when a tab is closed.
    pub fn remove(&mut self, tab_id: TabId) {
        self.last_sent.remove(&tab_id);
    }
}

/// Strips control characters and truncates `text` to `max_chars` Unicode scalar values.
fn sanitize_notification_text(text: &str, max_chars: usize) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = cleaned.trim();

    let mut chars = trimmed.chars();
    let truncated: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{truncated}…")
    } else {
        truncated
    }
}

/// Dispatches an OS desktop notification via `notify-rust`.
///
/// Intended to be called on a background thread/executor so OS IPC never stalls
/// the GPUI render loop. Errors are logged to stderr rather than surfacing to the UI.
pub fn send_desktop_notification(title: &str, body: &str) {
    let clean_title = sanitize_notification_text(title, 100);
    let clean_body = sanitize_notification_text(body, MAX_BODY_CHARS);
    if clean_body.is_empty() {
        return;
    }

    let mut notif = notify_rust::Notification::new();
    notif
        .summary(&clean_title)
        .body(&clean_body)
        .appname("Switchboard");
    if let Err(err) = notif.show() {
        eprintln!("switchboard: desktop notification failed: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttles_rapid_notifications_per_tab() {
        let mut throttler = NotificationThrottler::new();
        let tab_a = TabId::new();
        let tab_b = TabId::new();
        let t0 = Instant::now();

        assert!(throttler.should_send(tab_a, t0));
        assert!(!throttler.should_send(tab_a, t0 + Duration::from_secs(1)));
        // A different tab is still allowed immediately.
        assert!(throttler.should_send(tab_b, t0 + Duration::from_secs(1)));
        // After cooldown, tab_a is allowed again.
        assert!(throttler.should_send(tab_a, t0 + DESKTOP_COOLDOWN));
    }

    #[test]
    fn remove_clears_tab_cooldown() {
        let mut throttler = NotificationThrottler::new();
        let tab = TabId::new();
        let t0 = Instant::now();

        assert!(throttler.should_send(tab, t0));
        assert!(!throttler.should_send(tab, t0 + Duration::from_secs(1)));
        throttler.remove(tab);
        assert!(throttler.should_send(tab, t0 + Duration::from_secs(1)));
    }

    #[test]
    fn sanitizes_control_chars_and_truncates_long_bodies() {
        assert_eq!(
            sanitize_notification_text("  Build\x07\x1b\ndone\0  ", 50),
            "Build   done"
        );
        let long = "a".repeat(250);
        let sanitized = sanitize_notification_text(&long, 10);
        assert_eq!(sanitized, "aaaaaaaaaa…");
    }
}
