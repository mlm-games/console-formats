//! GameCube memory card saves (GCI) and their directory entries.
//!
//! Layout from YAGCD chapter 12 (Memory Card Structure): a directory entry is
//! 0x40 bytes - game and maker codes, the image key at 0x07, a 0x20-byte
//! filename, the modification time, the image data offset, per-icon graphics
//! and animation bits, permissions, copy counter, first block and block count,
//! and the address of the two comments. A GCI file is that entry followed by
//! the file data, 0x2000 bytes per block.

use super::image::{self, Format};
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
const BANNER_WIDTH: usize = 96;
const BANNER_HEIGHT: usize = 32;
const ICON_SIZE: usize = 32;
const PALETTE_LEN: usize = 0x200;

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

    /// The low two image key bits: 0 or 3 is no banner, 1 CI8, 2 RGB5A3.
    pub fn banner_format(&self) -> u8 {
        self.image_key & 0x03
    }

    pub fn has_banner(&self) -> bool {
        matches!(self.banner_format(), 1 | 2)
    }

    /// Icon animation runs forward or ping-pongs.
    pub fn ping_pong(&self) -> bool {
        self.image_key & 0x04 != 0
    }

    /// Banner colours are CI8 rather than RGB5A3.
    pub fn banner_ci8(&self) -> bool {
        self.banner_format() == 1
    }

    /// Two bits per icon: 0 none, 1 CI8 with a shared palette, 2 RGB5A3, 3 CI8
    /// with a palette after each frame.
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

    /// The banner and icon frames stored at `data`, the image data the entry
    /// points at. Palettes are RGB5A3 and follow the pixels they belong to.
    pub fn images<'b>(&self, data: &'b [u8]) -> Option<Vec<TiledImage<'b>>> {
        let mut at = 0;
        let mut images = Vec::new();
        if self.has_banner() {
            let format = if self.banner_ci8() {
                Format::Ci8
            } else {
                Format::Rgb5a3
            };
            let len = pixel_len(format, BANNER_WIDTH, BANNER_HEIGHT);
            let pixels = bytes::slice_at(data, at, len)?;
            at += len;
            let palette = if format == Format::Ci8 {
                let palette = bytes::slice_at(data, at, PALETTE_LEN)?;
                at += PALETTE_LEN;
                palette
            } else {
                &[]
            };
            images.push(TiledImage {
                width: BANNER_WIDTH,
                height: BANNER_HEIGHT,
                format,
                data: pixels,
                palette,
            });
        }
        let mut frames = Vec::new();
        let mut needs_shared = false;
        for icon in 0..8 {
            if self.icon_speed(icon)? == 0 {
                break;
            }
            let graphics = self.icon_graphics(icon)?;
            if graphics == 0 {
                if icon == 0 {
                    break;
                }
                continue;
            }
            let format = match graphics {
                1 | 3 => Format::Ci8,
                2 => Format::Rgb5a3,
                _ => return None,
            };
            let len = pixel_len(format, ICON_SIZE, ICON_SIZE);
            let pixels = bytes::slice_at(data, at, len)?;
            at += len;
            let palette = if format == Format::Ci8 && graphics == 3 {
                let palette = bytes::slice_at(data, at, PALETTE_LEN)?;
                at += PALETTE_LEN;
                Some(palette)
            } else {
                if format == Format::Ci8 {
                    needs_shared = true;
                }
                None
            };
            frames.push((format, pixels, palette));
        }
        let shared = if needs_shared {
            bytes::slice_at(data, at, PALETTE_LEN)?
        } else {
            &[]
        };
        for (format, pixels, palette) in frames {
            images.push(TiledImage {
                width: ICON_SIZE,
                height: ICON_SIZE,
                format,
                data: pixels,
                palette: palette.unwrap_or(shared),
            });
        }
        Some(images)
    }
}

