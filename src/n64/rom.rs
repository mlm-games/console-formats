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

/// The advanced homebrew header convention, present when 0x3C reads `ED`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HomebrewHeader {
    /// Suggested controller hardware per port, 0 for no information.
    pub controllers: [u8; 4],
    /// Whether the ROM embeds a metadata ZIP.
    pub metadata: bool,
    /// The savetype bitfield: RTC, region-free, expansion pak and save type.
    pub save_type: u8,
}

impl HomebrewHeader {
    pub fn rtc(&self) -> bool {
        self.save_type & 0x01 != 0
    }

    pub fn region_free(&self) -> bool {
        self.save_type & 0x02 != 0
    }

    /// 0 unspecified, 1 unused, 2 recommended, 3 required.
    pub fn expansion_pak(&self) -> u8 {
        (self.save_type >> 2) & 0x03
    }

    /// 0 none, 1 4K EEPROM, 2 16K EEPROM, 3 256K SRAM, 4 768K SRAM, 5 Flash
    /// RAM, 6 1M SRAM.
    pub fn save_kind(&self) -> u8 {
        self.save_type >> 4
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
    /// The homebrew header fields, when the `ED` marker is present.
    pub homebrew: Option<HomebrewHeader>,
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
        let homebrew = if head.get(0x3C..0x3E) == Some(&b"ED"[..]) {
            Some(HomebrewHeader {
                controllers: [head[0x34], head[0x35], head[0x36], head[0x37]],
                metadata: head[0x38] & 1 != 0,
                save_type: head[VERSION_AT],
            })
        } else {
            None
        };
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
            homebrew,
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

const CHECKSUM_START: usize = 0x1000;
const CHECKSUM_LEN: usize = 0x100000;
const CHECKSUM_START_VALUE: u32 = 0xF8CA_4DDC;

/// The IPL3 check code of a big-endian ROM, as the two words stored at 0x10.
///
/// From `chksum64.c`: six accumulators over the 1 MiB after the header, with
/// bytes past the end taken as zero. `None` if the ROM is shorter than the
/// 0x1000-byte header area or not a whole number of words.
pub fn check_code(src: &[u8]) -> Option<[u32; 2]> {
    if src.len() < CHECKSUM_START || src.len() % 4 != 0 {
        return None;
    }
    let mut t1 = CHECKSUM_START_VALUE;
    let mut t2 = CHECKSUM_START_VALUE;
    let mut t3 = CHECKSUM_START_VALUE;
    let mut t4 = CHECKSUM_START_VALUE;
    let mut t5 = CHECKSUM_START_VALUE;
    let mut t6 = CHECKSUM_START_VALUE;
    for at in (CHECKSUM_START..CHECKSUM_START + CHECKSUM_LEN).step_by(4) {
        let c1 = match src.get(at..at + 4) {
            Some(bytes) => u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            None => 0,
        };
        let k1 = t6.wrapping_add(c1);
        if k1 < t6 {
            t4 = t4.wrapping_add(1);
        }
        t6 = k1;
        t3 ^= c1;
        let k1 = c1.rotate_left(c1 & 0x1F);
        t5 = t5.wrapping_add(k1);
        if c1 < t2 {
            t2 ^= k1;
        } else {
            t2 ^= t6 ^ c1;
        }
        t1 = t1.wrapping_add(c1 ^ t5);
    }
    Some([t6 ^ t4 ^ t3, t5 ^ t2 ^ t1])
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
            assert!(header.homebrew.is_none());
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
    fn reads_the_homebrew_header() {
        let mut bytes = be_header();
        bytes[0x34..0x38].copy_from_slice(&[1, 2, 3, 4]);
        bytes[0x38] = 1;
        bytes[0x3C..0x3E].copy_from_slice(b"ED");
        bytes[0x3F] = 0x21;
        let header = RomHeader::parse(&bytes).unwrap();
        let homebrew = header.homebrew.unwrap();
        assert_eq!(homebrew.controllers, [1, 2, 3, 4]);
        assert!(homebrew.metadata);
        assert!(homebrew.rtc());
        assert!(!homebrew.region_free());
        assert_eq!(homebrew.expansion_pak(), 0);
        assert_eq!(homebrew.save_kind(), 2);
    }

    #[test]
    fn check_codes_match_the_ipl3_algorithm() {
        assert_eq!(
            check_code(&[0; 0x1000]),
            Some([0xF8CA_4DDC, 0xF8CA_4DDC_u32.wrapping_mul(262_145)])
        );
        let mut rom = vec![0_u8; 0x100C];
        rom[0x1000..0x1004].copy_from_slice(&0x1234_5678_u32.to_be_bytes());
        rom[0x1004..0x1008].copy_from_slice(&0x9ABC_DEF0_u32.to_be_bytes());
        rom[0x1008..0x100C].copy_from_slice(&0xDEAD_BEEF_u32.to_be_bytes());
        assert_eq!(check_code(&rom), Some([0xD24C_7456, 0x0C10_A685]));
        assert_eq!(check_code(&[]), None);
        assert_eq!(check_code(&[0; 0x1001]), None);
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
