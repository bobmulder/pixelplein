//! Sound effects (design 2.2): short synth sounds made in code, with a
//! button to turn them off.
//!
//! There are no sound files. Every sound is a handful of notes and noise
//! bursts ([`recipe`]) that [`synth`] turns into samples when the game
//! starts; [`wav`] wraps them in a WAV file in memory for Bevy's audio
//! player. That keeps the sounds our own, as with the pictures (design
//! 1.1, rule 5).
//!
//! What makes a sound: a line of chat, entering a plek, the doorbell, a
//! private message or a Buur request, buying, placing and picking up
//! spul, a lamp or a dice, switching on the coffee machine, the stove, the
//! shower or the fountain, the start and end of Kleurvlak, Stoelendans and the Quiz, and a refusal
//! from the server.
//!
//! Music ([`Tune`]): while a jukebox or a record player in the plek is on,
//! its own tune plays over and over, softly ([`music`]). [`sound_for`] maps server messages to sounds; chat
//! comes from [`ChatSaid`], so it also sounds offline.
//!
//! The button **Geluid aan / Geluid uit** at the top left turns all of it
//! off and on; the choice is remembered in the browser.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy::audio::{
    AudioPlayer, AudioSink, AudioSinkPlayback, AudioSource, PlaybackSettings, Volume,
};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use pixelplein_protocol::{
    DICE_ROLLING, ErrorCode, Interaction, KleurvlakPhase, QuizPhase, ServerMsg, StoelendansPhase,
};
use pixelplein_tekst::Tekst;

use crate::net::Incoming;
use crate::palette;
use crate::room::{self, ChatSaid, RoomSpul, SaidKind};
use crate::ui_hit::{ButtonClicked, UiHitPlugin};

/// Samples per second. Plenty for little synth sounds, and small.
pub const SAMPLE_RATE: u32 = 22_050;

/// Loudness of every sound, on top of the player's own volume.
const VOLUME: f32 = 0.5;

/// Every sound in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Sound {
    /// Someone said something.
    Chat,
    /// Someone shouted.
    Roep,
    /// Someone whispered.
    Fluister,
    /// We are in a (new) plek.
    Deur,
    /// Someone rings at the door of a plek we may open.
    Bel,
    /// A private message, a Buur request or a ruil request.
    Bericht,
    /// Bought something, finished a ruil or got the daily bonus.
    Kopen,
    /// Spul was put down or moved.
    Plaatsen,
    /// Spul was picked up.
    Oppakken,
    /// A lamp or other switch.
    Klik,
    /// A dice is rolling.
    Dobbel,
    /// The coffee machine starts: a gurgle and a hiss.
    Koffie,
    /// The stove goes on: a sizzle.
    Sissen,
    /// The shower runs.
    Douche,
    /// The fountain starts to splash.
    Klater,
    /// Kleurvlak is about to start.
    Aftellen,
    /// Kleurvlak is over.
    Einde,
    /// The server said no.
    Fout,
    /// Someone jumps off the springplank: the board wobbles.
    Boing,
    /// Someone lands in the water.
    Plons,
    /// A score card goes up.
    Kaartje,
    /// A jump scored high.
    Applaus,
}

impl Sound {
    pub const ALL: [Sound; 22] = [
        Sound::Chat,
        Sound::Roep,
        Sound::Fluister,
        Sound::Deur,
        Sound::Bel,
        Sound::Bericht,
        Sound::Kopen,
        Sound::Plaatsen,
        Sound::Oppakken,
        Sound::Klik,
        Sound::Dobbel,
        Sound::Koffie,
        Sound::Sissen,
        Sound::Douche,
        Sound::Klater,
        Sound::Aftellen,
        Sound::Einde,
        Sound::Fout,
        Sound::Boing,
        Sound::Plons,
        Sound::Kaartje,
        Sound::Applaus,
    ];

    /// Shortest time between two of the same sound, in seconds, so a busy
    /// plek does not turn into a buzz.
    pub fn min_gap(self) -> f64 {
        match self {
            Sound::Chat | Sound::Fluister => 0.12,
            Sound::Plaatsen | Sound::Oppakken | Sound::Klik => 0.08,
            _ => 0.25,
        }
    }
}

/// The shape of a tone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wave {
    Sine,
    Triangle,
    /// A square with its sharpest edge taken off: warmer than a pure one.
    Square,
    /// White noise; the frequency is ignored.
    Noise,
    /// Gedempte ruis: witte ruis door een eenvoudig laagdoorlaatfilter,
    /// doffer, als door een muur. De frequentie telt niet.
    DofRuis,
}

/// One note of a sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    /// When it starts, in seconds from the start of the sound.
    pub at: f32,
    /// How long it lasts, in seconds.
    pub len: f32,
    /// Pitch at the start and at the end, in Hz; it glides in between.
    pub from_hz: f32,
    pub to_hz: f32,
    pub wave: Wave,
    /// Loudness, 0 to 1.
    pub gain: f32,
}

const fn note(at: f32, len: f32, from_hz: f32, to_hz: f32, wave: Wave, gain: f32) -> Note {
    Note {
        at,
        len,
        from_hz,
        to_hz,
        wave,
        gain,
    }
}

// A few pitches (equal temperament, A4 = 440 Hz).
const C5: f32 = 523.25;
const E5: f32 = 659.26;
const G5: f32 = 783.99;
const A5: f32 = 880.0;
const B5: f32 = 987.77;
const C6: f32 = 1046.5;
const E6: f32 = 1318.5;
const G6: f32 = 1568.0;

/// The notes that make up `sound`.
pub fn recipe(sound: Sound) -> Vec<Note> {
    use Wave::*;
    match sound {
        Sound::Chat => vec![note(0.0, 0.07, A5, B5, Triangle, 0.5)],
        Sound::Roep => vec![
            note(0.0, 0.08, E5, A5, Square, 0.35),
            note(0.07, 0.12, A5, A5, Square, 0.3),
        ],
        Sound::Fluister => vec![
            note(0.0, 0.06, E6, E6, Sine, 0.18),
            note(0.0, 0.05, 0.0, 0.0, Noise, 0.04),
        ],
        Sound::Deur => vec![
            note(0.0, 0.16, C5, C5, Triangle, 0.5),
            note(0.11, 0.26, G5, G5, Triangle, 0.5),
        ],
        Sound::Bel => vec![
            // Ding-dong, each with a soft octave above it like a real bell.
            note(0.0, 0.45, E5, E5, Sine, 0.55),
            note(0.0, 0.3, E5 * 2.0, E5 * 2.0, Sine, 0.12),
            note(0.4, 0.6, C5, C5, Sine, 0.55),
            note(0.4, 0.4, C5 * 2.0, C5 * 2.0, Sine, 0.12),
        ],
        Sound::Bericht => vec![
            note(0.0, 0.09, B5, B5, Sine, 0.45),
            note(0.08, 0.18, E6, E6, Sine, 0.45),
        ],
        Sound::Kopen => vec![
            note(0.0, 0.006, 0.0, 0.0, Noise, 0.2),
            note(0.0, 0.07, C6, C6, Square, 0.25),
            note(0.06, 0.24, G6, G6, Square, 0.22),
        ],
        Sound::Plaatsen => vec![
            note(0.0, 0.11, 190.0, 80.0, Sine, 0.8),
            note(0.0, 0.025, 0.0, 0.0, Noise, 0.12),
        ],
        Sound::Oppakken => vec![note(0.0, 0.08, 320.0, 620.0, Sine, 0.6)],
        Sound::Klik => vec![
            note(0.0, 0.012, 0.0, 0.0, Noise, 0.35),
            note(0.0, 0.025, 1800.0, 1500.0, Square, 0.12),
        ],
        Sound::Dobbel => (0..6)
            .flat_map(|i| {
                let at = i as f32 * 0.055;
                let hz = 700.0 + 130.0 * ((i * 5) % 6) as f32;
                [
                    note(at, 0.02, 0.0, 0.0, Noise, 0.3),
                    note(at, 0.03, hz, hz * 0.8, Triangle, 0.25),
                ]
            })
            .collect(),
        Sound::Koffie => {
            // Bubbles that rise, then steam.
            let mut notes: Vec<Note> = (0..5)
                .map(|i| {
                    let at = i as f32 * 0.09;
                    let hz = 260.0 + 70.0 * ((i * 3) % 5) as f32;
                    note(at, 0.07, hz, hz * 1.6, Sine, 0.45)
                })
                .collect();
            notes.push(note(0.4, 0.6, 0.0, 0.0, Noise, 0.12));
            notes
        }
        Sound::Sissen => vec![
            note(0.0, 0.9, 0.0, 0.0, Noise, 0.14),
            note(0.0, 0.05, 1200.0, 900.0, Square, 0.08),
        ],
        Sound::Douche => (0..4)
            .map(|i| note(i as f32 * 0.25, 0.4, 0.0, 0.0, Noise, 0.1))
            .collect(),
        Sound::Klater => (0..7)
            .map(|i| {
                let at = i as f32 * 0.13;
                let hz = 900.0 + 260.0 * ((i * 4) % 7) as f32;
                note(at, 0.06, hz, hz * 0.6, Sine, 0.3)
            })
            .collect(),
        Sound::Aftellen => vec![
            note(0.0, 0.1, G5, G5, Triangle, 0.4),
            note(0.18, 0.1, G5, G5, Triangle, 0.4),
            note(0.36, 0.22, C6, C6, Triangle, 0.45),
        ],
        Sound::Einde => vec![
            note(0.0, 0.1, C5, C5, Triangle, 0.45),
            note(0.09, 0.1, E5, E5, Triangle, 0.45),
            note(0.18, 0.1, G5, G5, Triangle, 0.45),
            note(0.27, 0.35, C6, C6, Triangle, 0.5),
        ],
        Sound::Fout => vec![
            note(0.0, 0.1, 233.0, 220.0, Square, 0.25),
            note(0.12, 0.16, 196.0, 185.0, Square, 0.25),
        ],
        Sound::Boing => vec![
            // The board springs: a pitch that wobbles up and settles.
            note(0.0, 0.09, 140.0, 330.0, Sine, 0.6),
            note(0.08, 0.09, 330.0, 220.0, Sine, 0.5),
            note(0.16, 0.12, 220.0, 280.0, Sine, 0.35),
            note(0.0, 0.015, 0.0, 0.0, Noise, 0.15),
        ],
        Sound::Plons => vec![
            // A deep plop, then the water falling back.
            note(0.0, 0.14, 260.0, 70.0, Sine, 0.8),
            note(0.0, 0.08, 0.0, 0.0, Noise, 0.35),
            note(0.08, 0.5, 0.0, 0.0, Noise, 0.16),
            note(0.18, 0.05, 1400.0, 900.0, Sine, 0.12),
            note(0.3, 0.05, 1700.0, 1100.0, Sine, 0.1),
        ],
        Sound::Kaartje => vec![
            note(0.0, 0.02, 0.0, 0.0, Noise, 0.25),
            note(0.01, 0.06, E6, G6, Triangle, 0.2),
        ],
        Sound::Applaus => (0..14)
            .map(|i| {
                // Claps at uneven moments, loudest in the middle.
                let at = i as f32 * 0.055 + 0.013 * ((i * 7) % 5) as f32;
                let gain = 0.12 + 0.05 * ((i * 3) % 4) as f32;
                note(at, 0.03, 0.0, 0.0, Noise, gain)
            })
            .collect(),
    }
}