fn pixel_len(format: Format, width: usize, height: usize) -> usize {
    let texels = width * height;
    match format {
        Format::Rgb5a3 => texels * 2,
        Format::Ci8 => texels,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TiledImage<'a> {
    pub width: usize,
    pub height: usize,
    pub format: Format,
    pub data: &'a [u8],
    pub palette: &'a [u8],
}

impl TiledImage<'_> {
    pub fn decode_rgba(&self) -> Option<Vec<u8>> {
        image::decode(
            self.format,
            self.width,
            self.height,
            self.data,
            self.palette,
        )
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

pub const CARD_BLOCK: usize = 0x2000;
pub const FILESYSTEM_BLOCKS: usize = 5;
pub const DIR_ENTRY_MAX: usize = 127;

const HEADER_AT: usize = 0x0000;
const DIRECTORY_AT: usize = 0x2000;
const BAT_AT: usize = 0x6000;
const DATA_AT: usize = 0xA000;
const FORMAT_TIME_AT: usize = 0x0C;
const CARD_ID_AT: usize = 0x14;
const CARD_SIZE_AT: usize = 0x22;
const ENCODING_AT: usize = 0x24;
const HEADER_UPDATE_AT: usize = 0x1FA;
const HEADER_CHECKSUM_AT: usize = 0x1FC;
const DIR_CHECKSUM_AT: usize = 0x1FFC;
const BAT_FREE_AT: usize = 0x06;
const BAT_LAST_AT: usize = 0x08;
const BAT_MAP_AT: usize = 0x0A;
const BAT_MAP_ENTRIES: usize = 0x0FFB;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardHeader {
    pub format_time: u64,
    pub card_id: u32,
    pub size_mbits: u16,
    pub encoding: u16,
    pub update_counter: u16,
    pub checksum: u16,
    pub inverse_checksum: u16,
}

impl CardHeader {
    pub fn parse(src: &[u8]) -> Result<Self, MemcardError> {
        if src.len() < CARD_BLOCK {
            return Err(MemcardError::Truncated { at: src.len() });
        }
        Ok(Self {
            format_time: bytes::be64_at(src, FORMAT_TIME_AT).unwrap_or(0),
            card_id: bytes::be32_at(src, CARD_ID_AT).unwrap_or(0),
            size_mbits: bytes::be16_at(src, CARD_SIZE_AT).unwrap_or(0),
            encoding: bytes::be16_at(src, ENCODING_AT).unwrap_or(0),
            update_counter: bytes::be16_at(src, HEADER_UPDATE_AT).unwrap_or(0),
            checksum: bytes::be16_at(src, HEADER_CHECKSUM_AT).unwrap_or(0),
            inverse_checksum: bytes::be16_at(src, HEADER_CHECKSUM_AT + 2).unwrap_or(0),
        })
    }
}

/// A raw memory card image: header, directory and block allocation map.
pub struct Memcard<'a> {
    pub header: CardHeader,
    pub header_block: &'a [u8],
    pub directory: &'a [u8],
    pub block_map: &'a [u8],
    pub data: &'a [u8],
}

impl<'a> Memcard<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, MemcardError> {
        let header = CardHeader::parse(src)?;
        let header_block = bytes::slice_at(src, HEADER_AT, CARD_BLOCK)
            .ok_or(MemcardError::Truncated { at: src.len() })?;
        let directory = bytes::slice_at(src, DIRECTORY_AT, CARD_BLOCK)
            .ok_or(MemcardError::Truncated { at: src.len() })?;
        let block_map = bytes::slice_at(src, BAT_AT, CARD_BLOCK)
            .ok_or(MemcardError::Truncated { at: src.len() })?;
        let data = src
            .get(DATA_AT..)
            .ok_or(MemcardError::Truncated { at: src.len() })?;
        Ok(Self {
            header,
            header_block,
            directory,
            block_map,
            data,
        })
    }

    /// The used directory entries.
    pub fn entries(&self) -> Vec<DirectoryEntry<'a>> {
        (0..DIR_ENTRY_MAX)
            .filter_map(|index| {
                let at = index * DIR_ENTRY_LEN;
                let entry = self.directory.get(at..at + DIR_ENTRY_LEN)?;
                let game_code = entry.get(..GAME_CODE_LEN)?;
                if game_code == &[0xFF; GAME_CODE_LEN][..] {
                    return None;
                }
                DirectoryEntry::parse(entry).ok()
            })
            .collect()
    }

    pub fn free_blocks(&self) -> Option<u16> {
        bytes::be16_at(self.block_map, BAT_FREE_AT)
    }

    pub fn last_allocated_block(&self) -> Option<u16> {
        bytes::be16_at(self.block_map, BAT_LAST_AT)
    }

    pub fn block_map(&self) -> Option<&'a [u8]> {
        self.block_map
            .get(BAT_MAP_AT..BAT_MAP_AT + BAT_MAP_ENTRIES * 2)
    }

    /// The file data of a directory entry, following the block allocation map.
    pub fn file(&self, entry: &DirectoryEntry) -> Option<Vec<u8>> {
        let map = self.block_map()?;
        let mut out = Vec::with_capacity(usize::from(entry.block_count) * CARD_BLOCK);
        let mut block = entry.first_block;
        for _ in 0..entry.block_count {
            let index = usize::from(block).checked_sub(FILESYSTEM_BLOCKS)?;
            let at = index.checked_mul(CARD_BLOCK)?;
            out.extend_from_slice(self.data.get(at..at.checked_add(CARD_BLOCK)?)?);
            let next = bytes::be16_at(map, index * 2)?;
            if next == 0xFFFF {
                break;
            }
            block = next;
        }
        Some(out)
    }

    pub fn header_checksums_ok(&self) -> bool {
        checksums_match(self.header_block, HEADER_CHECKSUM_AT)
    }

    pub fn directory_checksums_ok(&self) -> bool {
        checksums_match(self.directory, DIR_CHECKSUM_AT)
    }

    pub fn block_map_checksums_ok(&self) -> bool {
        let (Some(sum), Some(inverse)) = (
            bytes::be16_at(self.block_map, 0),
            bytes::be16_at(self.block_map, 2),
        ) else {
            return false;
        };
        checksums(self.block_map.get(4..).unwrap_or(&[]))
            .map(|(c1, c2)| c1 == sum && c2 == inverse)
            .unwrap_or(false)
    }
}

