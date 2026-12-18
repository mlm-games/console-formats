//! Nintendo 64 ROMs: the cartridge header and the three dump byte orders.
//!
//! Layout from the N64brew wiki (ROM Header): at 0x00 a reserved byte and the
//! PI BSD DOM1 configuration, then the clock rate, the boot address, the
//! libultra version, the 64-bit check code, reserved bytes, the 0x14-byte game
//! title, reserved bytes, the 4-byte game code, the version and the 0xFC0-byte
//! IPL3 boot code. Dumps are big-endian (`.z64`), 16-bit byte-swapped (`.v64`)
//! or 32-bit word-swapped (`.n64`); the first word tells which, 0x80371240 in
//! big-endian.

use crate::common::bytes;

pub const HEADER_LEN: usize = 0x40;
pub const IPL3_LEN: usize = 0xFC0;

const TITLE_AT: usize = 0x20;
const TITLE_LEN: usize = 0x14;
const GAME_CODE_AT: usize = 0x3B;
const GAME_CODE_LEN: usize = 4;
const VERSION_AT: usize = 0x3F;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RomError {
    Truncated { at: usize },
    UnknownByteOrder { magic: [u8; 4] },
}

impl std::fmt::Display for RomError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the ROM ends at {at:#x}"),
            Self::UnknownByteOrder { magic } => write!(
                f,
                "the ROM starts with {:02x}{:02x}{:02x}{:02x}, not a known byte order",
                magic[0], magic[1], magic[2], magic[3]
            ),
        }
    }
}

impl std::error::Error for RomError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteOrder {
    /// `.z64`: big-endian.
    BigEndian,
    /// `.v64`: each 16-bit halfword swapped.
    ByteSwapped,
    /// `.n64`: each 32-bit word reversed.
    LittleEndian,
}

impl ByteOrder {
    /// The byte order of a dump, from its first word.
    pub fn detect(src: &[u8]) -> Option<Self> {
        let magic = src.get(..4)?;
        Some(match (magic[0], magic[1], magic[2], magic[3]) {
            (0x80, 0x37, 0x12, 0x40) => Self::BigEndian,
            (0x37, 0x80, 0x40, 0x12) => Self::ByteSwapped,
            (0x40, 0x12, 0x37, 0x80) => Self::LittleEndian,
            _ => return None,
        })
    }