/// How long `notes` last together, in seconds.
pub fn length(notes: &[Note]) -> f32 {
    notes.iter().map(|n| n.at + n.len).fold(0.0, f32::max)
}

/// Loudness over the life of a note: a quick rise, then a fall that
/// reaches zero exactly at the end, so a note never clicks.
fn envelope(t: f32, len: f32) -> f32 {
    const ATTACK: f32 = 0.004;
    if t < 0.0 || t >= len {
        return 0.0;
    }
    let attack = ATTACK.min(len / 2.0);
    if t < attack {
        t / attack
    } else {
        let fall = 1.0 - (t - attack) / (len - attack);
        fall * fall
    }
}

/// A small fixed noise source, so a sound is the same every time.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        // xorshift32
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// Samples of `notes` at [`SAMPLE_RATE`], between -1 and 1.
pub fn synth(notes: &[Note]) -> Vec<f32> {
    let rate = SAMPLE_RATE as f32;
    // One sample of silence at the end, so the last one is zero.
    let total = (length(notes) * rate).ceil() as usize + 1;
    let mut out = vec![0.0f32; total];
    let mut noise = Noise(0x9E37_79B9);
    for n in notes {
        let start = (n.at * rate).round() as usize;
        let count = (n.len * rate).round() as usize;
        let mut phase = 0.0f32;
        let mut dof = 0.0f32;
        for i in 0..count {
            let Some(slot) = out.get_mut(start + i) else {
                break;
            };
            let t = i as f32 / rate;
            let hz = n.from_hz + (n.to_hz - n.from_hz) * (t / n.len);
            phase = (phase + hz / rate).fract();
            let value = match n.wave {
                Wave::Sine => (phase * std::f32::consts::TAU).sin(),
                Wave::Triangle => 1.0 - 4.0 * (phase - 0.5).abs(),
                Wave::Square => {
                    // A square through a soft clip: rounder edges.
                    ((phase * std::f32::consts::TAU).sin() * 3.0).tanh() * 0.8
                }
                Wave::Noise => noise.next(),
                Wave::DofRuis => {
                    dof += (noise.next() - dof) * 0.18;
                    dof * 2.6
                }
            };
            *slot += value * n.gain * envelope(t, n.len);
        }
    }
    for sample in &mut out {
        *sample = (*sample * VOLUME).clamp(-1.0, 1.0);
    }
    if let Some(last) = out.last_mut() {
        *last = 0.0;
    }
    out
}

/// A mono 16-bit PCM WAV file of `samples` at `rate`.
pub fn wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // size of this chunk
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes()); // bytes per second
    out.extend_from_slice(&2u16.to_le_bytes()); // bytes per frame
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

/// What we know when choosing a sound for a server message.
#[derive(Debug, Default, Clone)]
pub struct Context<'a> {
    /// The spul in the plek, to tell a lamp from a dice.
    pub spul: Option<&'a RoomSpul>,
    /// The Kleurvlak phase before this message.
    pub kleurvlak: KleurvlakPhase,
    /// De fase van Stoelendans voor dit bericht.
    pub stoelendans: StoelendansPhase,
    /// De fase van de Quiz voor dit bericht.
    pub quiz: QuizPhase,
}

/// The sound a server message makes, if any. Chat is left out: it comes
/// from [`ChatSaid`] (see [`chat_sound`]).
pub fn sound_for(msg: &ServerMsg, cx: &Context) -> Option<Sound> {
    match msg {
        ServerMsg::RoomSnapshot { .. } => Some(Sound::Deur),
        ServerMsg::Doorbell { .. } => Some(Sound::Bel),
        ServerMsg::BellAnswer { open: false, .. } => Some(Sound::Fout),
        ServerMsg::PrivateMsg { .. }
        | ServerMsg::BuurRequested { .. }
        | ServerMsg::Invited { .. }
        | ServerMsg::RuilAsked { .. }
        | ServerMsg::PluimGekregen { .. } => Some(Sound::Bericht),
        ServerMsg::Bought { .. } | ServerMsg::RuilDone { .. } => Some(Sound::Kopen),
        ServerMsg::Wallet { bonus, .. } if *bonus > 0 => Some(Sound::Kopen),
        ServerMsg::ItemPlaced { .. } | ServerMsg::ItemMoved { .. } => Some(Sound::Plaatsen),
        ServerMsg::ItemRemoved { .. } => Some(Sound::Oppakken),
        ServerMsg::ItemChanged { id, state } => {
            let def = cx
                .spul
                .and_then(|spul| spul.defs.get(&id.0))
                .and_then(|key| crate::spul::catalogue().get(key));
            match def.map(|d| (d.interaction, d.base())) {
                Some((Interaction::Dice, _)) if *state == DICE_ROLLING => Some(Sound::Dobbel),
                Some((Interaction::Dice, _)) => None,
                Some((Interaction::Toggle, key)) if *state != 0 => Some(switch_on_sound(key)),
                // A piano plays its tune instead (see [`piano_tune`]).
                Some((Interaction::Play(_), "piano")) => None,
                _ => Some(Sound::Klik),
            }
        }
        ServerMsg::Dived { .. } => Some(Sound::Boing),
        ServerMsg::ScoreCard { .. } => Some(Sound::Kaartje),
        ServerMsg::Kleurvlak { game } if game.phase != cx.kleurvlak => match game.phase {
            KleurvlakPhase::Countdown => Some(Sound::Aftellen),
            KleurvlakPhase::Result => Some(Sound::Einde),
            KleurvlakPhase::Waiting | KleurvlakPhase::Playing => None,
        },
        ServerMsg::Stoelendans { game } if game.phase != cx.stoelendans => match game.phase {
            StoelendansPhase::Countdown => Some(Sound::Aftellen),
            StoelendansPhase::Result => Some(Sound::Einde),
            _ => None,
        },
        ServerMsg::Quiz { game } if game.phase != cx.quiz => match game.phase {
            QuizPhase::Countdown => Some(Sound::Aftellen),
            QuizPhase::Result => Some(Sound::Einde),
            _ => None,
        },
        ServerMsg::Error { code, .. } => match code {
            // Part of connecting, not something the player did.
            ErrorCode::BadToken | ErrorCode::BadName => None,
            _ => Some(Sound::Fout),
        },
        _ => None,
    }
}

/// The sound of switching on spul of kind `key`.
pub fn switch_on_sound(key: &str) -> Sound {
    match key {
        "koffiemachine" => Sound::Koffie,
        "fornuis" | "openhaard" => Sound::Sissen,
        "douche" => Sound::Douche,
        "fontein" => Sound::Klater,
        _ => Sound::Klik,
    }
}

/// The sound of water spul that starts to run because someone stepped in
/// (a shower) or lay down in it (a bath); `None` for other spul.
pub fn water_sound(key: &str) -> Option<Sound> {
    match pixelplein_protocol::split_colour(key).0 {
        "douche" => Some(Sound::Douche),
        "bad" => Some(Sound::Klater),
        _ => None,
    }
}

/// Water spul that is running now, with its sound.
fn running_water(spul: &RoomSpul) -> BTreeMap<u64, Sound> {
    spul.defs
        .iter()
        .filter(|&(&id, _)| spul.state(id) != 0)
        .filter_map(|(&id, key)| water_sound(key).map(|sound| (id, sound)))
        .collect()
}

