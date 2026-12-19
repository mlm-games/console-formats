//! GameCube disc banners (`opening.bnr`): a 96x32 RGB5A3 image and the text
//! blocks the BIOS shows.
//!
//! Layout from YAGCD chapter 14.1 (BNR): the magic `BNR1` (US/JP) or `BNR2`
//! (EU), 0x1C padding bytes, the 0x1800-byte image at 0x20, then 0x140-byte
//! text blocks (game name 0x20, developer 0x20, full title 0x40, developer
//! full 0x40, description 0x80). BNR1 has one block, BNR2 six, one per
//! language. Text is ASCII or Shift-JIS.

use crate::common::bytes;

const MAGIC_1: [u8; 4] = *b"BNR1";
const MAGIC_2: [u8; 4] = *b"BNR2";
const IMAGE_AT: usize = 0x20;
const IMAGE_WIDTH: usize = 96;
const IMAGE_HEIGHT: usize = 32;
const IMAGE_LEN: usize = IMAGE_WIDTH * IMAGE_HEIGHT * 2;
const BLOCKS_AT: usize = IMAGE_AT + IMAGE_LEN;
const BLOCK_LEN: usize = 0x140;
const GAME_NAME_LEN: usize = 0x20;
const DEVELOPER_LEN: usize = 0x20;
const FULL_TITLE_LEN: usize = 0x40;
const FULL_DEVELOPER_LEN: usize = 0x40;
const DESCRIPTION_LEN: usize = 0x80;

#[derive(Debug)]
pub enum BannerError {
    Truncated { at: usize },
    BadMagic { actual: [u8; 4] },
}

impl std::fmt::Display for BannerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the banner file ends at {at:#x}"),
            Self::BadMagic { actual } => write!(
                f,
                "not a GameCube banner: found {:?}",
                String::from_utf8_lossy(actual)
            ),
        }
    }
}

impl std::error::Error for BannerError {}

#[derive(Debug, Clone, Copy)]
pub struct Description<'a> {
    pub game_name: &'a [u8],
    pub developer: &'a [u8],
    pub full_title: &'a [u8],
    pub full_developer: &'a [u8],
    pub description: &'a [u8],
}

pub struct Banner<'a> {
    /// The 96x32 RGB5A3 image, in 4x4 tiles.
    pub image: &'a [u8],
    pub descriptions: Vec<Description<'a>>,
}

impl<'a> Banner<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, BannerError> {
        let magic = src.get(..4).ok_or(BannerError::Truncated { at: 0 })?;
        let actual = [magic[0], magic[1], magic[2], magic[3]];
        let count = if actual == MAGIC_1 {
            1
        } else if actual == MAGIC_2 {
            6
        } else {
            return Err(BannerError::BadMagic { actual });
        };
        let image = bytes::slice_at(src, IMAGE_AT, IMAGE_LEN)
            .ok_or(BannerError::Truncated { at: IMAGE_AT })?;
        let mut descriptions = Vec::with_capacity(count);
        for index in 0..count {
            let at = BLOCKS_AT + index * BLOCK_LEN;
            let block = bytes::slice_at(src, at, BLOCK_LEN).ok_or(BannerError::Truncated { at })?;
            descriptions.push(Description {
                game_name: &block[..GAME_NAME_LEN],
                developer: &block[GAME_NAME_LEN..GAME_NAME_LEN + DEVELOPER_LEN],
                full_title: &block
                    [GAME_NAME_LEN + DEVELOPER_LEN..GAME_NAME_LEN + DEVELOPER_LEN + FULL_TITLE_LEN],
                full_developer: &block[GAME_NAME_LEN + DEVELOPER_LEN + FULL_TITLE_LEN
                    ..GAME_NAME_LEN + DEVELOPER_LEN + FULL_TITLE_LEN + FULL_DEVELOPER_LEN],
                description: &block[BLOCK_LEN - DESCRIPTION_LEN..],
            });
        }
        Ok(Self {
            image,
            descriptions,
        })
    }

    /// The banner image as RGBA8.
    pub fn image_rgba(&self) -> Option<Vec<u8>> {
        super::image::decode(
            super::image::Format::Rgb5a3,
            IMAGE_WIDTH,
            IMAGE_HEIGHT,
            self.image,
            &[],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(magic: [u8; 4]) -> Vec<u8> {
        let count = if magic == MAGIC_2 { 6 } else { 1 };
        let mut out = vec![0_u8; BLOCKS_AT + count * BLOCK_LEN];
        out[..4].copy_from_slice(&magic);
        out[IMAGE_AT..IMAGE_AT + 2].copy_from_slice(&0xFC00_u16.to_be_bytes());
        out[BLOCKS_AT..BLOCKS_AT + 4].copy_from_slice(b"Game");
        out[BLOCKS_AT + 0x40..BLOCKS_AT + 0x45].copy_from_slice(b"Title");
        out
    }

    #[test]
    fn reads_a_bnr1() {
        let bytes = fixture(MAGIC_1);
        let banner = Banner::parse(&bytes).unwrap();
        assert_eq!(banner.descriptions.len(), 1);
        assert_eq!(&banner.descriptions[0].game_name[..4], b"Game");
        assert_eq!(&banner.descriptions[0].full_title[..5], b"Title");
        let rgba = banner.image_rgba().unwrap();
        assert_eq!(rgba.len(), IMAGE_WIDTH * IMAGE_HEIGHT * 4);
        assert_eq!(&rgba[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn reads_a_bnr2() {
        let bytes = fixture(MAGIC_2);
        let banner = Banner::parse(&bytes).unwrap();
        assert_eq!(banner.descriptions.len(), 6);
    }

    #[test]
    fn malformed_banners_are_errors() {
        assert!(matches!(
            Banner::parse(&[]),
            Err(BannerError::Truncated { .. })
        ));
        assert!(matches!(
            Banner::parse(b"NOPE"),
            Err(BannerError::BadMagic { .. })
        ));
        let bytes = fixture(MAGIC_1);
        assert!(matches!(
            Banner::parse(&bytes[..0x100]),
            Err(BannerError::Truncated { .. })
        ));
    }
}
