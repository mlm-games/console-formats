//! GameCube memory card saves (GCI) and their directory entries.
//!
//! Layout from YAGCD chapter 12 (Memory Card Structure): a directory entry is
//! 0x40 bytes - game and maker codes, the image key at 0x07, a 0x20-byte
//! filename, the modification time, the image data offset, per-icon graphics
//! and animation bits, permissions, copy counter, first block and block count,
//! and the address of the two comments. A GCI file is that entry followed by
//! the file data, 0x2000 bytes per block.

use crate::common::bytes;

pub const DIR_ENTRY_LEN: usize = 0x40;
pub const BLOCK_LEN: usize = 0x2000;

const GAME_CODE_AT: usize = 0x00;
const GAME_CODE_LEN: usize = 4;
const MAKER_CODE_AT: usize = 0x04;
const MAKER_CODE_LEN: usize = 2;
const IMAGE_KEY_AT: usize = 0x07;
const FILENAME_AT: usize = 0x08;
const FILENAME_LEN: usize = 0x20;
const MODIFIED_AT: usize = 0x28;
const IMAGE_OFFSET_AT: usize = 0x2C;
const ICON_FORMAT_AT: usize = 0x30;
const ANIMATION_SPEED_AT: usize = 0x32;
const PERMISSIONS_AT: usize = 0x34;
const COPY_COUNTER_AT: usize = 0x35;
const FIRST_BLOCK_AT: usize = 0x36;
const BLOCK_COUNT_AT: usize = 0x38;
const COMMENTS_AT: usize = 0x3C;

#[derive(Debug)]
pub enum MemcardError {
    Truncated { at: usize },
}

impl std::fmt::Display for MemcardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the memory card data ends at {at:#x}"),
        }
    }
}

impl std::error::Error for MemcardError {}

#[derive(Debug, Clone, Copy)]
pub struct DirectoryEntry<'a> {
    pub game_code: &'a [u8],
    pub maker_code: &'a [u8],
    pub image_key: u8,
    pub filename: &'a [u8],
    /// Seconds since 2000-01-01.
    pub modified: u32,
    pub image_offset: u32,
    /// Two bits per icon: graphics format.
    pub icon_format: u16,
    /// Two bits per icon: animation speed.
    pub animation_speed: u16,
    pub permissions: u8,
    pub copy_counter: u8,
    pub first_block: u16,
    pub block_count: u16,
    pub comments_offset: u32,
}

impl<'a> DirectoryEntry<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, MemcardError> {
        if src.len() < DIR_ENTRY_LEN {
            return Err(MemcardError::Truncated { at: src.len() });
        }
        Ok(Self {
            game_code: &src[GAME_CODE_AT..GAME_CODE_AT + GAME_CODE_LEN],
            maker_code: &src[MAKER_CODE_AT..MAKER_CODE_AT + MAKER_CODE_LEN],
            image_key: src[IMAGE_KEY_AT],
            filename: &src[FILENAME_AT..FILENAME_AT + FILENAME_LEN],
            modified: bytes::be32_at(src, MODIFIED_AT).unwrap_or(0),
            image_offset: bytes::be32_at(src, IMAGE_OFFSET_AT).unwrap_or(0),
            icon_format: bytes::be16_at(src, ICON_FORMAT_AT).unwrap_or(0),
            animation_speed: bytes::be16_at(src, ANIMATION_SPEED_AT).unwrap_or(0),
            permissions: src[PERMISSIONS_AT],
            copy_counter: src[COPY_COUNTER_AT],
            first_block: bytes::be16_at(src, FIRST_BLOCK_AT).unwrap_or(0),
            block_count: bytes::be16_at(src, BLOCK_COUNT_AT).unwrap_or(0),
            comments_offset: bytes::be32_at(src, COMMENTS_AT).unwrap_or(0),
        })
    }

    pub fn has_banner(&self) -> bool {
        self.image_key & 0x02 != 0
    }

    /// Icon animation runs forward or ping-pongs.
    pub fn ping_pong(&self) -> bool {
        self.image_key & 0x01 != 0
    }

    /// Banner colours are CI8 rather than RGB5A3.
    pub fn banner_ci8(&self) -> bool {
        self.image_key & 0x04 != 0
    }

    /// Two bits per icon: 0 is CI8 with a shared palette, 1 RGB5A3, 2 CI8 with
    /// a palette after each frame.
    pub fn icon_graphics(&self, icon: usize) -> Option<u8> {
        if icon >= 8 {
            return None;
        }
        Some(((self.icon_format >> (icon * 2)) & 0x03) as u8)
    }

    /// Two bits per icon: the animation speed in steps of four frames.
    pub fn icon_speed(&self, icon: usize) -> Option<u8> {
        if icon >= 8 {
            return None;
        }
        Some(((self.animation_speed >> (icon * 2)) & 0x03) as u8)
    }
}