/// A shower or bath sounds when it starts to run. They run on the screen
/// only (see `avatar::use_by_standing`), so no message from the server
/// says so.
fn water_sounds(
    spul: Res<RoomSpul>,
    mut was: Local<BTreeMap<u64, Sound>>,
    mut play: MessageWriter<PlaySound>,
) {
    if !spul.is_changed() {
        return;
    }
    let now = running_water(&spul);
    for (id, &sound) in &now {
        if !was.contains_key(id) {
            play.write(PlaySound(sound));
        }
    }
    *was = now;
}

/// Songs on a jukebox: each use plays the next, then it is off again.
pub const JUKEBOX_SONGS: u8 = 4;
/// Records on a record player.
pub const RECORDS: u8 = 3;
/// Tunes a piano plays, one per use.
pub const PIANO_TUNES: u8 = 4;

/// Records ("platen") you buy on the Markt and lay on a jukebox: catalogue
/// key `plaat-1` and on. Each is its own song, made by [`plaat_recipe`].
pub const PLATEN: u8 = 8;

/// The record number (0 and up) of catalogue key `key`, if it is one.
pub fn plaat_number(key: &str) -> Option<u8> {
    let n: u8 = key.strip_prefix("plaat-")?.parse().ok()?;
    (1..=PLATEN).contains(&n).then(|| n - 1)
}

/// Music: songs that play over and over while a jukebox, record player or
/// arcade cabinet is on, and the short tunes of a piano.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tune {
    /// Record `n` from the Markt, on a jukebox: goes before everything
    /// else, as someone chose it.
    Plaat(u8),
    /// Song `n` of the jukebox: bright and bouncy, with a bass line.
    Jukebox(u8),
    /// Record `n`: slower, with crackle, like an old record.
    Platenspeler(u8),
    /// Quick bleeps from an arcade cabinet.
    Arcade,
    /// Tune `n` of a piano, played once.
    Piano(u8),
    /// A wood fire crackling softly, under the music, while an open
    /// fireplace or a campfire burns.
    Vuur,
}

impl Tune {
    /// Every tune.
    pub fn all() -> Vec<Tune> {
        let mut all: Vec<Tune> = (0..JUKEBOX_SONGS).map(Tune::Jukebox).collect();
        all.extend((0..RECORDS).map(Tune::Platenspeler));
        all.push(Tune::Arcade);
        all.extend((0..PIANO_TUNES).map(Tune::Piano));
        all.extend((0..PLATEN).map(Tune::Plaat));
        all.push(Tune::Vuur);
        all
    }

    /// The tune that spul of kind `key` in `state` plays over and over,
    /// if it plays one.
    pub fn of(key: &str, state: u8) -> Option<Tune> {
        let n = state.checked_sub(1)?;
        match key {
            "jukebox" => Some(Tune::Jukebox(n % JUKEBOX_SONGS)),
            "platenspeler" => Some(Tune::Platenspeler(n % RECORDS)),
            "arcadekast" => Some(Tune::Arcade),
            _ => None,
        }
    }

    /// Whether it plays over and over, rather than once.
    pub fn loops(self) -> bool {
        !matches!(self, Tune::Piano(_))
    }
}

/// A pitch `semitones` above middle C.
fn pitch(semitones: i32) -> f32 {
    261.63 * 2f32.powf(semitones as f32 / 12.0)
}

/// Notes from `(beat, beats, semitones above middle C)`.
fn line(notes: &[(f32, f32, i32)], beat: f32, wave: Wave, gain: f32) -> Vec<Note> {
    let hz: Vec<(f32, f32, f32)> = notes
        .iter()
        .map(|&(at, len, s)| (at, len, pitch(s)))
        .collect();
    melody(&hz, beat, wave, gain)
}

/// A bass of one pattern per bar: `pattern` is `(beat, semitones above the
/// root)`, the roots are semitones above middle C.
fn bass(
    roots: &[i32],
    bar: f32,
    pattern: &[(f32, i32)],
    beat: f32,
    wave: Wave,
    gain: f32,
) -> Vec<Note> {
    let notes: Vec<(f32, f32, i32)> = roots
        .iter()
        .enumerate()
        .flat_map(|(i, &root)| {
            pattern
                .iter()
                .map(move |&(at, up)| (i as f32 * bar + at, 1.0, root + up))
        })
        .collect();
    line(&notes, beat, wave, gain)
}

/// A soft tick on every off-beat of `beats` beats.
fn ticks(beats: usize, beat: f32, gain: f32) -> Vec<Note> {
    (0..beats)
        .map(|i| note((i as f32 + 0.5) * beat, 0.02, 0.0, 0.0, Wave::Noise, gain))
        .collect()
}

/// Hoe het haardvuur klinkt. Bob koos uit drie voorstellen (zie de
/// pagina "Haardvuur kiezen"); wisselen is deze ene regel.
const VUUR: VuurSoort = VuurSoort::Knisper;

/// De drie voorstellen voor het geluid van een haardvuur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum VuurSoort {
    /// Tikjes vlak na elkaar, gedempt en met wat hout eronder (Bobs keuze:
    /// "A maar dan iets doffer").
    Knisper,
    /// Korte buitjes tikjes met stiltes ertussen en een zachte gloed.
    Knetter,
    /// Losse zachte tikjes met tussenpozen: het zachtst.
    Smeulend,
}

/// Een vaste reeks getallen tussen 0 en 1, zodat het vuur elke keer
/// hetzelfde klinkt.
struct Vonken(u32);

impl Vonken {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 % 10_000) as f32 / 10_000.0
    }
}

/// Een tikje: heel kort ruis, met soms een zacht houtig plofje eronder.
fn tik(notes: &mut Vec<Note>, at: f32, loud: f32, len: f32, plof: Option<f32>) {
    tik_met(notes, Wave::Noise, at, loud, len, plof);
}

fn tik_met(notes: &mut Vec<Note>, ruis: Wave, at: f32, loud: f32, len: f32, plof: Option<f32>) {
    notes.push(note(at, len, 0.0, 0.0, ruis, loud));
    if let Some(hz) = plof {
        notes.push(note(at, 0.03, hz, hz * 0.6, Wave::Sine, loud * 0.6));
    }
}

/// Acht seconden haardvuur, zoals [`VUUR`] zegt; het speelt in een lus.
fn fire() -> Vec<Note> {
    fire_of(VUUR)
}

fn fire_of(soort: VuurSoort) -> Vec<Note> {
    let mut notes = Vec::new();
    match soort {
        VuurSoort::Knisper => {
            let mut r = Vonken(0xA11C_E5ED);
            let mut at = 0.02;
            while at < 7.9 {
                let groot = r.next() < 0.12;
                let loud = if groot { 0.1 } else { 0.025 + r.next() * 0.055 };
                let len = 0.003 + r.next() * 0.004;
                let plof = groot.then(|| 95.0 + r.next() * 45.0);
                tik_met(&mut notes, Wave::DofRuis, at, loud, len, plof);
                at += 0.03 + r.next() * r.next() * 0.25;
            }
        }
        VuurSoort::Knetter => {
            let mut r = Vonken(0xBEEF_0123);
            notes.extend((0..16).map(|i| note(i as f32 * 0.5, 0.5, 0.0, 0.0, Wave::Noise, 0.006)));
            let mut at = 0.1;
            while at < 7.6 {
                // Een knetterbuitje: een paar snelle tikjes achter elkaar.
                let n = 2 + (r.next() * 5.0) as usize;
                let mut t = at;
                for _ in 0..n {
                    let loud = 0.04 + r.next() * 0.1;
                    tik(&mut notes, t, loud, 0.002 + r.next() * 0.003, None);
                    t += 0.008 + r.next() * 0.03;
                }
                if r.next() < 0.25 {
                    let plof = Some(120.0 + r.next() * 50.0);
                    tik(&mut notes, t + 0.05, 0.13, 0.004, plof);
                }
                at = t + 0.12 + r.next() * 0.5;
            }
        }
        VuurSoort::Smeulend => {
            let mut r = Vonken(0x5EED_4242);
            notes.extend((0..16).map(|i| note(i as f32 * 0.5, 0.5, 0.0, 0.0, Wave::Noise, 0.01)));
            let mut at = 0.15;
            while at < 7.8 {
                let loud = 0.025 + r.next() * 0.05;
                let plof = (r.next() < 0.3).then(|| 90.0 + r.next() * 50.0);
                tik(&mut notes, at, loud, 0.002 + r.next() * 0.002, plof);
                at += 0.15 + r.next() * 0.55;
            }
        }
    }
    notes
}

/// Whether a fire burns in the plek: an open fireplace or a campfire on.
pub fn fire_burns(spul: &RoomSpul) -> bool {
    spul.defs.iter().any(|(id, key)| {
        matches!(
            pixelplein_protocol::split_colour(key).0,
            "openhaard" | "kampvuur"
        ) && spul.state(*id) > 0
    })
}

/// The entity playing the crackle of a fire, while one burns.
#[derive(Resource, Default)]
pub struct Fire(pub Option<Entity>);

/// Marks the entity that plays the crackle of a fire.
#[derive(Component, Debug)]
pub struct FirePlayer;

/// How loud a fire crackles: under the music.
const FIRE_VOLUME: f32 = 0.5;