fn checksums_match(block: &[u8], checksum_at: usize) -> bool {
    let (Some(sum), Some(inverse)) = (
        bytes::be16_at(block, checksum_at),
        bytes::be16_at(block, checksum_at + 2),
    ) else {
        return false;
    };
    checksums(block.get(..checksum_at).unwrap_or(&[]))
        .map(|(c1, c2)| c1 == sum && c2 == inverse)
        .unwrap_or(false)
}

/// The additive checksum and its inverse over big-endian u16 words, as the
/// card's header, directory and block map store them.
pub fn checksums(data: &[u8]) -> Option<(u16, u16)> {
    if data.len() % 2 != 0 {
        return None;
    }
    let mut sum = 0_u16;
    let mut inverse = 0_u16;
    for pair in data.chunks_exact(2) {
        let value = u16::from_be_bytes([pair[0], pair[1]]);
        sum = sum.wrapping_add(value);
        inverse = inverse.wrapping_add(value ^ 0xFFFF);
    }
    if sum == 0xFFFF {
        sum = 0;
    }
    if inverse == 0xFFFF {
        inverse = 0;
    }
    Some((sum, inverse))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut out = vec![0_u8; DIR_ENTRY_LEN + BLOCK_LEN];
        out[GAME_CODE_AT..GAME_CODE_AT + GAME_CODE_LEN].copy_from_slice(b"GTST");
        out[MAKER_CODE_AT..MAKER_CODE_AT + MAKER_CODE_LEN].copy_from_slice(b"01");
        out[IMAGE_KEY_AT] = 0x05;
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
        assert_eq!(&gci.entry.filename[..8], b"save.bin");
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

    fn image_entry(image_key: u8, icon_format: u16, animation_speed: u16) -> Vec<u8> {
        let mut out = vec![0_u8; DIR_ENTRY_LEN];
        out[IMAGE_KEY_AT] = image_key;
        out[ICON_FORMAT_AT..ICON_FORMAT_AT + 2].copy_from_slice(&icon_format.to_be_bytes());
        out[ANIMATION_SPEED_AT..ANIMATION_SPEED_AT + 2]
            .copy_from_slice(&animation_speed.to_be_bytes());
        out
    }

    #[test]
    fn reads_banner_and_icon_images() {
        let entry_bytes = image_entry(0x02, 0b10, 0b01);
        let entry = DirectoryEntry::parse(&entry_bytes).unwrap();
        let mut data = vec![0_u8; 0x1800 + 0x800];
        data[0..2].copy_from_slice(&0xFC00_u16.to_be_bytes());
        data[0x1800..0x1802].copy_from_slice(&0x83E0_u16.to_be_bytes());
        let images = entry.images(&data).unwrap();
        assert_eq!(images.len(), 2);
        assert_eq!((images[0].width, images[0].height), (96, 32));
        assert_eq!(images[0].format, Format::Rgb5a3);
        assert_eq!(&images[0].decode_rgba().unwrap()[..4], &[255, 0, 0, 255]);
        assert_eq!((images[1].width, images[1].height), (32, 32));
        assert_eq!(&images[1].decode_rgba().unwrap()[..4], &[0, 255, 0, 255]);
    }

    #[test]
    fn reads_ci8_images_with_shared_palettes() {
        let entry_bytes = image_entry(0x05, 0b0101, 0b1111);
        let entry = DirectoryEntry::parse(&entry_bytes).unwrap();
        let banner_palette = 0xC00;
        let icons = banner_palette + 0x200;
        let shared = icons + 0x800;
        let mut data = vec![0_u8; shared + 0x200];
        data[banner_palette..banner_palette + 2].copy_from_slice(&0xFC00_u16.to_be_bytes());
        data[shared..shared + 2].copy_from_slice(&0x83E0_u16.to_be_bytes());
        let images = entry.images(&data).unwrap();
        assert_eq!(images.len(), 3);
        assert_eq!(images[0].format, Format::Ci8);
        assert_eq!(images[0].palette.len(), 0x200);
        assert_eq!(images[1].palette.len(), 0x200);
        assert_eq!(images[2].palette, images[1].palette);
        assert_eq!(&images[0].decode_rgba().unwrap()[..4], &[255, 0, 0, 255]);
        assert_eq!(&images[1].decode_rgba().unwrap()[..4], &[0, 255, 0, 255]);
    }

    fn card_fixture() -> Vec<u8> {
        let mut out = vec![0_u8; CARD_BLOCK * (FILESYSTEM_BLOCKS + 1)];
        out[DIRECTORY_AT..DIRECTORY_AT + CARD_BLOCK].fill(0xFF);
        out[FORMAT_TIME_AT..FORMAT_TIME_AT + 8].copy_from_slice(&0x1234_u64.to_be_bytes());
        out[CARD_ID_AT..CARD_ID_AT + 4].copy_from_slice(&0xABCD_u32.to_be_bytes());
        out[CARD_SIZE_AT..CARD_SIZE_AT + 2].copy_from_slice(&0x40_u16.to_be_bytes());
        out[HEADER_UPDATE_AT..HEADER_UPDATE_AT + 2].copy_from_slice(&3_u16.to_be_bytes());
        let (sum, inv) = checksums(&out[..HEADER_CHECKSUM_AT]).unwrap();
        out[HEADER_CHECKSUM_AT..HEADER_CHECKSUM_AT + 2].copy_from_slice(&sum.to_be_bytes());
        out[HEADER_CHECKSUM_AT + 2..HEADER_CHECKSUM_AT + 4].copy_from_slice(&inv.to_be_bytes());

        out[DIRECTORY_AT..DIRECTORY_AT + 4].copy_from_slice(b"GTST");
        out[DIRECTORY_AT + FIRST_BLOCK_AT..DIRECTORY_AT + FIRST_BLOCK_AT + 2]
            .copy_from_slice(&5_u16.to_be_bytes());
        out[DIRECTORY_AT + BLOCK_COUNT_AT..DIRECTORY_AT + BLOCK_COUNT_AT + 2]
            .copy_from_slice(&1_u16.to_be_bytes());
        out[DIRECTORY_AT + 0x1FFA..DIRECTORY_AT + 0x1FFC].copy_from_slice(&5_u16.to_be_bytes());
        let (sum, inv) = checksums(&out[DIRECTORY_AT..DIRECTORY_AT + DIR_CHECKSUM_AT]).unwrap();
        out[DIRECTORY_AT + DIR_CHECKSUM_AT..DIRECTORY_AT + DIR_CHECKSUM_AT + 2]
            .copy_from_slice(&sum.to_be_bytes());
        out[DIRECTORY_AT + DIR_CHECKSUM_AT + 2..DIRECTORY_AT + DIR_CHECKSUM_AT + 4]
            .copy_from_slice(&inv.to_be_bytes());

        out[BAT_AT + BAT_FREE_AT..BAT_AT + BAT_FREE_AT + 2]
            .copy_from_slice(&0x7F_u16.to_be_bytes());
        out[BAT_AT + 4..BAT_AT + 6].copy_from_slice(&1_u16.to_be_bytes());
        let (sum, inv) = checksums(&out[BAT_AT + 4..BAT_AT + CARD_BLOCK]).unwrap();
        out[BAT_AT..BAT_AT + 2].copy_from_slice(&sum.to_be_bytes());
        out[BAT_AT + 2..BAT_AT + 4].copy_from_slice(&inv.to_be_bytes());
        out[DATA_AT..DATA_AT + 4].copy_from_slice(&[0xAA; 4]);
        out
    }

    #[test]
    fn reads_a_raw_card() {
        let bytes = card_fixture();
        let card = Memcard::parse(&bytes).unwrap();
        assert_eq!(card.header.format_time, 0x1234);
        assert_eq!(card.header.card_id, 0xABCD);
        assert_eq!(card.header.size_mbits, 0x40);
        assert_eq!(card.header.update_counter, 3);
        assert!(card.header_checksums_ok());
        assert!(card.directory_checksums_ok());
        assert!(card.block_map_checksums_ok());
        assert_eq!(card.free_blocks(), Some(0x7F));
        assert_eq!(card.last_allocated_block(), Some(0));
        assert_eq!(card.block_map().unwrap().len(), 0xFFB * 2);
        assert_eq!(
            checksums(&bytes[BAT_AT + 4..BAT_AT + CARD_BLOCK]),
            Some((0x80, 0xEF82))
        );
        let entries = card.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].game_code, b"GTST");
        let file = card.file(&entries[0]).unwrap();
        assert_eq!(file.len(), CARD_BLOCK);
        assert_eq!(&file[..4], &[0xAA; 4]);
        let mut broken = bytes;
        broken[DIRECTORY_AT + 0x40] ^= 0xFF;
        let card = Memcard::parse(&broken).unwrap();
        assert!(!card.directory_checksums_ok());
    }

    #[test]
    fn checksums_sum_and_invert() {
        assert_eq!(checksums(&[0x00, 0x01, 0xFF, 0xFE]), Some((0, 0)));
        assert_eq!(checksums(&[0x12, 0x34]), Some((0x1234, 0xEDCB)));
        assert_eq!(checksums(&[0x12]), None);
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
