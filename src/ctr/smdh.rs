//! SMDH application metadata (3DS): the icon and titles stored in a CXI or CIA.
//!
//! Layout from 3dbrew (SMDH): a `SMDH` magic, a version and a reserved word,
//! then sixteen 0x200-byte title records (short, long and publisher names in
//! UTF-16, one record per language), a 0x30-byte settings block (age ratings,
//! region lockout, match maker ids, flags, EULA version, preferred banner frame
//! and CEC id), eight reserved bytes, and the tiled RGB565 icons: 24x24 small
//! then 48x48 large. Multi-byte fields are little-endian.

use crate::common::bytes;

const MAGIC: [u8; 4] = *b"SMDH";
const TITLE_LEN: usize = 0x200;
const TITLE_COUNT: usize = 16;
const SHORT_LEN: usize = 0x80;
const LONG_LEN: usize = 0x100;
const PUBLISHER_LEN: usize = 0x80;
const TITLES_AT: usize = 0x08;
const SETTINGS_AT: usize = TITLES_AT + TITLE_COUNT * TITLE_LEN;
const RATINGS_AT: usize = SETTINGS_AT;
const RATINGS_LEN: usize = 16;
const REGION_AT: usize = SETTINGS_AT + 0x10;
const MATCH_MAKER_AT: usize = SETTINGS_AT + 0x14;
const MATCH_MAKER_BIT_AT: usize = SETTINGS_AT + 0x18;
const FLAGS_AT: usize = SETTINGS_AT + 0x20;
const EULA_AT: usize = SETTINGS_AT + 0x24;
const OPTIMAL_FRAME_AT: usize = SETTINGS_AT + 0x28;
const CEC_AT: usize = SETTINGS_AT + 0x2C;
const ICONS_AT: usize = 0x2040;
const SMALL_ICON_LEN: usize = 24 * 24 * 2;
const LARGE_ICON_LEN: usize = 48 * 48 * 2;
const FILE_LEN: usize = ICONS_AT + SMALL_ICON_LEN + LARGE_ICON_LEN;

#[derive(Debug)]
pub enum SmdhError {
    Truncated { at: usize },
    BadMagic { actual: [u8; 4] },
}

impl std::fmt::Display for SmdhError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the SMDH file ends at {at:#x}"),
            Self::BadMagic { actual } => write!(
                f,
                "not an SMDH file: found {:?}",
                String::from_utf8_lossy(actual)
            ),
        }
    }
}

impl std::error::Error for SmdhError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Japanese,
    English,
    French,
    German,
    Italian,
    Spanish,
    SimplifiedChinese,
    Korean,
    Dutch,
    Portuguese,
    Russian,
    TraditionalChinese,
    Other(u8),
}

impl Language {
    pub fn from_index(index: u8) -> Self {
        match index {
            0 => Self::Japanese,
            1 => Self::English,
            2 => Self::French,
            3 => Self::German,
            4 => Self::Italian,
            5 => Self::Spanish,
            6 => Self::SimplifiedChinese,
            7 => Self::Korean,
            8 => Self::Dutch,
            9 => Self::Portuguese,
            10 => Self::Russian,
            11 => Self::TraditionalChinese,
            other => Self::Other(other),
        }
    }
}

#[derive(Debug)]
pub struct Title {
    pub language: Language,
    pub short_name: String,
    pub long_name: String,
    pub publisher: String,
}

pub struct Smdh<'a> {
    pub version: u16,
    pub titles: Vec<Title>,
    pub ratings: [u8; RATINGS_LEN],
    pub region_lockout: u32,
    pub match_maker_id: u32,
    pub match_maker_bit_id: u64,
    pub flags: u32,
    pub eula_minor: u8,
    pub eula_major: u8,
    pub optimal_frame: f32,
    pub cec_id: u32,
    /// The 24x24 RGB565 icon, in 8x8 tiles.
    pub icon_small: &'a [u8],
    /// The 48x48 RGB565 icon, in 8x8 tiles.
    pub icon_large: &'a [u8],
}