/// Starts or stops the crackle of a fire to match the spul in the plek.
fn fire_sound(
    spul: Res<RoomSpul>,
    on: Res<SoundOn>,
    bank: Res<TuneBank>,
    mut playing: ResMut<Fire>,
    mut commands: Commands,
) {
    if !spul.is_changed() && !on.is_changed() {
        return;
    }
    let wanted = on.0 && fire_burns(&spul);
    if wanted == playing.0.is_some() {
        return;
    }
    if let Some(entity) = playing.0.take() {
        commands.entity(entity).despawn();
    }
    if wanted {
        let mut player = commands.spawn(FirePlayer);
        if let Some(handle) = bank.0.get(&Tune::Vuur) {
            player.insert((
                AudioPlayer(handle.clone()),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(FIRE_VOLUME)),
            ));
        }
        playing.0 = Some(player.id());
    }
}

/// Crackle of an old record over `secs` seconds.
fn crackle(secs: f32) -> Vec<Note> {
    let n = (secs / 0.51) as usize;
    (0..n)
        .map(|i| note(0.13 + i as f32 * 0.51, 0.01, 0.0, 0.0, Wave::Noise, 0.12))
        .collect()
}

/// Notes from a list of `(beat, beats, hz)`, `beat` seconds a beat.
fn melody(line: &[(f32, f32, f32)], beat: f32, wave: Wave, gain: f32) -> Vec<Note> {
    line.iter()
        .filter(|(_, _, hz)| *hz > 0.0)
        .map(|&(at, len, hz)| note(at * beat, len * beat * 0.92, hz, hz, wave, gain))
        .collect()
}

/// How record `n` goes: tempo (seconds a beat), the roots of its eight
/// chords (semitones above middle C), minor or major, the wave of the
/// tune, the bass pattern and a seed for the tune itself.
struct Plaat {
    beat: f32,
    roots: [i32; 8],
    minor: bool,
    lead: Wave,
    bass: &'static [(f32, i32)],
    seed: u32,
}

const PLATEN_SPEC: [Plaat; PLATEN as usize] = [
    // 1 Zomer op het Plein: bright and bouncy.
    Plaat {
        beat: 0.22,
        roots: [0, 5, 7, 0, 9, 5, 7, 7],
        minor: false,
        lead: Wave::Square,
        bass: &[(0.0, 0), (1.0, 7), (2.0, 12), (3.0, 7)],
        seed: 11,
    },
    // 2 Neonnacht: minor, quick, with a jumping bass.
    Plaat {
        beat: 0.19,
        roots: [9, 5, 0, 7, 9, 5, 0, 4],
        minor: true,
        lead: Wave::Square,
        bass: &[
            (0.0, 0),
            (0.5, 12),
            (1.0, 0),
            (1.5, 12),
            (2.0, 0),
            (2.5, 12),
            (3.0, 0),
            (3.5, 12),
        ],
        seed: 23,
    },
    // 3 Regen op het Raam: slow and soft.
    Plaat {
        beat: 0.34,
        roots: [2, 7, 0, 9, 2, 7, 0, 0],
        minor: false,
        lead: Wave::Sine,
        bass: &[(0.0, 0), (2.0, 7)],
        seed: 37,
    },
    // 4 Knopenkoorts: a boogie.
    Plaat {
        beat: 0.21,
        roots: [0, 0, 5, 0, 7, 5, 0, 7],
        minor: false,
        lead: Wave::Triangle,
        bass: &[(0.0, 0), (1.0, 4), (2.0, 7), (3.0, 9)],
        seed: 41,
    },
    // 5 Zandkastelen: easy, swaying.
    Plaat {
        beat: 0.27,
        roots: [5, 0, 7, 9, 5, 0, 7, 7],
        minor: false,
        lead: Wave::Triangle,
        bass: &[(0.0, 0), (1.5, 7), (2.0, 12)],
        seed: 53,
    },
    // 6 Late Lounge: minor and slow.
    Plaat {
        beat: 0.31,
        roots: [2, 7, 0, 5, 2, 10, 9, 9],
        minor: true,
        lead: Wave::Sine,
        bass: &[(0.0, 0), (1.0, 7), (2.5, 10)],
        seed: 67,
    },
    // 7 Pixelpolka: oom-pah.
    Plaat {
        beat: 0.2,
        roots: [0, 7, 7, 0, 0, 7, 7, 0],
        minor: false,
        lead: Wave::Square,
        bass: &[(0.0, 0), (2.0, 7)],
        seed: 71,
    },
    // 8 Ruimtewandeling: spacey, minor.
    Plaat {
        beat: 0.29,
        roots: [9, 9, 5, 5, 0, 0, 7, 4],
        minor: true,
        lead: Wave::Sine,
        bass: &[(0.0, 0), (0.75, 7), (1.5, 12), (3.0, 7)],
        seed: 89,
    },
];

/// The notes of record `n`: eight bars of four beats, twice (the second
/// time an octave up), over a bass and soft ticks. The tune is made from
/// the chord tones with a little random walk, the same every time.
pub fn plaat_recipe(n: u8) -> Vec<Note> {
    let spec = &PLATEN_SPEC[usize::from(n % PLATEN)];
    let third = if spec.minor { 3 } else { 4 };
    let mut seed = spec.seed.wrapping_mul(2_654_435_761);
    let mut next = move |below: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % below.max(1)
    };
    // One phrase of eight bars, sung twice: the second an octave up.
    let mut phrase = Vec::new();
    for (bar, &root) in spec.roots.iter().enumerate() {
        let chord = [root, root + third, root + 7, root + 12];
        let mut at = 0.0;
        while at < 4.0 {
            let len = [0.5_f32, 1.0, 1.0, 1.5, 2.0][next(5) as usize].min(4.0 - at);
            let tone = chord[next(4) as usize] + 12;
            // A rest now and then, never on the first beat.
            if at == 0.0 || next(6) != 0 {
                phrase.push((bar as f32 * 4.0 + at, len, tone));
            }
            at += len;
        }
    }
    let mut lead: Vec<(f32, f32, i32)> = phrase.clone();
    lead.extend(phrase.iter().map(|&(at, len, s)| (at + 32.0, len, s + 12)));
    let mut notes = line(&lead, spec.beat, spec.lead, 0.16);
    let roots: Vec<i32> = spec
        .roots
        .iter()
        .chain(&spec.roots)
        .map(|r| r - 24)
        .collect();
    notes.extend(bass(
        &roots,
        4.0,
        spec.bass,
        spec.beat,
        Wave::Triangle,
        0.38,
    ));
    notes.extend(ticks(64, spec.beat, 0.05));
    notes
}

