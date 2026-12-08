//! Tekenen op een whiteboard: a small pixel drawing on spul that has
//! [`Interaction::Draw`](crate::Interaction::Draw).
//!
//! A drawing is [`WIDTH`] by [`HEIGHT`] pixels, each one of [`COLOURS`]
//! (0 is an empty, white pixel). On the wire it is a string of one digit
//! per pixel, row by row, from the top left; an empty string is an empty
//! board. Players change it with [`Dot`]s: everyone in the Plek sees the
//! dots appear while someone draws.


/// Pixels across a drawing.
pub const WIDTH: usize = 42;
/// Pixels from top to bottom.
pub const HEIGHT: usize = 24;
/// Pixels in a drawing.
pub const PIXELS: usize = WIDTH * HEIGHT;
/// The colours of the markers, as `0xRRGGBB`. Colour 0 is the white of
/// the board (the eraser).
pub const COLOURS: [u32; 10] = [
    0xFFFFFF, // leeg
    0x2B2340, // inkt
    0xE5484D, // rood
    0xFF8A3D, // oranje
    0xFFC93C, // geel
    0x4CB963, // groen
    0x3E8ED0, // blauw
    0x8E5BD0, // paars
    0xF27BB5, // roze
    0x8A5A3B, // bruin
];
/// Most dots in one [`ClientMsg::Draw`](crate::ClientMsg::Draw).
pub const MAX_DOTS: usize = 256;
/// Players who report one drawing before the server wipes it by itself.
pub const WIPE_REPORTS: usize = 3;

/// One pixel set to a colour: `(index, colour)`, with the index counted
/// row by row from the top left.
pub type Dot = (u16, u8);

/// Whether `dots` may be drawn: not too many, every pixel on the board
/// and every colour one of [`COLOURS`].
pub fn dots_ok(dots: &[Dot]) -> bool {
    !dots.is_empty()
        && dots.len() <= MAX_DOTS
        && dots
            .iter()
            .all(|&(i, c)| usize::from(i) < PIXELS && usize::from(c) < COLOURS.len())
}

/// A drawing, one colour per pixel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawing {
    pixels: Vec<u8>,
}

impl Default for Drawing {
    fn default() -> Self {
        Self {
            pixels: vec![0; PIXELS],
        }
    }
}

impl Drawing {
    /// Reads the wire form; `None` if it is not a drawing.
    pub fn decode(text: &str) -> Option<Self> {
        if text.is_empty() {
            return Some(Self::default());
        }
        if text.len() != PIXELS {
            return None;
        }
        let pixels = text
            .bytes()
            .map(|b| {
                let c = b.checked_sub(b'0')?;
                (usize::from(c) < COLOURS.len()).then_some(c)
            })
            .collect::<Option<Vec<u8>>>()?;
        Some(Self { pixels })
    }

    /// The wire form: empty for an empty board.
    pub fn encode(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        self.pixels.iter().map(|&c| char::from(b'0' + c)).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.pixels.iter().all(|&c| c == 0)
    }

    /// The colour of pixel `(x, y)`; 0 outside the board.
    pub fn get(&self, x: usize, y: usize) -> u8 {
        if x >= WIDTH || y >= HEIGHT {
            return 0;
        }
        self.pixels[y * WIDTH + x]
    }

    /// The colour of pixel `i`, counted row by row.
    pub fn at(&self, i: usize) -> u8 {
        self.pixels.get(i).copied().unwrap_or(0)
    }

    /// Sets the dots that are on the board; returns whether any pixel
    /// changed.
    pub fn apply(&mut self, dots: &[Dot]) -> bool {
        let mut changed = false;
        for &(i, c) in dots {
            if let Some(pixel) = self.pixels.get_mut(usize::from(i))
                && usize::from(c) < COLOURS.len()
                && *pixel != c
            {
                *pixel = c;
                changed = true;
            }
        }
        changed
    }

    /// Makes the board white again.
    pub fn wipe(&mut self) {
        self.pixels.fill(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut d = Drawing::default();
        assert_eq!(d.encode(), "");
        assert!(d.apply(&[(0, 1), (43, 9)]));
        assert!(!d.apply(&[(0, 1)]));
        let text = d.encode();
        assert_eq!(text.len(), PIXELS);
        assert_eq!(Drawing::decode(&text), Some(d.clone()));
        assert_eq!(d.get(1, 1), 9);
        assert_eq!(d.at(0), 1);
        d.wipe();
        assert!(d.is_empty());
    }

    #[test]
    fn refuses_junk() {
        assert_eq!(Drawing::decode("123"), None);
        assert_eq!(Drawing::decode(&"a".repeat(PIXELS)), None);
        assert!(!dots_ok(&[]));
        assert!(!dots_ok(&[(PIXELS as u16, 1)]));
        assert!(!dots_ok(&[(0, COLOURS.len() as u8)]));
        assert!(!dots_ok(&vec![(0, 1); MAX_DOTS + 1]));
        assert!(dots_ok(&[(0, 0), (PIXELS as u16 - 1, 9)]));
    }
}