impl<'a> Smdh<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, SmdhError> {
        let magic = src.get(..4).ok_or(SmdhError::Truncated { at: 0 })?;
        if magic != &MAGIC[..] {
            return Err(SmdhError::BadMagic {
                actual: [magic[0], magic[1], magic[2], magic[3]],
            });
        }
        if src.len() < FILE_LEN {
            return Err(SmdhError::Truncated { at: src.len() });
        }
        let version = bytes::le16_at(src, 4).unwrap_or(0);
        let mut titles = Vec::with_capacity(TITLE_COUNT);
        for index in 0..TITLE_COUNT {
            let at = TITLES_AT + index * TITLE_LEN;
            titles.push(Title {
                language: Language::from_index(index as u8),
                short_name: utf16le(&src[at..at + SHORT_LEN]),
                long_name: utf16le(&src[at + SHORT_LEN..at + SHORT_LEN + LONG_LEN]),
                publisher: utf16le(&src[at + SHORT_LEN + LONG_LEN..at + TITLE_LEN]),
            });
        }
        let mut ratings = [0_u8; RATINGS_LEN];
        ratings.copy_from_slice(&src[RATINGS_AT..RATINGS_AT + RATINGS_LEN]);
        Ok(Self {
            version,
            titles,
            ratings,
            region_lockout: bytes::le32_at(src, REGION_AT).unwrap_or(0),
            match_maker_id: bytes::le32_at(src, MATCH_MAKER_AT).unwrap_or(0),
            match_maker_bit_id: bytes::le64_at(src, MATCH_MAKER_BIT_AT).unwrap_or(0),
            flags: bytes::le32_at(src, FLAGS_AT).unwrap_or(0),
            eula_minor: src[EULA_AT],
            eula_major: src[EULA_AT + 1],
            optimal_frame: bytes::le_f32_at(src, OPTIMAL_FRAME_AT).unwrap_or(0.0),
            cec_id: bytes::le32_at(src, CEC_AT).unwrap_or(0),
            icon_small: &src[ICONS_AT..ICONS_AT + SMALL_ICON_LEN],
            icon_large: &src[ICONS_AT + SMALL_ICON_LEN..FILE_LEN],
        })
    }

    /// The 24x24 icon as RGBA8, deswizzled from its 8x8 tiles.
    pub fn icon_small_rgba(&self) -> Vec<u8> {
        icon_rgba(self.icon_small, 24, 24)
    }

    /// The 48x48 icon as RGBA8, deswizzled from its 8x8 tiles.
    pub fn icon_large_rgba(&self) -> Vec<u8> {
        icon_rgba(self.icon_large, 48, 48)
    }
}

/// The position of a texel within an 8x8 tile: 2x2 blocks in Morton order,
/// x fastest inside a block.
fn tile_index(x: usize, y: usize) -> usize {
    (x & 1) | ((y & 1) << 1) | ((x & 2) << 1) | ((y & 2) << 2) | ((x & 4) << 2) | ((y & 4) << 3)
}

fn expand(value: u32, bits: u32) -> u8 {
    ((value << (8 - bits)) | (value >> (bits * 2 - 8))) as u8
}

/// One RGB565 texel in the 3DS's little-endian word order.
fn rgb565(texel: u16) -> [u8; 4] {
    [
        expand(u32::from(texel >> 11), 5),
        expand(u32::from((texel >> 5) & 0x3F), 6),
        expand(u32::from(texel & 0x1F), 5),
        0xFF,
    ]
}

fn icon_rgba(data: &[u8], width: usize, height: usize) -> Vec<u8> {
    let tiles_x = width / 8;
    let mut out = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let tile = (y / 8) * tiles_x + x / 8;
            let index = tile * 64 + tile_index(x % 8, y % 8);
            let texel = u16::from_le_bytes([data[index * 2], data[index * 2 + 1]]);
            out.extend_from_slice(&rgb565(texel));
        }
    }
    out
}