/// The notes of `tune`, one round; it is played over and over.
pub fn tune_recipe(tune: Tune) -> Vec<Note> {
    use Wave::*;
    // Pitches for the tunes.
    const C3: f32 = 130.81;
    const F3: f32 = 174.61;
    const G3: f32 = 196.0;
    const A3: f32 = 220.0;
    const C4: f32 = 261.63;
    const D4: f32 = 293.66;
    const E4: f32 = 329.63;
    const F4: f32 = 349.23;
    const G4: f32 = 392.0;
    const A4: f32 = 440.0;
    const D5: f32 = 587.33;
    const BOOGIE: [(f32, i32); 4] = [(0.0, 0), (1.0, 4), (2.0, 7), (3.0, 9)];
    match tune {
        Tune::Plaat(n) => plaat_recipe(n),
        Tune::Vuur => fire(),
        Tune::Jukebox(0) => {
            // Four bars of four beats.
            let beat = 0.25;
            let mut notes = melody(
                &[
                    (0.0, 1.0, C5),
                    (1.0, 0.5, E5),
                    (1.5, 0.5, G5),
                    (2.0, 1.0, A5),
                    (3.0, 1.0, G5),
                    (4.0, 1.0, F4 * 2.0),
                    (5.0, 0.5, A5),
                    (5.5, 0.5, G5),
                    (6.0, 2.0, E5),
                    (8.0, 1.0, D5),
                    (9.0, 0.5, E5),
                    (9.5, 0.5, F4 * 2.0),
                    (10.0, 1.0, G5),
                    (11.0, 1.0, E5),
                    (12.0, 1.0, D5),
                    (13.0, 1.0, B5),
                    (14.0, 2.0, C5),
                ],
                beat,
                Square,
                0.22,
            );
            let bass: Vec<(f32, f32, f32)> = [C3, F3, G3, C3]
                .iter()
                .enumerate()
                .flat_map(|(bar, &root)| {
                    let at = bar as f32 * 4.0;
                    [
                        (at, 1.0, root),
                        (at + 1.0, 1.0, root * 1.5),
                        (at + 2.0, 1.0, root * 2.0),
                        (at + 3.0, 1.0, root * 1.5),
                    ]
                })
                .collect();
            notes.extend(melody(&bass, beat, Triangle, 0.4));
            notes.extend(ticks(16, beat, 0.06));
            notes
        }
        Tune::Jukebox(1) => {
            // A boogie: a walking bass, and a tune that answers itself.
            let beat = 0.22;
            let mut notes = line(
                &[
                    (0.0, 0.5, 12),
                    (0.5, 0.5, 15),
                    (1.0, 1.0, 16),
                    (2.0, 1.0, 19),
                    (3.0, 1.0, 16),
                    (4.0, 0.5, 17),
                    (4.5, 0.5, 20),
                    (5.0, 1.0, 21),
                    (6.0, 2.0, 17),
                    (8.0, 0.5, 19),
                    (8.5, 0.5, 22),
                    (9.0, 1.0, 23),
                    (10.0, 1.0, 21),
                    (11.0, 1.0, 19),
                    (12.0, 1.0, 16),
                    (13.0, 1.0, 14),
                    (14.0, 2.0, 12),
                ],
                beat,
                Square,
                0.2,
            );
            notes.extend(bass(
                &[-24, -19, -17, -24],
                4.0,
                &BOOGIE,
                beat,
                Triangle,
                0.4,
            ));
            notes.extend(ticks(16, beat, 0.07));
            notes
        }
        Tune::Jukebox(2) => {
            // Disco: a bass that jumps octaves and a tick on every off-beat.
            let beat = 0.24;
            let mut notes = line(
                &[
                    (0.0, 1.5, 21),
                    (1.5, 0.5, 19),
                    (2.0, 1.0, 17),
                    (3.0, 1.0, 19),
                    (4.0, 2.0, 16),
                    (6.0, 1.0, 14),
                    (7.0, 1.0, 16),
                    (8.0, 1.5, 17),
                    (9.5, 0.5, 16),
                    (10.0, 1.0, 14),
                    (11.0, 1.0, 12),
                    (12.0, 3.0, 14),
                ],
                beat,
                Square,
                0.18,
            );
            let octaves: Vec<(f32, i32)> = (0..8)
                .map(|i| (i as f32 * 0.5, if i % 2 == 0 { 0 } else { 12 }))
                .collect();
            notes.extend(bass(
                &[-27, -24, -22, -20],
                4.0,
                &octaves,
                beat,
                Triangle,
                0.35,
            ));
            notes.extend(ticks(16, beat, 0.09));
            notes
        }
        Tune::Jukebox(_) => {
            // Calypso: bouncy steel-drum notes over a two-step bass.
            let beat = 0.26;
            let mut notes = line(
                &[
                    (0.0, 0.5, 16),
                    (0.5, 1.0, 19),
                    (1.5, 0.5, 16),
                    (2.0, 1.0, 21),
                    (3.0, 1.0, 19),
                    (4.0, 0.5, 17),
                    (4.5, 1.0, 21),
                    (5.5, 0.5, 17),
                    (6.0, 2.0, 14),
                    (8.0, 0.5, 19),
                    (8.5, 1.0, 23),
                    (9.5, 0.5, 19),
                    (10.0, 1.0, 24),
                    (11.0, 1.0, 23),
                    (12.0, 1.0, 21),
                    (13.0, 1.0, 19),
                    (14.0, 2.0, 24),
                ],
                beat,
                Sine,
                0.45,
            );
            notes.extend(bass(
                &[-24, -19, -17, -24],
                4.0,
                &[(0.0, 0), (1.5, 7), (2.0, 0), (3.0, 7)],
                beat,
                Triangle,
                0.4,
            ));
            notes.extend(ticks(16, beat, 0.05));
            notes
        }
        Tune::Platenspeler(0) => {
            // Four bars of a waltz.
            let beat = 0.4;
            let mut notes = melody(
                &[
                    (0.0, 2.0, E4),
                    (2.0, 1.0, G4),
                    (3.0, 2.0, A4),
                    (5.0, 1.0, G4),
                    (6.0, 1.0, F4),
                    (7.0, 1.0, E4),
                    (8.0, 1.0, D4),
                    (9.0, 3.0, C4),
                ],
                beat,
                Triangle,
                0.4,
            );
            let bass: Vec<(f32, f32, f32)> = [C3, F3, G3, C3]
                .iter()
                .enumerate()
                .flat_map(|(bar, &root)| {
                    let at = bar as f32 * 3.0;
                    [(at, 1.0, root), (at + 1.0, 1.0, A3), (at + 2.0, 1.0, A3)]
                })
                .collect();
            notes.extend(melody(&bass, beat, Sine, 0.4));
            notes.extend(crackle(4.8));
            notes
        }
        Tune::Platenspeler(1) => {
            // Slow blues, with a sigh at the end of each line.
            let beat = 0.36;
            let mut notes = line(
                &[
                    (0.0, 1.0, 7),
                    (1.0, 0.5, 10),
                    (1.5, 1.5, 12),
                    (3.0, 1.0, 10),
                    (4.0, 1.0, 7),
                    (5.0, 0.5, 5),
                    (5.5, 2.5, 3),
                    (8.0, 1.0, 7),
                    (9.0, 1.0, 10),
                    (10.0, 1.0, 12),
                    (11.0, 1.0, 15),
                    (12.0, 4.0, 12),
                ],
                beat,
                Triangle,
                0.4,
            );
            notes.extend(bass(
                &[-24, -19, -24, -17],
                4.0,
                &[(0.0, 0), (2.0, 7)],
                beat,
                Sine,
                0.45,
            ));
            notes.extend(crackle(5.6));
            notes
        }
        Tune::Platenspeler(_) => {
            // A lullaby in a minor key, three beats a bar.
            let beat = 0.42;
            let mut notes = line(
                &[
                    (0.0, 1.0, 9),
                    (1.0, 1.0, 12),
                    (2.0, 1.0, 16),
                    (3.0, 2.0, 14),
                    (5.0, 1.0, 12),
                    (6.0, 1.0, 11),
                    (7.0, 1.0, 12),
                    (8.0, 1.0, 14),
                    (9.0, 3.0, 9),
                ],
                beat,
                Sine,
                0.5,
            );
            notes.extend(bass(
                &[-15, -19, -20, -15],
                3.0,
                &[(0.0, 0), (1.0, 7), (2.0, 12)],
                beat,
                Triangle,
                0.3,
            ));
            notes.extend(crackle(5.0));
            notes
        }
        Tune::Arcade => {
            // Quick arpeggios, a bar each, and a bleep at the end.
            let beat = 0.12;
            let arps: Vec<(f32, f32, i32)> = [12, 17, 19, 15]
                .iter()
                .enumerate()
                .flat_map(|(bar, &root)| {
                    (0..8).map(move |i| {
                        let up = [0, 4, 7, 12, 7, 4, 0, 4][i];
                        (bar as f32 * 8.0 + i as f32, 1.0, root + up)
                    })
                })
                .collect();
            let mut notes = line(&arps, beat, Square, 0.14);
            notes.extend(bass(
                &[-12, -7, -5, -9],
                8.0,
                &[(0.0, 0), (2.0, 0), (4.0, 0), (6.0, 7)],
                beat,
                Triangle,
                0.4,
            ));
            notes.push(note(
                31.0 * beat,
                beat * 0.9,
                pitch(24),
                pitch(36),
                Square,
                0.12,
            ));
            notes
        }
        Tune::Piano(n) => {
            let phrase: &[(f32, f32, i32)] = match n {
                // Up the scale.
                0 => &[
                    (0.0, 1.0, 0),
                    (1.0, 1.0, 2),
                    (2.0, 1.0, 4),
                    (3.0, 1.0, 5),
                    (4.0, 1.0, 7),
                    (5.0, 1.0, 9),
                    (6.0, 1.0, 11),
                    (7.0, 3.0, 12),
                ],
                // A broken chord, and back down.
                1 => &[
                    (0.0, 1.0, 0),
                    (1.0, 1.0, 7),
                    (2.0, 1.0, 12),
                    (3.0, 1.0, 16),
                    (4.0, 1.0, 19),
                    (5.0, 1.0, 16),
                    (6.0, 1.0, 12),
                    (7.0, 3.0, 7),
                ],
                // A little dance.
                2 => &[
                    (0.0, 0.5, 7),
                    (0.5, 0.5, 9),
                    (1.0, 1.0, 7),
                    (2.0, 1.0, 4),
                    (3.0, 0.5, 5),
                    (3.5, 0.5, 7),
                    (4.0, 1.0, 5),
                    (5.0, 1.0, 2),
                    (6.0, 1.0, 4),
                    (7.0, 3.0, 0),
                ],
                // A closing cadence, in chords.
                _ => &[
                    (0.0, 2.0, 5),
                    (0.0, 2.0, 9),
                    (2.0, 2.0, 7),
                    (2.0, 2.0, 11),
                    (4.0, 4.0, 4),
                    (4.0, 4.0, 12),
                    (4.0, 4.0, 0),
                ],
            };
            let beat = 0.24;
            let mut notes = line(phrase, beat, Triangle, 0.45);
            notes.extend(line(phrase, beat, Sine, 0.25).into_iter().map(|mut n| {
                // An octave lower, softly: a fuller sound.
                n.from_hz /= 2.0;
                n.to_hz /= 2.0;
                n
            }));
            notes
        }
    }
}

/// The sound of a chat line.
pub fn chat_sound(said: &ChatSaid) -> Sound {
    match said.kind {
        SaidKind::Shout => Sound::Roep,
        SaidKind::Whisper(_) => Sound::Fluister,
        SaidKind::Announce => Sound::Bericht,
        SaidKind::Say | SaidKind::Think => Sound::Chat,
    }
}

/// The tune a piano plays for a server message, if it plays one.
pub fn piano_tune(msg: &ServerMsg, spul: &RoomSpul) -> Option<Tune> {
    let ServerMsg::ItemChanged { id, state } = msg else {
        return None;
    };
    let def = spul
        .defs
        .get(&id.0)
        .and_then(|key| crate::spul::catalogue().get(key))?;
    if def.base() != "piano" {
        return None;
    }
    Some(Tune::Piano(state.checked_sub(1)? % PIANO_TUNES))
}

/// Play a tune once (if sound is on).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayTune(pub Tune);

/// Marks the entity that plays a tune once.
#[derive(Component, Debug)]
pub struct TunePlayer(pub Tune);

