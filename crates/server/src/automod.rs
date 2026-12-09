//! Automatic moderation: the server mutes a player by itself when they
//! keep using words from the filter, keep spamming, or are reported by
//! several players in a short time. A mute holds in every Plek and for
//! private messages, and lasts longer each time it happens again on the
//! same day. Every automatic mute goes into the moderation log, which
//! beheerders read (see [`crate::moderatie`]).

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pixelplein_protocol::UserId;

/// Filtered words allowed per [`FILTER_WINDOW`]; one more mutes.
pub const FILTER_STRIKES: usize = 3;
pub const FILTER_WINDOW: Duration = Duration::from_secs(10 * 60);
/// Messages refused as spam (too fast, the same again) per
/// [`SPAM_WINDOW`]; one more mutes.
pub const SPAM_STRIKES: usize = 4;
pub const SPAM_WINDOW: Duration = Duration::from_secs(2 * 60);
/// Different players reporting the same player within
/// [`REPORT_WINDOW`] that mute them.
pub const REPORT_STRIKES: usize = 3;
pub const REPORT_WINDOW: Duration = Duration::from_secs(30 * 60);
/// The first automatic mute of a day lasts this long; each next one
/// twice as long, up to [`LONGEST_MUTE`].
pub const FIRST_MUTE: Duration = Duration::from_secs(5 * 60);
pub const LONGEST_MUTE: Duration = Duration::from_secs(60 * 60);
/// Automatic mutes are remembered this long to make the next one longer.
pub const MUTE_MEMORY: Duration = Duration::from_secs(24 * 60 * 60);
/// Players whose strikes are remembered at once.
const MAX_RECORDS: usize = 50_000;

/// Why the server muted a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Filter,
    Spam,
    Reports,
}

impl Reason {
    /// The key in the moderation log.
    pub fn key(self) -> &'static str {
        match self {
            Self::Filter => "filter",
            Self::Spam => "spam",
            Self::Reports => "meldingen",
        }
    }
}

/// Something a player did that counts towards a mute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strike {
    /// Said a word from the filter.
    Filter,
    /// A message was refused as spam.
    Spam,
    /// Was reported by `by`.
    Report { by: UserId },
}

/// A mute the server just gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mute {
    pub reason: Reason,
    pub length: Duration,
}

impl Mute {
    /// The length in whole minutes, at least one.
    pub fn minutes(&self) -> u64 {
        self.length.as_secs().div_ceil(60).max(1)
    }
}

#[derive(Debug, Default)]
struct Record {
    filter: VecDeque<Instant>,
    spam: VecDeque<Instant>,
    reports: VecDeque<(Instant, UserId)>,
    muted_until: Option<Instant>,
    /// When earlier automatic mutes started.
    mutes: VecDeque<Instant>,
}

impl Record {
    fn forget_old(&mut self, now: Instant) {
        let old = |at: Instant, window: Duration| now.saturating_duration_since(at) >= window;
        self.filter.retain(|&at| !old(at, FILTER_WINDOW));
        self.spam.retain(|&at| !old(at, SPAM_WINDOW));
        self.reports.retain(|&(at, _)| !old(at, REPORT_WINDOW));
        self.mutes.retain(|&at| !old(at, MUTE_MEMORY));
        if self.muted_until.is_some_and(|until| until <= now) {
            self.muted_until = None;
        }
    }

    fn idle(&self) -> bool {
        self.filter.is_empty()
            && self.spam.is_empty()
            && self.reports.is_empty()
            && self.mutes.is_empty()
            && self.muted_until.is_none()
    }

    fn mute(&mut self, reason: Reason, now: Instant) -> Mute {
        let earlier = u32::try_from(self.mutes.len()).unwrap_or(u32::MAX).min(8);
        let length = FIRST_MUTE
            .saturating_mul(2u32.saturating_pow(earlier))
            .min(LONGEST_MUTE);
        self.mutes.push_back(now);
        self.muted_until = Some(now + length);
        self.filter.clear();
        self.spam.clear();
        self.reports.clear();
        Mute { reason, length }
    }
}

/// The strikes and automatic mutes of every player; shared by all
/// sessions and Plekken.
#[derive(Debug, Clone, Default)]
pub struct Automod {
    records: Arc<Mutex<HashMap<UserId, Record>>>,
}