fn utf16le(src: &[u8]) -> String {
    let units: Vec<u16> = src
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|&unit| unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put_utf16(out: &mut [u8], at: usize, text: &str) {
        for (index, unit) in text.encode_utf16().chain([0]).enumerate() {
            out[at + index * 2..at + index * 2 + 2].copy_from_slice(&unit.to_le_bytes());
        }
    }

    fn fixture() -> Vec<u8> {
        let mut out = vec![0_u8; FILE_LEN];
        out[..4].copy_from_slice(&MAGIC);
        out[4..6].copy_from_slice(&1_u16.to_le_bytes());
        let english = TITLES_AT + TITLE_LEN;
        put_utf16(&mut out, english, "Hello");
        put_utf16(&mut out, english + SHORT_LEN, "A longer name");
        put_utf16(&mut out, english + SHORT_LEN + LONG_LEN, "Publisher");
        out[REGION_AT..REGION_AT + 4].copy_from_slice(&0x02_u32.to_le_bytes());
        out[MATCH_MAKER_AT..MATCH_MAKER_AT + 4].copy_from_slice(&7_u32.to_le_bytes());
        out[MATCH_MAKER_BIT_AT..MATCH_MAKER_BIT_AT + 8].copy_from_slice(&9_u64.to_le_bytes());
        out[FLAGS_AT..FLAGS_AT + 4].copy_from_slice(&1_u32.to_le_bytes());
        out[EULA_AT] = 3;
        out[EULA_AT + 1] = 4;
        out[OPTIMAL_FRAME_AT..OPTIMAL_FRAME_AT + 4]
            .copy_from_slice(&1.5_f32.to_bits().to_le_bytes());
        out[CEC_AT..CEC_AT + 4].copy_from_slice(&0xABCD_u32.to_le_bytes());
        out[ICONS_AT] = 0x11;
        out[ICONS_AT + SMALL_ICON_LEN] = 0x22;
        out
    }

    #[test]
    fn reads_titles_and_settings() {
        let bytes = fixture();
        let smdh = Smdh::parse(&bytes).unwrap();
        assert_eq!(smdh.version, 1);
        assert_eq!(smdh.titles.len(), TITLE_COUNT);
        let english = &smdh.titles[1];
        assert_eq!(english.language, Language::English);
        assert_eq!(english.short_name, "Hello");
        assert_eq!(english.long_name, "A longer name");
        assert_eq!(english.publisher, "Publisher");
        assert_eq!(smdh.titles[0].language, Language::Japanese);
        assert_eq!(smdh.region_lockout, 0x02);
        assert_eq!(smdh.match_maker_id, 7);
        assert_eq!(smdh.match_maker_bit_id, 9);
        assert_eq!(smdh.flags, 1);
        assert_eq!((smdh.eula_minor, smdh.eula_major), (3, 4));
        assert_eq!(smdh.optimal_frame, 1.5);
        assert_eq!(smdh.cec_id, 0xABCD);
        assert_eq!(smdh.icon_small.len(), SMALL_ICON_LEN);
        assert_eq!(smdh.icon_small[0], 0x11);
        assert_eq!(smdh.icon_large.len(), LARGE_ICON_LEN);
        assert_eq!(smdh.icon_large[0], 0x22);
    }

    #[test]
    fn icon_tiles_are_morton_ordered() {
        let expected = [
            (0, 0),
            (1, 0),
            (0, 1),
            (1, 1),
            (2, 0),
            (3, 0),
            (2, 1),
            (3, 1),
            (0, 2),
            (1, 2),
            (0, 3),
            (1, 3),
            (2, 2),
            (3, 2),
            (2, 3),
            (3, 3),
            (4, 0),
        ];
        for (index, &(x, y)) in expected.iter().enumerate() {
            assert_eq!(tile_index(x, y), index);
        }
    }

    #[test]
    fn icons_decode_to_rgba() {
        let mut bytes = fixture();
        for pair in bytes[ICONS_AT..ICONS_AT + SMALL_ICON_LEN].chunks_exact_mut(2) {
            pair.copy_from_slice(&0xF800_u16.to_le_bytes());
        }
        for pair in bytes[ICONS_AT + SMALL_ICON_LEN..FILE_LEN].chunks_exact_mut(2) {
            pair.copy_from_slice(&0x07E0_u16.to_le_bytes());
        }
        let smdh = Smdh::parse(&bytes).unwrap();
        let small = smdh.icon_small_rgba();
        assert_eq!(small.len(), 24 * 24 * 4);
        assert!(small.chunks_exact(4).all(|px| px == &[255, 0, 0, 255][..]));
        let large = smdh.icon_large_rgba();
        assert_eq!(large.len(), 48 * 48 * 4);
        assert!(large.chunks_exact(4).all(|px| px == &[0, 255, 0, 255][..]));
    }

    #[test]
    fn malformed_metadata_is_an_error() {
        assert!(matches!(Smdh::parse(&[]), Err(SmdhError::Truncated { .. })));
        assert!(matches!(
            Smdh::parse(b"NOPE"),
            Err(SmdhError::BadMagic { .. })
        ));
        let bytes = fixture();
        assert!(matches!(
            Smdh::parse(&bytes[..0x2000]),
            Err(SmdhError::Truncated { .. })
        ));
    }
}