fn play_tunes(
    mut requests: MessageReader<PlayTune>,
    on: Res<SoundOn>,
    bank: Res<TuneBank>,
    playing: Query<Entity, With<TunePlayer>>,
    mut commands: Commands,
) {
    for PlayTune(tune) in requests.read() {
        if !on.0 {
            continue;
        }
        // One tune at a time: a new one stops the last.
        for entity in &playing {
            commands.entity(entity).despawn();
        }
        let mut player = commands.spawn(TunePlayer(*tune));
        if let Some(handle) = bank.0.get(tune) {
            player.insert((
                AudioPlayer(handle.clone()),
                PlaybackSettings::DESPAWN.with_volume(Volume::Linear(0.8)),
            ));
        }
    }
}

/// Play a sound (if sound is on).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaySound(pub Sound);

/// Whether sound is on. Starts as the player left it last time.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundOn(pub bool);

impl Default for SoundOn {
    fn default() -> Self {
        Self(crate::storage::load_sound_on())
    }
}

/// The made sounds, ready to play. Empty without an audio player (in
/// headless tests).
#[derive(Resource, Default)]
pub struct SoundBank(pub HashMap<Sound, Handle<AudioSource>>);

/// When each sound last played, in seconds since the start.
#[derive(Resource, Default, Debug)]
pub struct LastPlayed(pub HashMap<Sound, f64>);

impl LastPlayed {
    /// Whether `sound` may play at `now`; remembers it if so.
    pub fn allow(&mut self, sound: Sound, now: f64) -> bool {
        if self
            .0
            .get(&sound)
            .is_some_and(|last| now - last < sound.min_gap())
        {
            return false;
        }
        self.0.insert(sound, now);
        true
    }
}

/// The Kleurvlak phase we last heard, to sound only a change.
#[derive(Resource, Default, Debug)]
struct HeardPhase(KleurvlakPhase, StoelendansPhase, QuizPhase);

/// Makes the sounds, plays them and shows the on/off button.
pub struct GeluidPlugin;

impl Plugin for GeluidPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<PlaySound>()
            .add_message::<PlayTune>()
            .init_resource::<SoundOn>()
            .init_resource::<SoundBank>()
            .init_resource::<LastPlayed>()
            .init_resource::<HeardPhase>()
            .init_resource::<TuneBank>()
            .init_resource::<Music>()
            .init_resource::<Fire>()
            .add_systems(Startup, (make_sounds, spawn_button))
            .add_systems(
                Update,
                (
                    (
                        server_sounds.run_if(resource_exists::<Messages<Incoming>>),
                        chat_sounds,
                        water_sounds,
                    )
                        .in_set(room::RoomSystems::Views),
                    (press_button, show_button),
                    (play, play_tunes).after(room::RoomSystems::Overlays),
                    (music, fire_sound).after(room::RoomSystems::Overlays),
                ),
            );
    }
}

fn make_sounds(
    audio: Option<ResMut<Assets<AudioSource>>>,
    mut bank: ResMut<SoundBank>,
    mut tunes: ResMut<TuneBank>,
) {
    let Some(mut audio) = audio else {
        return;
    };
    // Records are long: they are made when one first plays (see [`music`]).
    for tune in Tune::all()
        .into_iter()
        .filter(|t| !matches!(t, Tune::Plaat(_)))
    {
        let bytes = wav(&synth(&tune_recipe(tune)), SAMPLE_RATE);
        let handle = audio.add(AudioSource {
            bytes: Arc::from(bytes),
        });
        tunes.0.insert(tune, handle);
    }
    for sound in Sound::ALL {
        let bytes = wav(&synth(&recipe(sound)), SAMPLE_RATE);
        let handle = audio.add(AudioSource {
            bytes: Arc::from(bytes),
        });
        bank.0.insert(sound, handle);
    }
}

fn server_sounds(
    mut incoming: MessageReader<Incoming>,
    spul: Res<RoomSpul>,
    mut phase: ResMut<HeardPhase>,
    mut play: MessageWriter<PlaySound>,
    mut tunes: MessageWriter<PlayTune>,
) {
    for Incoming(msg) in incoming.read() {
        if let Some(tune) = piano_tune(msg, &spul) {
            tunes.write(PlayTune(tune));
        }
        let cx = Context {
            spul: Some(&spul),
            kleurvlak: phase.0,
            stoelendans: phase.1,
            quiz: phase.2,
        };
        if let Some(sound) = sound_for(msg, &cx) {
            play.write(PlaySound(sound));
        }
        match msg {
            ServerMsg::Kleurvlak { game } => phase.0 = game.phase,
            ServerMsg::Stoelendans { game } => phase.1 = game.phase,
            ServerMsg::Quiz { game } => phase.2 = game.phase,
            ServerMsg::RoomSnapshot { .. } | ServerMsg::Welcome { .. } => {
                *phase = HeardPhase::default();
            }
            _ => {}
        }
    }
}

fn chat_sounds(mut said: MessageReader<ChatSaid>, mut play: MessageWriter<PlaySound>) {
    for line in said.read() {
        play.write(PlaySound(chat_sound(line)));
    }
}

/// The made tunes, ready to play.
#[derive(Resource, Default)]
pub struct TuneBank(pub HashMap<Tune, Handle<AudioSource>>);

/// The tune playing now, and the entity that plays it.
#[derive(Resource, Default, Debug)]
pub struct Music(pub Option<(Tune, Entity)>);

/// Marks the entity that plays the music.
#[derive(Component, Debug)]
pub struct MusicPlayer(pub Tune);

/// The tune the plek should play: a jukebox that is on goes before a
/// record player, and that before an arcade cabinet. A jukebox with
/// records on it plays those instead of its own songs, one further with
/// every use.
pub fn wanted_tune(spul: &RoomSpul) -> Option<Tune> {
    spul.defs
        .iter()
        .filter_map(|(id, key)| {
            let base = pixelplein_protocol::split_colour(key).0;
            let state = spul.state(*id);
            let records = if base == "jukebox" && state > 0 {
                records_on(spul, *id)
            } else {
                Vec::new()
            };
            if records.is_empty() {
                Tune::of(base, state)
            } else {
                let n = usize::from(state - 1) % records.len();
                Some(Tune::Plaat(records[n]))
            }
        })
        .min()
}

/// The records lying on item `id` (a jukebox), lowest and oldest first.
pub fn records_on(spul: &RoomSpul, id: u64) -> Vec<u8> {
    let Some(under) = spul.furniture.get(id) else {
        return Vec::new();
    };
    let mut records: Vec<(i16, u64, u8)> = spul
        .furniture
        .iter()
        .filter(|&(other, item)| {
            other != id && item.z >= under.top() && item.tiles().iter().any(|&t| under.covers(t))
        })
        .filter_map(|(other, item)| {
            let key = spul.defs.get(&other)?;
            Some((item.z, other, plaat_number(key)?))
        })
        .collect();
    records.sort_unstable();
    records.into_iter().map(|(_, _, n)| n).collect()
}

/// How loud music plays, under the other sounds.
const MUSIC_VOLUME: f32 = 0.45;

/// Starts, swaps or stops the music to match the spul in the plek.
fn music(
    spul: Res<RoomSpul>,
    on: Res<SoundOn>,
    mut bank: ResMut<TuneBank>,
    audio: Option<ResMut<Assets<AudioSource>>>,
    mut playing: ResMut<Music>,
    mut commands: Commands,
) {
    if !spul.is_changed() && !on.is_changed() {
        return;
    }
    let wanted = wanted_tune(&spul).filter(|_| on.0);
    if playing.0.map(|(tune, _)| tune) == wanted {
        return;
    }
    if let Some((_, entity)) = playing.0.take() {
        commands.entity(entity).despawn();
    }
    if let Some(tune) = wanted {
        if let (Tune::Plaat(_), Some(mut audio)) = (tune, audio)
            && !bank.0.contains_key(&tune)
        {
            let bytes = wav(&synth(&tune_recipe(tune)), SAMPLE_RATE);
            let handle = audio.add(AudioSource {
                bytes: Arc::from(bytes),
            });
            bank.0.insert(tune, handle);
        }
        let mut player = commands.spawn(MusicPlayer(tune));
        if let Some(handle) = bank.0.get(&tune) {
            player.insert((
                AudioPlayer(handle.clone()),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(MUSIC_VOLUME)),
            ));
        }
        playing.0 = Some((tune, player.id()));
    }
}

/// A sound played: the entity despawns itself when it is done.
#[derive(Component)]
pub struct SoundEffect(pub Sound);

fn play(
    mut requests: MessageReader<PlaySound>,
    on: Res<SoundOn>,
    bank: Res<SoundBank>,
    time: Res<Time>,
    mut last: ResMut<LastPlayed>,
    mut commands: Commands,
) {
    let now = time.elapsed_secs_f64();
    for PlaySound(sound) in requests.read() {
        if !on.0 || !last.allow(*sound, now) {
            continue;
        }
        let Some(handle) = bank.0.get(sound) else {
            continue;
        };
        commands.spawn((
            SoundEffect(*sound),
            AudioPlayer(handle.clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(1.0)),
        ));
    }
}

#[derive(Component)]
struct SoundButton;

/// The text on the button.
pub fn button_label(on: bool) -> &'static str {
    if on {
        Tekst::GeluidAan.tekst()
    } else {
        Tekst::GeluidUit.tekst()
    }
}

fn spawn_button(
    mut commands: Commands,
    on: Res<SoundOn>,
    bars: Option<Res<crate::uikit::Toolbars>>,
) {
    // First in the row at the top right.
    let button = crate::uikit::spawn_tool(
        &mut commands,
        bars.as_deref(),
        crate::uikit::Bar::Corner,
        crate::uikit::slot::GELUID,
        button_icon(on.0),
        SoundButton,
    );
    commands.entity(button).with_child((
        Text::new(button_label(on.0)),
        TextFont::from_font_size(14.0),
        TextColor(palette::PANEL_TEXT),
    ));
}