impl Automod {
    /// How long `user` stays muted, if they are.
    pub fn muted(&self, user: UserId, now: Instant) -> Option<Duration> {
        let records = self.records.lock().ok()?;
        let until = records.get(&user)?.muted_until?;
        (until > now).then(|| until - now)
    }

    /// Counts `strike` against `user`; returns the mute it led to, if
    /// any. A player who is muted already gets no new mute.
    pub fn strike(&self, user: UserId, strike: Strike, now: Instant) -> Option<Mute> {
        let mut records = self.records.lock().ok()?;
        if records.len() >= MAX_RECORDS && !records.contains_key(&user) {
            records.retain(|_, r| {
                r.forget_old(now);
                !r.idle()
            });
            if records.len() >= MAX_RECORDS {
                return None;
            }
        }
        let record = records.entry(user).or_default();
        record.forget_old(now);
        if record.muted_until.is_some() {
            return None;
        }
        let reason = match strike {
            Strike::Filter => {
                record.filter.push_back(now);
                (record.filter.len() >= FILTER_STRIKES).then_some(Reason::Filter)
            }
            Strike::Spam => {
                record.spam.push_back(now);
                (record.spam.len() >= SPAM_STRIKES).then_some(Reason::Spam)
            }
            Strike::Report { by } => {
                if !record.reports.iter().any(|&(_, r)| r == by) {
                    record.reports.push_back((now, by));
                }
                (record.reports.len() >= REPORT_STRIKES).then_some(Reason::Reports)
            }
        }?;
        Some(record.mute(reason, now))
    }

    /// Dempt `user` voor `length`, zoals de AI-moderator doet; een
    /// langere demping die er al is, blijft staan.
    pub fn mute_for(&self, user: UserId, length: Duration, now: Instant) {
        if let Ok(mut records) = self.records.lock() {
            let record = records.entry(user).or_default();
            let until = now + length;
            if record.muted_until.is_none_or(|old| old < until) {
                record.muted_until = Some(until);
            }
        }
    }

    /// Lifts a mute early, as a beheerder can.
    pub fn unmute(&self, user: UserId) {
        if let Ok(mut records) = self.records.lock()
            && let Some(record) = records.get_mut(&user)
        {
            record.muted_until = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOB: UserId = UserId(1);

    #[test]
    fn filtered_words_mute_on_the_third() {
        let automod = Automod::default();
        let now = Instant::now();
        assert_eq!(automod.strike(BOB, Strike::Filter, now), None);
        assert_eq!(automod.strike(BOB, Strike::Filter, now), None);
        let mute = automod.strike(BOB, Strike::Filter, now).expect("mute");
        assert_eq!(mute.reason, Reason::Filter);
        assert_eq!(mute.minutes(), 5);
        assert_eq!(automod.muted(BOB, now), Some(FIRST_MUTE));
        assert_eq!(automod.muted(BOB, now + FIRST_MUTE), None);
    }

    #[test]
    fn strikes_wear_off() {
        let automod = Automod::default();
        let now = Instant::now();
        automod.strike(BOB, Strike::Filter, now);
        automod.strike(BOB, Strike::Filter, now);
        let later = now + FILTER_WINDOW;
        assert_eq!(automod.strike(BOB, Strike::Filter, later), None);
    }

    #[test]
    fn a_second_mute_lasts_twice_as_long() {
        let automod = Automod::default();
        let mut now = Instant::now();
        let mut lengths = Vec::new();
        for _ in 0..6 {
            let mute = (0..SPAM_STRIKES)
                .find_map(|_| automod.strike(BOB, Strike::Spam, now))
                .expect("mute");
            lengths.push(mute.minutes());
            now += mute.length;
        }
        assert_eq!(lengths, [5, 10, 20, 40, 60, 60]);
    }

    #[test]
    fn three_different_reporters_mute() {
        let automod = Automod::default();
        let now = Instant::now();
        let by = |n| Strike::Report { by: UserId(n) };
        assert_eq!(automod.strike(BOB, by(2), now), None);
        // The same reporter again does not count twice.
        assert_eq!(automod.strike(BOB, by(2), now), None);
        assert_eq!(automod.strike(BOB, by(3), now), None);
        let mute = automod.strike(BOB, by(4), now).expect("mute");
        assert_eq!(mute.reason, Reason::Reports);
        // Muted already: no new mute.
        assert_eq!(automod.strike(BOB, by(5), now), None);
        automod.unmute(BOB);
        assert_eq!(automod.muted(BOB, now), None);
    }
}