#[derive(Debug)]
pub struct Gci<'a> {
    pub entry: DirectoryEntry<'a>,
    pub data: &'a [u8],
}

impl<'a> Gci<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, MemcardError> {
        let entry = DirectoryEntry::parse(src)?;
        let data = src
            .get(DIR_ENTRY_LEN..)
            .ok_or(MemcardError::Truncated { at: DIR_ENTRY_LEN })?;
        Ok(Self { entry, data })
    }

    /// The image data (banner and icons) within the file data.
    pub fn image_data(&self) -> Option<&'a [u8]> {
        self.data.get(self.entry.image_offset as usize..)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut out = vec![0_u8; DIR_ENTRY_LEN + BLOCK_LEN];
        out[GAME_CODE_AT..GAME_CODE_AT + GAME_CODE_LEN].copy_from_slice(b"GTST");
        out[MAKER_CODE_AT..MAKER_CODE_AT + MAKER_CODE_LEN].copy_from_slice(b"01");
        out[IMAGE_KEY_AT] = 0x07;
        out[FILENAME_AT..FILENAME_AT + 8].copy_from_slice(b"save.bin");
        out[MODIFIED_AT..MODIFIED_AT + 4].copy_from_slice(&0x1234_u32.to_be_bytes());
        out[IMAGE_OFFSET_AT..IMAGE_OFFSET_AT + 4].copy_from_slice(&0x20_u32.to_be_bytes());
        out[ICON_FORMAT_AT..ICON_FORMAT_AT + 2].copy_from_slice(&0b10_01_u16.to_be_bytes());
        out[ANIMATION_SPEED_AT..ANIMATION_SPEED_AT + 2].copy_from_slice(&0b11_01_u16.to_be_bytes());
        out[PERMISSIONS_AT] = 0x02;
        out[COPY_COUNTER_AT] = 1;
        out[FIRST_BLOCK_AT..FIRST_BLOCK_AT + 2].copy_from_slice(&0_u16.to_be_bytes());
        out[BLOCK_COUNT_AT..BLOCK_COUNT_AT + 2].copy_from_slice(&4_u16.to_be_bytes());
        out[COMMENTS_AT..COMMENTS_AT + 4].copy_from_slice(&0x80_u32.to_be_bytes());
        out[DIR_ENTRY_LEN + 0x20] = 0xAB;
        out
    }

    #[test]
    fn reads_the_directory_entry() {
        let bytes = fixture();
        let gci = Gci::parse(&bytes).unwrap();
        assert_eq!(gci.entry.game_code, b"GTST");
        assert_eq!(gci.entry.maker_code, b"01");
        assert_eq!(gci.entry.filename, &b"save.bin".repeat(4)[..]);
        assert_eq!(gci.entry.modified, 0x1234);
        assert_eq!(gci.entry.image_offset, 0x20);
        assert_eq!(gci.entry.permissions, 0x02);
        assert_eq!(gci.entry.copy_counter, 1);
        assert_eq!(gci.entry.block_count, 4);
        assert_eq!(gci.entry.comments_offset, 0x80);
        assert_eq!(gci.data.len(), BLOCK_LEN);
        assert_eq!(gci.image_data().unwrap()[0], 0xAB);
    }

    #[test]
    fn reads_the_image_key_and_icon_bits() {
        let bytes = fixture();
        let entry = DirectoryEntry::parse(&bytes).unwrap();
        assert!(entry.has_banner());
        assert!(entry.ping_pong());
        assert!(entry.banner_ci8());
        assert_eq!(entry.icon_graphics(0), Some(1));
        assert_eq!(entry.icon_graphics(1), Some(2));
        assert_eq!(entry.icon_graphics(8), None);
        assert_eq!(entry.icon_speed(0), Some(1));
        assert_eq!(entry.icon_speed(1), Some(3));
        assert_eq!(entry.icon_speed(8), None);
    }

    #[test]
    fn truncated_entries_are_errors() {
        assert!(matches!(
            DirectoryEntry::parse(&[0; DIR_ENTRY_LEN - 1]),
            Err(MemcardError::Truncated { .. })
        ));
        assert!(Gci::parse(&[0; DIR_ENTRY_LEN]).is_ok());
    }
}