/// The icon on the button: a speaker, crossed out when off.
fn button_icon(on: bool) -> crate::uikit::PixelIcon {
    if on {
        crate::uikit::PixelIcon::Geluid
    } else {
        crate::uikit::PixelIcon::GeluidUit
    }
}

fn press_button(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<(), With<SoundButton>>,
    mut on: ResMut<SoundOn>,
    mut playing: Query<&mut AudioSink, With<SoundEffect>>,
) {
    for ButtonClicked(entity) in clicked.read() {
        if buttons.get(*entity).is_err() {
            continue;
        }
        on.0 = !on.0;
        crate::storage::save_sound_on(on.0);
        if !on.0 {
            // Off means off, also for what is still sounding.
            for mut sink in &mut playing {
                sink.mute();
            }
        }
    }
}

fn show_button(
    on: Res<SoundOn>,
    buttons: Query<&Children, With<SoundButton>>,
    mut texts: Query<&mut Text>,
    mut icons: Query<&mut crate::uikit::PixelIcon>,
) {
    if !on.is_changed() {
        return;
    }
    for children in &buttons {
        for child in children {
            if let Ok(mut text) = texts.get_mut(*child) {
                text.0 = button_label(on.0).to_owned();
            }
            if let Ok(mut icon) = icons.get_mut(*child) {
                icon.set_if_neq(button_icon(on.0));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elk_haardvuur_is_zacht_en_duurt_acht_seconden() {
        for soort in [VuurSoort::Knisper, VuurSoort::Knetter, VuurSoort::Smeulend] {
            let notes = fire_of(soort);
            let len = length(&notes);
            assert!((7.5..=8.5).contains(&len), "{soort:?}: {len}");
            let piek = synth(&notes).iter().fold(0.0_f32, |m, s| m.max(s.abs()));
            assert!(piek < 0.1, "{soort:?} is te hard: {piek}");
        }
    }
    use pixelplein_protocol::{ItemId, RoomId, UserId};

    #[test]
    fn every_sound_is_short_and_clean() {
        for sound in Sound::ALL {
            let notes = recipe(sound);
            assert!(!notes.is_empty(), "{sound:?}");
            let len = length(&notes);
            assert!(len > 0.0 && len <= 1.2, "{sound:?} lasts {len} s");
            let samples = synth(&notes);
            assert_eq!(
                samples.len(),
                (len * SAMPLE_RATE as f32).ceil() as usize + 1,
                "{sound:?}"
            );
            let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.05, "{sound:?} is too quiet ({peak})");
            assert!(peak <= 1.0, "{sound:?} clips");
            // Starts and ends in silence: no click.
            assert!(samples[0].abs() < 0.01, "{sound:?} starts with a click");
            assert_eq!(*samples.last().expect("samples"), 0.0, "{sound:?}");
            assert!(samples.iter().all(|s| s.is_finite()), "{sound:?}");
        }
    }

    #[test]
    fn sounds_are_the_same_every_time() {
        for sound in Sound::ALL {
            assert_eq!(synth(&recipe(sound)), synth(&recipe(sound)), "{sound:?}");
        }
    }

    #[test]
    fn sounds_differ_from_each_other() {
        let all: Vec<_> = Sound::ALL.iter().map(|s| synth(&recipe(*s))).collect();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn envelope_rises_and_falls_to_zero() {
        assert_eq!(envelope(0.0, 0.1), 0.0);
        assert!((envelope(0.004, 0.1) - 1.0).abs() < 1e-6);
        assert!(envelope(0.05, 0.1) < envelope(0.02, 0.1));
        assert_eq!(envelope(0.1, 0.1), 0.0);
        assert_eq!(envelope(-0.01, 0.1), 0.0);
    }

    #[test]
    fn wav_has_a_proper_header() {
        let bytes = wav(&[0.0, 1.0, -1.0, 0.5], 22_050);
        assert_eq!(bytes.len(), 44 + 8);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().expect("4")), 44);
        assert_eq!(&bytes[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), 1, "PCM");
        assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 1, "mono");
        assert_eq!(
            u32::from_le_bytes(bytes[24..28].try_into().expect("4")),
            22_050
        );
        assert_eq!(&bytes[36..40], b"data");
        assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().expect("4")), 8);
        let sample = |i: usize| i16::from_le_bytes([bytes[44 + 2 * i], bytes[45 + 2 * i]]);
        assert_eq!(
            (sample(0), sample(1), sample(2), sample(3)),
            (0, i16::MAX, -i16::MAX, 16_384)
        );
    }

    #[test]
    fn the_audio_player_can_read_every_sound() {
        use bevy::audio::Decodable;
        for sound in Sound::ALL {
            let samples = synth(&recipe(sound));
            let source = AudioSource {
                bytes: Arc::from(wav(&samples, SAMPLE_RATE)),
            };
            assert_eq!(source.decoder().count(), samples.len(), "{sound:?}");
        }
    }

    #[test]
    fn server_messages_make_the_right_sounds() {
        let cx = Context::default();
        let error = |code| ServerMsg::Error {
            code,
            message: String::new(),
        };
        assert_eq!(
            sound_for(
                &ServerMsg::Doorbell {
                    user: UserId(2),
                    name: "Noor".into()
                },
                &cx
            ),
            Some(Sound::Bel)
        );
        assert_eq!(
            sound_for(
                &ServerMsg::BellAnswer {
                    room_id: RoomId(3),
                    open: false
                },
                &cx
            ),
            Some(Sound::Fout)
        );
        assert_eq!(
            sound_for(
                &ServerMsg::BellAnswer {
                    room_id: RoomId(3),
                    open: true
                },
                &cx
            ),
            None,
            "the plek itself makes the door sound"
        );
        assert_eq!(
            sound_for(&ServerMsg::ItemRemoved { id: ItemId(1) }, &cx),
            Some(Sound::Oppakken)
        );
        assert_eq!(
            sound_for(
                &ServerMsg::Wallet {
                    knopen: 225,
                    bonus: 25
                },
                &cx
            ),
            Some(Sound::Kopen)
        );
        assert_eq!(
            sound_for(
                &ServerMsg::Wallet {
                    knopen: 200,
                    bonus: 0
                },
                &cx
            ),
            None
        );
        assert_eq!(
            sound_for(&error(ErrorCode::NotEnoughKnopen), &cx),
            Some(Sound::Fout)
        );
        assert_eq!(sound_for(&error(ErrorCode::BadToken), &cx), None);
        assert_eq!(sound_for(&ServerMsg::Pong { nonce: 1 }, &cx), None);
    }

    #[test]
    fn a_dice_rattles_and_a_lamp_clicks() {
        let key_with = |wanted: Interaction| {
            crate::spul::catalogue()
                .iter()
                .find(|def| def.interaction == wanted)
                .map(|def| def.key.clone())
                .expect("the catalogue has one")
        };
        let mut spul = RoomSpul::default();
        spul.defs.insert(1, key_with(Interaction::Dice));
        spul.defs.insert(2, key_with(Interaction::Toggle));
        let cx = Context {
            spul: Some(&spul),
            ..Context::default()
        };
        let changed = |id, state| ServerMsg::ItemChanged {
            id: ItemId(id),
            state,
        };
        assert_eq!(
            sound_for(&changed(1, DICE_ROLLING), &cx),
            Some(Sound::Dobbel)
        );
        assert_eq!(sound_for(&changed(1, 4), &cx), None);
        assert_eq!(sound_for(&changed(2, 1), &cx), Some(Sound::Klik));
    }

    #[test]
    fn chat_sounds_follow_the_mode() {
        let line = |kind| ChatSaid {
            from: 1,
            text: "hoi".into(),
            kind,
        };
        assert_eq!(chat_sound(&line(SaidKind::Say)), Sound::Chat);
        assert_eq!(chat_sound(&line(SaidKind::Shout)), Sound::Roep);
        assert_eq!(chat_sound(&line(SaidKind::Whisper(2))), Sound::Fluister);
        assert_eq!(chat_sound(&line(SaidKind::Think)), Sound::Chat);
        assert_eq!(chat_sound(&line(SaidKind::Announce)), Sound::Bericht);
    }

    #[test]
    fn the_same_sound_waits_a_moment() {
        let mut last = LastPlayed::default();
        assert!(last.allow(Sound::Chat, 1.0));
        assert!(!last.allow(Sound::Chat, 1.05));
        assert!(last.allow(Sound::Bericht, 1.05), "another sound may");
        assert!(last.allow(Sound::Chat, 1.2));
    }

    #[test]
    fn button_says_what_it_is() {
        assert_eq!(button_label(true), "Geluid aan");
        assert_eq!(button_label(false), "Geluid uit");
    }

    /// The plugin on minimal plugins, with an asset store for the sounds
    /// but no audio device.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<AudioSource>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_plugins((crate::net::NetLogicPlugin, GeluidPlugin));
        app.insert_resource(SoundOn(true));
        app.update();
        app
    }

    fn playing(app: &mut App) -> Vec<Sound> {
        let world = app.world_mut();
        let mut query = world.query::<&SoundEffect>();
        let mut sounds: Vec<_> = query.iter(world).map(|s| s.0).collect();
        sounds.sort();
        sounds
    }

    #[test]
    fn all_sounds_are_made_at_the_start() {
        let app = app();
        let bank = app.world().resource::<SoundBank>();
        assert_eq!(bank.0.len(), Sound::ALL.len());
        let audio = app.world().resource::<Assets<AudioSource>>();
        for handle in bank.0.values() {
            let source = audio.get(handle).expect("made");
            assert_eq!(&source.bytes[..4], b"RIFF");
        }
    }

    #[test]
    fn a_server_message_plays_its_sound_unless_sound_is_off() {
        let mut app = app();
        let bell = ServerMsg::Doorbell {
            user: UserId(2),
            name: "Noor".into(),
        };
        app.world_mut().write_message(Incoming(bell.clone()));
        app.update();
        assert_eq!(playing(&mut app), vec![Sound::Bel]);

        // Press the button: sound off, and remembered as off.
        let button = app
            .world_mut()
            .query_filtered::<Entity, With<SoundButton>>()
            .single(app.world())
            .expect("one button");
        app.world_mut().write_message(ButtonClicked(button));
        app.update();
        assert!(!app.world().resource::<SoundOn>().0);

        for entity in app
            .world_mut()
            .query_filtered::<Entity, With<SoundEffect>>()
            .iter(app.world())
            .collect::<Vec<_>>()
        {
            app.world_mut().despawn(entity);
        }
        app.world_mut().write_message(Incoming(bell));
        app.world_mut().write_message(ChatSaid::say(1, "hoi"));
        app.update();
        assert!(playing(&mut app).is_empty(), "off means silent");
    }

    #[test]
    fn chat_sounds_and_kleurvlak_sounds_once_per_phase() {
        use pixelplein_protocol::KleurvlakState;
        let mut app = app();
        app.world_mut().write_message(ChatSaid {
            from: 1,
            text: "HOI".into(),
            kind: SaidKind::Shout,
        });
        app.update();
        assert_eq!(playing(&mut app), vec![Sound::Roep]);

        let game = |phase| ServerMsg::Kleurvlak {
            game: KleurvlakState {
                phase,
                ..KleurvlakState::default()
            },
        };
        app.world_mut()
            .write_message(Incoming(game(KleurvlakPhase::Countdown)));
        app.update();
        app.world_mut()
            .write_message(Incoming(game(KleurvlakPhase::Countdown)));
        app.update();
        assert_eq!(playing(&mut app), vec![Sound::Roep, Sound::Aftellen]);
    }

    #[test]
    fn tunes_are_clean_rounds_that_differ() {
        let all = Tune::all();
        for &tune in &all {
            let notes = tune_recipe(tune);
            let len = length(&notes);
            let fits = match tune {
                Tune::Plaat(_) => 12.0..=24.0,
                Tune::Vuur => 7.5..=8.5,
                _ if tune.loops() => 3.0..=6.0,
                _ => 1.5..=3.5,
            };
            assert!(fits.contains(&len), "{tune:?} lasts {len} s");
            let samples = synth(&notes);
            let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            // Het vuur is met opzet heel zacht (zie elk_haardvuur_is_zacht...).
            let min = if tune == Tune::Vuur { 0.01 } else { 0.05 };
            assert!(peak > min && peak <= 1.0, "{tune:?} peak {peak}");
            assert!(samples[0].abs() < 0.01, "{tune:?} starts with a click");
            assert_eq!(*samples.last().expect("samples"), 0.0);
        }
        let sounds: Vec<Vec<f32>> = all.iter().map(|&t| synth(&tune_recipe(t))).collect();
        for (i, a) in sounds.iter().enumerate() {
            assert!(
                !sounds[i + 1..].contains(a),
                "{:?} sounds like another",
                all[i]
            );
        }
        assert_eq!(all.len(), 21);
    }

    #[test]
    fn switching_on_kitchen_and_water_spul_sounds_its_own() {
        let mut spul = RoomSpul::default();
        for (id, key) in [
            (1, "koffiemachine"),
            (2, "fornuis"),
            (3, "lavalamp"),
            (4, "fontein"),
        ] {
            spul.defs.insert(id, key.into());
        }
        let cx = Context {
            spul: Some(&spul),
            ..Context::default()
        };
        let changed = |id, state| ServerMsg::ItemChanged {
            id: ItemId(id),
            state,
        };
        assert_eq!(sound_for(&changed(1, 1), &cx), Some(Sound::Koffie));
        assert_eq!(sound_for(&changed(2, 1), &cx), Some(Sound::Sissen));
        assert_eq!(sound_for(&changed(4, 1), &cx), Some(Sound::Klater));
        // Off is a plain click.
        assert_eq!(sound_for(&changed(1, 0), &cx), Some(Sound::Klik));
    }

    #[test]
    fn a_shower_and_a_bath_sound_while_they_run() {
        let mut spul = RoomSpul::default();
        spul.defs.insert(1, "douche".into());
        spul.defs.insert(2, "bad".into());
        spul.defs.insert(3, "lamp".into());
        assert!(running_water(&spul).is_empty(), "niemand erin: stil");
        spul.set_state(1, 1);
        spul.set_state(2, 1);
        spul.set_state(3, 1);
        let running = running_water(&spul);
        assert_eq!(running.get(&1), Some(&Sound::Douche));
        assert_eq!(running.get(&2), Some(&Sound::Klater));
        assert_eq!(running.len(), 2, "een lamp is geen water");
    }

    #[test]
    fn a_piano_plays_another_tune_each_time() {
        let mut spul = RoomSpul::default();
        spul.defs.insert(1, "piano".into());
        spul.defs.insert(2, "lamp".into());
        let changed = |id, state| ServerMsg::ItemChanged {
            id: ItemId(id),
            state,
        };
        let cx = Context {
            spul: Some(&spul),
            ..Context::default()
        };
        assert_eq!(sound_for(&changed(1, 2), &cx), None, "no click over it");
        let tunes: Vec<_> = (1..=PIANO_TUNES)
            .map(|n| piano_tune(&changed(1, n), &spul))
            .collect();
        assert_eq!(
            tunes,
            (0..PIANO_TUNES)
                .map(|n| Some(Tune::Piano(n)))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            piano_tune(&changed(2, 1), &spul),
            None,
            "a lamp plays nothing"
        );
        assert_eq!(Tune::of("jukebox", 0), None, "off");
        assert_eq!(Tune::of("platenspeler", 3), Some(Tune::Platenspeler(2)));
        assert_eq!(Tune::of("arcadekast", 1), Some(Tune::Arcade));
        assert_eq!(Tune::of("piano", 1), None, "a piano does not loop");
    }

    #[test]
    fn music_plays_while_a_jukebox_or_record_player_is_on() {
        let mut app = app();
        let music = |app: &mut App| {
            let world = app.world_mut();
            let mut query = world.query::<&MusicPlayer>();
            query.iter(world).map(|m| m.0).collect::<Vec<_>>()
        };
        assert!(music(&mut app).is_empty());
        {
            let mut spul = app.world_mut().resource_mut::<RoomSpul>();
            spul.defs.insert(1, "platenspeler".into());
            spul.defs.insert(2, "jukebox".into());
            spul.set_state(1, 1);
        }
        app.update();
        assert_eq!(music(&mut app), [Tune::Platenspeler(0)]);
        // The jukebox goes before the record player.
        app.world_mut().resource_mut::<RoomSpul>().set_state(2, 1);
        app.update();
        assert_eq!(music(&mut app), [Tune::Jukebox(0)]);
        // A click on: the next song.
        app.world_mut().resource_mut::<RoomSpul>().set_state(2, 3);
        app.update();
        assert_eq!(music(&mut app), [Tune::Jukebox(2)]);
        // Sound off: silence.
        app.world_mut().resource_mut::<SoundOn>().0 = false;
        app.update();
        assert!(music(&mut app).is_empty());
        app.world_mut().resource_mut::<SoundOn>().0 = true;
        app.update();
        assert_eq!(music(&mut app), [Tune::Jukebox(2)]);
        // A fire crackles beside the music, not instead of it.
        app.world_mut()
            .resource_mut::<RoomSpul>()
            .defs
            .insert(9, "openhaard".into());
        app.world_mut().resource_mut::<RoomSpul>().set_state(9, 1);
        app.update();
        assert_eq!(music(&mut app), [Tune::Jukebox(2)]);
        {
            let world = app.world_mut();
            let mut fires = world.query::<&FirePlayer>();
            assert_eq!(fires.iter(world).count(), 1, "the fire crackles");
        }
        // A record on the jukebox: it plays that instead.
        {
            let mut spul = app.world_mut().resource_mut::<RoomSpul>();
            let shape = |height| pixelplein_world::ItemShape {
                width: 1,
                length: 1,
                height,
                sittable: false,
                walkable: false,
                stackable: true,
                wall: false,
                one_way: false,
            };
            let at = |height, z| pixelplein_world::Item {
                shape: shape(height),
                pos: pixelplein_world::TilePos::new(1, 1),
                rot: 0,
                z,
            };
            spul.furniture.insert(2, at(4, 0));
            spul.furniture.insert(3, at(0, 4));
            spul.defs.insert(3, "plaat-5".into());
        }
        app.update();
        assert_eq!(music(&mut app), [Tune::Plaat(4)]);
        // All off: silence.
        {
            let mut spul = app.world_mut().resource_mut::<RoomSpul>();
            spul.set_state(1, 0);
            spul.set_state(2, 0);
        }
        app.update();
        assert!(music(&mut app).is_empty());
    }
}