    /// Swaps the data in place into big-endian order.
    pub fn normalize(self, data: &mut [u8]) {
        match self {
            Self::BigEndian => {}
            Self::ByteSwapped => {
                for pair in data.chunks_exact_mut(2) {
                    pair.swap(0, 1);
                }
            }
            Self::LittleEndian => {
                for word in data.chunks_exact_mut(4) {
                    word.reverse();
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RomHeader<'a> {
    pub order: ByteOrder,
    /// The first word: a reserved byte then the PI BSD DOM1 flags
    /// (0x80371240 in commercial ROMs).
    pub dom1: u32,
    pub clock_rate: u32,
    pub boot_address: u32,
    pub libultra_version: u32,
    pub check_code: u64,
    /// The 0x14-byte game title, ASCII or JIS X 0201, space padded.
    pub title: [u8; TITLE_LEN],
    /// The 4-byte game code: category, two unique characters, destination.
    pub game_code: [u8; GAME_CODE_LEN],
    pub version: u8,
    /// The IPL3 boot code, still in the dump's byte order.
    pub ipl3: &'a [u8],
}

impl<'a> RomHeader<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, RomError> {
        let magic = src.get(..4).ok_or(RomError::Truncated { at: 0 })?;
        let order = ByteOrder::detect(src).ok_or(RomError::UnknownByteOrder {
            magic: [magic[0], magic[1], magic[2], magic[3]],
        })?;
        let mut head = [0_u8; HEADER_LEN];
        head.copy_from_slice(src.get(..HEADER_LEN).ok_or(RomError::Truncated { at: 0 })?);
        order.normalize(&mut head);
        let word = |at: usize| bytes::be32_at(&head, at).ok_or(RomError::Truncated { at });
        let dom1 = word(0x00)?;
        let clock_rate = word(0x04)?;
        let boot_address = word(0x08)?;
        let libultra_version = word(0x0C)?;
        let check_code = (u64::from(word(0x10)?) << 32) | u64::from(word(0x14)?);
        let mut title = [0_u8; TITLE_LEN];
        title.copy_from_slice(&head[TITLE_AT..TITLE_AT + TITLE_LEN]);
        let mut game_code = [0_u8; GAME_CODE_LEN];
        game_code.copy_from_slice(&head[GAME_CODE_AT..GAME_CODE_AT + GAME_CODE_LEN]);
        let version = head[VERSION_AT];
        let ipl3 = bytes::slice_at(src, HEADER_LEN, IPL3_LEN)
            .ok_or(RomError::Truncated { at: HEADER_LEN })?;
        Ok(Self {
            order,
            dom1,
            clock_rate,
            boot_address,
            libultra_version,
            check_code,
            title,
            game_code,
            version,
            ipl3,
        })
    }

    /// The IPL3 boot code in big-endian order.
    pub fn normalized_ipl3(&self) -> Vec<u8> {
        let mut out = self.ipl3.to_vec();
        self.order.normalize(&mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn be_header() -> Vec<u8> {
        let mut out = vec![0_u8; 0x1000];
        out[0..4].copy_from_slice(&[0x80, 0x37, 0x12, 0x40]);
        out[4..8].copy_from_slice(&0x0F_u32.to_be_bytes());
        out[8..12].copy_from_slice(&0x8000_0400_u32.to_be_bytes());
        out[0x0C..0x10].copy_from_slice(&0x0000_144C_u32.to_be_bytes());
        out[0x10..0x18].copy_from_slice(&0x0123_4567_89AB_CDEF_u64.to_be_bytes());
        out[0x20..0x34].fill(b' ');
        out[0x20..0x29].copy_from_slice(b"TEST GAME");
        out[0x3B..0x3F].copy_from_slice(b"NTSE");
        out[0x3F] = 2;
        for (index, byte) in out[0x40..].iter_mut().enumerate() {
            *byte = index as u8;
        }
        out
    }

    #[test]
    fn reads_every_byte_order() {
        for order in [
            ByteOrder::BigEndian,
            ByteOrder::ByteSwapped,
            ByteOrder::LittleEndian,
        ] {
            let mut bytes = be_header();
            order.normalize(&mut bytes);
            let header = RomHeader::parse(&bytes).unwrap();
            assert_eq!(header.order, order);
            assert_eq!(header.dom1, 0x8037_1240);
            assert_eq!(header.clock_rate, 0x0F);
            assert_eq!(header.boot_address, 0x8000_0400);
            assert_eq!(header.libultra_version, 0x0000_144C);
            assert_eq!(header.check_code, 0x0123_4567_89AB_CDEF);
            assert!(header.title.starts_with(b"TEST GAME"));
            assert_eq!(header.game_code, *b"NTSE");
            assert_eq!(header.version, 2);
            assert_eq!(header.ipl3.len(), IPL3_LEN);
            let expected: Vec<u8> = (0..IPL3_LEN).map(|index| index as u8).collect();
            assert_eq!(header.normalized_ipl3(), expected);
        }
    }

    #[test]
    fn byte_orders_swap_to_big_endian() {
        assert_eq!(
            ByteOrder::detect(&[0x80, 0x37, 0x12, 0x40]),
            Some(ByteOrder::BigEndian)
        );
        assert_eq!(
            ByteOrder::detect(&[0x37, 0x80, 0x40, 0x12]),
            Some(ByteOrder::ByteSwapped)
        );
        assert_eq!(
            ByteOrder::detect(&[0x40, 0x12, 0x37, 0x80]),
            Some(ByteOrder::LittleEndian)
        );
        assert_eq!(ByteOrder::detect(&[0; 4]), None);
        let mut v64 = [0x37, 0x80, 0x40, 0x12];
        ByteOrder::ByteSwapped.normalize(&mut v64);
        assert_eq!(v64, [0x80, 0x37, 0x12, 0x40]);
        let mut n64 = [0x40, 0x12, 0x37, 0x80];
        ByteOrder::LittleEndian.normalize(&mut n64);
        assert_eq!(n64, [0x80, 0x37, 0x12, 0x40]);
        let mut z64 = [0x80, 0x37, 0x12, 0x40];
        ByteOrder::BigEndian.normalize(&mut z64);
        assert_eq!(z64, [0x80, 0x37, 0x12, 0x40]);
    }

    #[test]
    fn malformed_roms_are_errors() {
        assert!(matches!(
            RomHeader::parse(&[]),
            Err(RomError::Truncated { .. })
        ));
        assert!(matches!(
            RomHeader::parse(&[0; 4]),
            Err(RomError::UnknownByteOrder { .. })
        ));
        let bytes = be_header();
        assert!(matches!(
            RomHeader::parse(&bytes[..0x80]),
            Err(RomError::Truncated { .. })
        ));
    }
}
