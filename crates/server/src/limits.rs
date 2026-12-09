//! Validation of player input and rate limits (design 3.6).

use std::collections::VecDeque;
use std::hash::Hash;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use dashmap::DashMap;

use pixelplein_protocol::MAX_CHAT_CHARS;

pub use pixelplein_protocol::auth::{MAX_NAME_CHARS, MIN_NAME_CHARS};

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

/// Gestures (waving, dancing, a face, ...) allowed per [`GESTURE_WINDOW`]. Every
/// gesture goes to everyone in the Plek: without a limit one player could
/// fill the queue of everyone else, and whoever falls behind is dropped.
pub const GESTURE_LIMIT: usize = 5;
/// Window of the gesture limit.
pub const GESTURE_WINDOW: Duration = Duration::from_secs(2);
/// Plekken entered per [`JOIN_WINDOW`]. Coming and going is told to
/// everyone in both Plekken, and a Plek that is not running starts up.
pub const JOIN_LIMIT: usize = 10;
/// Window of the join limit.
pub const JOIN_WINDOW: Duration = Duration::from_secs(10);
/// Messages of any kind one connection may send per [`MESSAGE_WINDOW`].
/// Far above what a player does (walking is 10 a second at most): a
/// client that sends more is broken or flooding, and is closed.
pub const MESSAGE_LIMIT: usize = 60;
/// Window of the message limit.
pub const MESSAGE_WINDOW: Duration = Duration::from_secs(1);

/// Game connections open at once from one address. A family on one
/// router plays together; a script with hundreds of sockets does not.
pub const MAX_CONNECTIONS_PER_IP: usize = 8;

/// Spul changes (place, move, turn, pick up) allowed per [`BUILD_WINDOW`].
pub const BUILD_LIMIT: usize = 10;
/// Window of the build limit.
pub const BUILD_WINDOW: Duration = Duration::from_secs(2);
/// Markt purchases allowed per [`BUY_WINDOW`], apart from building: the
/// client sends a row of quick clicks at most four a second.
pub const BUY_LIMIT: usize = 10;
/// Window of the buy limit.
pub const BUY_WINDOW: Duration = Duration::from_secs(2);
/// Plattegrond lists and settings changes allowed per [`LIST_WINDOW`].
pub const LIST_LIMIT: usize = 5;
/// Window of the list limit.
pub const LIST_WINDOW: Duration = Duration::from_secs(2);
/// "Read up to here" marks per [`READ_WINDOW`]; more are not kept.
pub const READ_LIMIT: usize = 10;
/// Window of the read limit.
pub const READ_WINDOW: Duration = Duration::from_secs(2);
/// New Plekken and door passwords tried per [`SLOW_WINDOW`].
pub const SLOW_LIMIT: usize = 5;
/// Window of the limit on new Plekken and passwords.
pub const SLOW_WINDOW: Duration = Duration::from_secs(30);
/// Invitations to a Plek per [`INVITE_WINDOW`].
pub const INVITE_LIMIT: usize = 5;
/// Window of the invitation limit.
pub const INVITE_WINDOW: Duration = Duration::from_secs(60);
/// Register and login tries allowed per [`AUTH_WINDOW`], per name.
pub const AUTH_LIMIT: usize = 5;
/// Window of the login limit.
pub const AUTH_WINDOW: Duration = Duration::from_secs(60);

/// Tries on the account endpoints allowed per [`AUTH_IP_WINDOW`], per
/// address, whatever name they are for: so one visitor cannot guess one
/// password for many names, or keep the server busy hashing.
pub const AUTH_IP_LIMIT: usize = 30;
/// Window of the account limit per address.
pub const AUTH_IP_WINDOW: Duration = Duration::from_secs(60);
/// New accounts allowed per [`REGISTER_IP_WINDOW`], per address, so one
/// visitor cannot use up [`REGISTER_LIMIT`] for everyone else.
pub const REGISTER_IP_LIMIT: usize = 3;
/// Window of the register limit per address.
pub const REGISTER_IP_WINDOW: Duration = Duration::from_secs(600);
/// Names or addresses whose tries are remembered at once. When that many
/// are busy, new ones wait: forgetting busy ones would wipe their limits.
pub const MAX_LIMITED_KEYS: usize = 100_000;

