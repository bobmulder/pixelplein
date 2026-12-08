//! Validation of player input and rate limits (design 3.6).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use pixelplein_protocol::MAX_CHAT_CHARS;

/// Shortest guest name, in characters.
pub const MIN_NAME_CHARS: usize = 3;
/// Longest guest name, in characters.
pub const MAX_NAME_CHARS: usize = 16;

/// Chat messages allowed per [`CHAT_WINDOW`].
pub const CHAT_LIMIT: usize = 5;
/// Window of the chat limit.
pub const CHAT_WINDOW: Duration = Duration::from_secs(5);
/// `WalkTo` requests allowed per [`WALK_WINDOW`].
pub const WALK_LIMIT: usize = 10;
/// Window of the walk limit.
pub const WALK_WINDOW: Duration = Duration::from_secs(1);
/// Appearance changes allowed per [`APPEARANCE_WINDOW`]. Clients wait a
/// moment after the last click in the editor before they send one.
pub const APPEARANCE_LIMIT: usize = 5;
/// Window of the appearance limit.
pub const APPEARANCE_WINDOW: Duration = Duration::from_secs(2);

/// Spul changes (place, move, turn, pick up) allowed per [`BUILD_WINDOW`].
pub const BUILD_LIMIT: usize = 10;
/// Window of the build limit.
pub const BUILD_WINDOW: Duration = Duration::from_secs(2);

/// Checks a guest name: 3 to 16 characters from `A-Z a-z 0-9 _ -`.
pub fn valid_guest_name(name: &str) -> bool {
    let len = name.chars().count();
    (MIN_NAME_CHARS..=MAX_NAME_CHARS).contains(&len)
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Cleans a chat message: drops control characters and trims spaces.
/// Returns `None` if nothing is left or it is longer than
/// [`MAX_CHAT_CHARS`].
pub fn clean_chat(text: &str) -> Option<String> {
    let cleaned: String = text.chars().filter(|c| !c.is_control()).collect();
    let cleaned = cleaned.trim();
    let len = cleaned.chars().count();
    (1..=MAX_CHAT_CHARS)
        .contains(&len)
        .then(|| cleaned.to_owned())
}

/// A sliding-window rate limit: at most `max` hits in any `window`.
#[derive(Debug, Clone)]
pub struct RateLimit {
    max: usize,
    window: Duration,
    hits: VecDeque<Instant>,
}

impl RateLimit {
    pub fn new(max: usize, window: Duration) -> Self {
        Self {
            max,
            window,
            hits: VecDeque::with_capacity(max),
        }
    }

    /// The chat limit from the design: 5 messages per 5 seconds.
    pub fn chat() -> Self {
        Self::new(CHAT_LIMIT, CHAT_WINDOW)
    }

    /// The walk limit from the design: 10 requests per second.
    pub fn walk() -> Self {
        Self::new(WALK_LIMIT, WALK_WINDOW)
    }

    /// The limit on appearance changes: 5 per 2 seconds.
    pub fn appearance() -> Self {
        Self::new(APPEARANCE_LIMIT, APPEARANCE_WINDOW)
    }

    pub fn build() -> Self {
        Self::new(BUILD_LIMIT, BUILD_WINDOW)
    }

    /// Records a hit at `now` if the limit allows it. A refused hit is not
    /// counted, so a player who keeps trying is not locked out longer.
    pub fn allow(&mut self, now: Instant) -> bool {
        while let Some(&oldest) = self.hits.front() {
            if now.saturating_duration_since(oldest) >= self.window {
                self.hits.pop_front();
            } else {
                break;
            }
        }
        if self.hits.len() < self.max {
            self.hits.push_back(now);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guest_names() {
        for ok in ["Bob", "tegel_fan", "A-1", "abcdefghijklmnop"] {
            assert!(valid_guest_name(ok), "{ok}");
        }
        for bad in ["", "ab", "abcdefghijklmnopq", "met spatie", "émile", "a.b"] {
            assert!(!valid_guest_name(bad), "{bad}");
        }
    }

    #[test]
    fn chat_is_cleaned_and_limited() {
        assert_eq!(clean_chat("  hoi\n"), Some("hoi".into()));
        assert_eq!(clean_chat("a\u{7}b"), Some("ab".into()));
        assert_eq!(clean_chat("   "), None);
        assert_eq!(clean_chat(""), None);
        let max = "é".repeat(MAX_CHAT_CHARS);
        assert_eq!(clean_chat(&max), Some(max.clone()));
        assert_eq!(clean_chat(&format!("{max}x")), None);
    }

    #[test]
    fn rate_limit_slides() {
        let start = Instant::now();
        let mut limit = RateLimit::new(2, Duration::from_secs(1));
        assert!(limit.allow(start));
        assert!(limit.allow(start + Duration::from_millis(100)));
        assert!(!limit.allow(start + Duration::from_millis(500)));
        // The first hit has left the window, the second has not.
        assert!(limit.allow(start + Duration::from_millis(1000)));
        assert!(!limit.allow(start + Duration::from_millis(1050)));
        assert!(limit.allow(start + Duration::from_millis(1100)));
    }

    #[test]
    fn design_limits() {
        let now = Instant::now();
        let mut chat = RateLimit::chat();
        assert_eq!((0..10).filter(|_| chat.allow(now)).count(), 5);
        let mut walk = RateLimit::walk();
        assert_eq!((0..20).filter(|_| walk.allow(now)).count(), 10);
    }
}
