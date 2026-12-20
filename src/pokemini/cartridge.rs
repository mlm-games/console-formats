//! Pokémon Mini cartridge headers (.min).
//!
//! Layout from the pm-dev-docs wiki (PM_Cartridge): the cartridge is mapped
//! from 0x2100, where a 0xD0-byte header starts with an optional "PM" marker,
//! the reset location and 26 six-byte IRQ vectors, the "NINTENDO" watermark the
//! BIOS requires, a 4-byte game code, a 12-byte zero-padded title, "2P" and 18
//! reserved bytes. Program code starts at 0x21D0.

use crate::common::bytes;

pub const HEADER_AT: usize = 0x2100;
pub const HEADER_LEN: usize = 0xD0;
pub const CODE_AT: usize = 0x21D0;
pub const MARKER_AT: usize = 0x2100;
pub const RESET_AT: usize = 0x2102;
pub const VECTORS_AT: usize = 0x2108;
pub const VECTOR_LEN: usize = 6;
pub const VECTOR_COUNT: usize = 26;
pub const NINTENDO_AT: usize = 0x21A4;
pub const NINTENDO: &[u8] = b"NINTENDO";
pub const GAME_CODE_AT: usize = 0x21AC;
pub const TITLE_AT: usize = 0x21B0;
pub const TITLE_LEN: usize = 12;

/// The IRQ vectors in header order.
pub const VECTOR_NAMES: [&str; VECTOR_COUNT] = [
    "frame copy",
    "render",
    "timer 2 upper",
    "timer 2 lower",
    "timer 1 upper",
    "timer 1 lower",
    "timer 3 upper",
    "timer 3 comparator",
    "32 Hz timer",
    "8 Hz timer",
    "2 Hz timer",
    "1 Hz timer",
    "IR receiver",
    "shake sensor",
    "power key",
    "right key",
    "left key",
    "down key",
    "up key",
    "C key",
    "B key",
    "A key",
    "unknown 0",
    "unknown 1",
    "unknown 2",
    "cartridge",
];

#[derive(Debug)]
pub enum PmError {
    Truncated { at: usize },
    BadMagic { actual: [u8; 8] },
}

impl std::fmt::Display for PmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the Pokémon Mini image ends at {at:#x}"),
            Self::BadMagic { actual } => write!(
                f,
                "not a Pokémon Mini cartridge: found {:?}",
                String::from_utf8_lossy(actual)
            ),
        }
    }
}

impl std::error::Error for PmError {}

#[derive(Debug, Clone, Copy)]
pub struct Cartridge<'a> {
    /// The optional two-byte marker at 0x2100.
    pub marker: &'a [u8],
    pub reset: &'a [u8],
    pub vectors: [&'a [u8]; VECTOR_COUNT],
    pub game_code: &'a [u8],
    pub title: &'a [u8],
    /// The program code from 0x21D0.
    pub code: &'a [u8],
}

impl<'a> Cartridge<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, PmError> {
        let nintendo = bytes::slice_at(src, NINTENDO_AT, NINTENDO.len())
            .ok_or(PmError::Truncated { at: src.len() })?;
        if nintendo != NINTENDO {
            let mut actual = [0_u8; 8];
            actual.copy_from_slice(nintendo);
            return Err(PmError::BadMagic { actual });
        }
        let header = bytes::slice_at(src, HEADER_AT, HEADER_LEN)
            .ok_or(PmError::Truncated { at: src.len() })?;
        let mut vectors = [&[][..]; VECTOR_COUNT];
        for (index, vector) in vectors.iter_mut().enumerate() {
            let at = VECTORS_AT - HEADER_AT + index * VECTOR_LEN;
            *vector = &header[at..at + VECTOR_LEN];
        }
        let code = src
            .get(CODE_AT..)
            .ok_or(PmError::Truncated { at: CODE_AT })?;
        Ok(Self {
            marker: &header[MARKER_AT - HEADER_AT..RESET_AT - HEADER_AT],
            reset: &header[RESET_AT - HEADER_AT..RESET_AT - HEADER_AT + VECTOR_LEN],
            vectors,
            game_code: &header[GAME_CODE_AT - HEADER_AT..GAME_CODE_AT - HEADER_AT + 4],
            title: &header[TITLE_AT - HEADER_AT..TITLE_AT - HEADER_AT + TITLE_LEN],
            code,
        })
    }

    /// The title up to its first NUL.
    pub fn title_str(&self) -> &'a str {
        let end = self
            .title
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(self.title.len());
        std::str::from_utf8(&self.title[..end]).unwrap_or("")
    }

    /// One IRQ vector by name, as listed in [`VECTOR_NAMES`].
    pub fn vector(&self, name: &str) -> Option<&'a [u8]> {
        let index = VECTOR_NAMES.iter().position(|&entry| entry == name)?;
        self.vectors.get(index).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut out = vec![0_u8; CODE_AT + 4];
        out[MARKER_AT..MARKER_AT + 2].copy_from_slice(b"PM");
        out[RESET_AT..RESET_AT + VECTOR_LEN].copy_from_slice(&[0x1A, 0x00, 0x21, 0xD0, 0x00, 0x00]);
        out[NINTENDO_AT..NINTENDO_AT + 8].copy_from_slice(NINTENDO);
        out[GAME_CODE_AT..GAME_CODE_AT + 4].copy_from_slice(b"PMX1");
        out[TITLE_AT..TITLE_AT + 5].copy_from_slice(b"Party");
        out[CODE_AT..CODE_AT + 4].copy_from_slice(&[0xDE, 0xAD, 0xBE, 0xEF]);
        out
    }

    #[test]
    fn reads_the_cartridge() {
        let bytes = fixture();
        let cart = Cartridge::parse(&bytes).unwrap();
        assert_eq!(cart.marker, b"PM");
        assert_eq!(cart.reset, &[0x1A, 0x00, 0x21, 0xD0, 0x00, 0x00]);
        assert_eq!(cart.vectors.len(), VECTOR_COUNT);
        assert_eq!(cart.game_code, b"PMX1");
        assert_eq!(cart.title_str(), "Party");
        assert_eq!(cart.code, &[0xDE, 0xAD, 0xBE, 0xEF]);
        assert_eq!(cart.vector("frame copy"), Some(&[0_u8; VECTOR_LEN][..]));
        assert_eq!(cart.vector("reset"), None);
    }

    #[test]
    fn malformed_images_are_errors() {
        assert!(matches!(
            Cartridge::parse(&[]),
            Err(PmError::Truncated { .. })
        ));
        let mut bytes = fixture();
        bytes[NINTENDO_AT] = b'X';
        assert!(matches!(
            Cartridge::parse(&bytes),
            Err(PmError::BadMagic { .. })
        ));
        let bytes = fixture();
        assert!(matches!(
            Cartridge::parse(&bytes[..CODE_AT - 1]),
            Err(PmError::Truncated { .. })
        ));
    }
}