/// New accounts on the whole server per [`REGISTER_WINDOW`], so one
/// visitor cannot make heaps of accounts under different names.
pub const REGISTER_LIMIT: usize = 20;
/// Window of the register limit.
pub const REGISTER_WINDOW: Duration = Duration::from_secs(600);
/// Reports one player may send per [`REPORT_WINDOW`].
pub const REPORT_LIMIT: usize = 3;
/// Window of the report limit.
pub const REPORT_WINDOW: Duration = Duration::from_secs(60);
/// Drawing messages (a batch of dots on a whiteboard) allowed per
/// [`DRAW_WINDOW`]. A client sends one every 150 ms or so while drawing.
pub const DRAW_LIMIT: usize = 20;
/// Window of the draw limit.
pub const DRAW_WINDOW: Duration = Duration::from_secs(2);
/// The same chat message is allowed this many times per
/// [`REPEAT_WINDOW`]; more is spam.
pub const REPEAT_LIMIT: usize = 2;
/// Window of the repeat limit.
pub const REPEAT_WINDOW: Duration = Duration::from_secs(30);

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

    /// The limit on gestures: 5 per 2 seconds.
    pub fn gesture() -> Self {
        Self::new(GESTURE_LIMIT, GESTURE_WINDOW)
    }

    /// The limit on entering Plekken: 10 per 10 seconds.
    pub fn join() -> Self {
        Self::new(JOIN_LIMIT, JOIN_WINDOW)
    }

    /// The limit on all messages of one connection: 60 a second.
    pub fn messages() -> Self {
        Self::new(MESSAGE_LIMIT, MESSAGE_WINDOW)
    }

    pub fn build() -> Self {
        Self::new(BUILD_LIMIT, BUILD_WINDOW)
    }

    /// De limiet op kopen in de Markt: 10 per 2 seconden.
    pub fn buy() -> Self {
        Self::new(BUY_LIMIT, BUY_WINDOW)
    }

    /// The limit on Plattegrond lists and settings: 5 per 2 seconds.
    pub fn list() -> Self {
        Self::new(LIST_LIMIT, LIST_WINDOW)
    }

    /// The limit on new Plekken, door passwords and drawn floor plans: 5
    /// per 30 seconds.
    pub fn slow() -> Self {
        Self::new(SLOW_LIMIT, SLOW_WINDOW)
    }

    /// The limit on invitations to a Plek: 5 per minute.
    pub fn invite() -> Self {
        Self::new(INVITE_LIMIT, INVITE_WINDOW)
    }

    /// The limit on marking chats read, each a database write: 10 per 2
    /// seconds.
    pub fn read() -> Self {
        Self::new(READ_LIMIT, READ_WINDOW)
    }

    /// The limit on reports: 3 per minute.
    pub fn report() -> Self {
        Self::new(REPORT_LIMIT, REPORT_WINDOW)
    }

    /// The limit on drawing on whiteboards: 20 batches per 2 seconds.
    pub fn draw() -> Self {
        Self::new(DRAW_LIMIT, DRAW_WINDOW)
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

impl RateLimit {
    /// Whether no hit at `now` counts any more: the limit can be forgotten.
    pub fn idle(&self, now: Instant) -> bool {
        self.hits
            .back()
            .is_none_or(|&last| now.saturating_duration_since(last) >= self.window)
    }
}

/// A [`RateLimit`] per key (a name, an address), for at most `cap` keys.
/// Keys whose window has passed are forgotten when room is needed; keys
/// that are still counting are never forgotten, so flooding the map with
/// new keys cannot wipe the limit of another.
#[derive(Debug)]
pub struct KeyedLimits<K: Eq + Hash> {
    max: usize,
    window: Duration,
    cap: usize,
    limits: DashMap<K, RateLimit>,
    last_prune: Mutex<Option<Instant>>,
}

impl<K: Eq + Hash + Clone> KeyedLimits<K> {
    pub fn new(max: usize, window: Duration, cap: usize) -> Self {
        Self {
            max,
            window,
            cap,
            limits: DashMap::new(),
            last_prune: Mutex::new(None),
        }
    }

    /// Records a hit for `key` at `now` if its limit allows it.
    pub fn allow(&self, key: &K, now: Instant) -> bool {
        if let Some(mut limit) = self.limits.get_mut(key) {
            return limit.allow(now);
        }
        if self.limits.len() >= self.cap {
            self.prune(now);
            if self.limits.len() >= self.cap {
                return false;
            }
        }
        self.limits
            .entry(key.clone())
            .or_insert_with(|| RateLimit::new(self.max, self.window))
            .allow(now)
    }

    /// Forgets the keys that are idle, at most once a second.
    fn prune(&self, now: Instant) {
        if let Ok(mut last) = self.last_prune.lock() {
            if last.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(1)) {
                return;
            }
            *last = Some(now);
        }
        self.limits.retain(|_, limit| !limit.idle(now));
    }

    /// Number of keys remembered.
    pub fn len(&self) -> usize {
        self.limits.len()
    }

    pub fn is_empty(&self) -> bool {
        self.limits.is_empty()
    }
}

/// Open connections per address, each held by a [`ConnectionGuard`].
#[derive(Debug, Clone, Default)]
pub struct Connections {
    open: std::sync::Arc<DashMap<std::net::IpAddr, usize>>,
}

impl Connections {
    /// Counts one more connection from `ip`, if fewer than `max` are open.
    pub fn open(&self, ip: std::net::IpAddr, max: usize) -> Option<ConnectionGuard> {
        let mut count = self.open.entry(ip).or_insert(0);
        if *count >= max {
            return None;
        }
        *count += 1;
        drop(count);
        Some(ConnectionGuard {
            ip,
            open: self.open.clone(),
        })
    }

    /// Connections open from `ip`.
    pub fn count(&self, ip: std::net::IpAddr) -> usize {
        self.open.get(&ip).map_or(0, |c| *c)
    }
}

/// One open connection; counted until dropped.
#[derive(Debug)]
pub struct ConnectionGuard {
    ip: std::net::IpAddr,
    open: std::sync::Arc<DashMap<std::net::IpAddr, usize>>,
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.open.remove_if_mut(&self.ip, |_, count| {
            *count = count.saturating_sub(1);
            *count == 0
        });
    }
}

/// Refuses a chat message said more than [`REPEAT_LIMIT`] times in
/// [`REPEAT_WINDOW`], ignoring case and spaces at the ends.
#[derive(Debug, Clone, Default)]
pub struct Repeats {
    said: VecDeque<(Instant, String)>,
}

impl Repeats {
    /// Records `text` at `now` if it is not one time too many.
    pub fn allow(&mut self, now: Instant, text: &str) -> bool {
        while let Some((at, _)) = self.said.front() {
            if now.saturating_duration_since(*at) >= REPEAT_WINDOW {
                self.said.pop_front();
            } else {
                break;
            }
        }
        let text = text.trim().to_lowercase();
        if self.said.iter().filter(|(_, t)| *t == text).count() >= REPEAT_LIMIT {
            return false;
        }
        self.said.push_back((now, text));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn a_flood_of_new_names_does_not_wipe_a_limit() {
        let now = Instant::now();
        let limits = KeyedLimits::new(2, Duration::from_secs(60), 3);
        let target = "bob".to_owned();
        assert!(limits.allow(&target, now));
        assert!(limits.allow(&target, now));
        assert!(!limits.allow(&target, now));
        // Fill the map with other names: the busy ones stay.
        for name in ["a", "b", "c", "d", "e"] {
            limits.allow(&name.to_owned(), now);
        }
        assert!(limits.len() <= 3);
        assert!(!limits.allow(&target, now), "the limit of bob was wiped");
        // Once the window has passed, idle names make room again.
        let later = now + Duration::from_secs(61);
        assert!(limits.allow(&"nieuw".to_owned(), later));
        assert!(limits.allow(&target, later));
    }

    #[test]
    fn connections_are_counted_per_address() {
        let connections = Connections::default();
        let ip: std::net::IpAddr = "203.0.113.9".parse().expect("ip");
        let first = connections.open(ip, 2);
        let second = connections.open(ip, 2);
        assert!(first.is_some() && second.is_some());
        assert!(connections.open(ip, 2).is_none());
        drop(first);
        assert_eq!(connections.count(ip), 1);
        assert!(connections.open(ip, 2).is_some());
        drop(second);
    }

    #[test]
    fn saying_the_same_thing_three_times_is_spam() {
        let mut repeats = Repeats::default();
        let start = Instant::now();
        assert!(repeats.allow(start, "Koop nu!"));
        assert!(repeats.allow(start, "iets anders"));
        assert!(repeats.allow(start, "koop nu! "));
        assert!(!repeats.allow(start, "KOOP NU!"));
        assert!(repeats.allow(start + REPEAT_WINDOW, "koop nu!"));
    }
}
