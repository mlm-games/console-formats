//! BFLIM textures (Wii U NW4F): the image data, then a `FLIM` footer holding the `imag` block.
//!
//! Layout from the Wind Waker HD decomp's layout texture decoder
//! (`wwhd_src/nw/lyt/LayoutTextureDecoder.cpp`): the last 4 bytes of the region give the footer
//! offset (rounded up to 4), the footer is an NW4F resource file with magic `FLIM`, and its
//! `imag` block is `{ tag, size, width, height, alignment, format, flags }` where the low 5 flag
//! bits are the tile mode and the bits above are the swizzle.

use crate::common::bytes;
use crate::common::nw4f::{Nw4fError, ResourceFile};

const MAGIC: [u8; 4] = *b"FLIM";
const IMAGE_TAG: [u8; 4] = *b"imag";
const IMAGE_BLOCK_LEN: usize = 0x8;

pub struct Bflim<'a> {
    pub width: u16,
    pub height: u16,
    pub alignment: u16,
    pub format: u8,
    pub tile_mode: u8,
    pub swizzle: u8,
    /// The texel bytes before the footer.
    pub image: &'a [u8],
}

impl<'a> Bflim<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, Nw4fError> {
        let offset_at = src
            .len()
            .checked_sub(4)
            .ok_or(Nw4fError::Truncated { at: 0 })?;
        let offset =
            bytes::be32_at(src, offset_at).ok_or(Nw4fError::Truncated { at: offset_at })? as usize;
        let footer_at = offset
            .checked_add(3)
            .ok_or(Nw4fError::Truncated { at: offset_at })?
            & !3;
        let footer = src
            .get(footer_at..)
            .ok_or(Nw4fError::Truncated { at: footer_at })?;
        let file = ResourceFile::parse(footer)?;
        let magic = file.magic();
        if magic != MAGIC {
            return Err(Nw4fError::BadMagic { actual: magic });
        }
        let block = file.block(&IMAGE_TAG).ok_or(Nw4fError::BadHeader {
            at: footer_at,
            detail: "missing imag block",
        })?;
        if block.data.len() < IMAGE_BLOCK_LEN {
            return Err(Nw4fError::BadHeader {
                at: block.at,
                detail: "imag block truncated",
            });
        }
        let flags = block.data[7];
        Ok(Self {
            width: bytes::be16_at(block.data, 0).unwrap_or(0),
            height: bytes::be16_at(block.data, 2).unwrap_or(0),
            alignment: bytes::be16_at(block.data, 4).unwrap_or(0),
            format: block.data[6],
            tile_mode: flags & 0x1F,
            swizzle: flags >> 5,
            image: &src[..footer_at],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let image = b"TEXELS!!";
        let footer_at = image.len();
        let mut footer = Vec::new();
        footer.extend_from_slice(&MAGIC);
        footer.extend_from_slice(&[0xFE, 0xFF]);
        footer.extend_from_slice(&0x14_u16.to_be_bytes());
        footer.extend_from_slice(&0x0202_0000_u32.to_be_bytes());
        let block_len = 8 + IMAGE_BLOCK_LEN;
        let size = 0x14 + block_len;
        footer.extend_from_slice(&(size as u32).to_be_bytes());
        footer.extend_from_slice(&1_u16.to_be_bytes());
        footer.extend_from_slice(&0_u16.to_be_bytes());
        footer.extend_from_slice(&IMAGE_TAG);
        footer.extend_from_slice(&(block_len as u32).to_be_bytes());
        footer.extend_from_slice(&64_u16.to_be_bytes());
        footer.extend_from_slice(&32_u16.to_be_bytes());
        footer.extend_from_slice(&0x20_u16.to_be_bytes());
        footer.push(0x1A);
        footer.push(0b0100_0001);
        let mut out = Vec::new();
        out.extend_from_slice(image);
        out.extend_from_slice(&footer);
        out.extend_from_slice(&(footer_at as u32).to_be_bytes());
        out
    }

    #[test]
    fn reads_the_image_block() {
        let bytes = fixture();
        let flim = Bflim::parse(&bytes).unwrap();
        assert_eq!((flim.width, flim.height), (64, 32));
        assert_eq!(flim.alignment, 0x20);
        assert_eq!(flim.format, 0x1A);
        assert_eq!(flim.tile_mode, 1);
        assert_eq!(flim.swizzle, 2);
        assert_eq!(flim.image, b"TEXELS!!");
    }

    #[test]
    fn malformed_textures_are_errors() {
        assert!(matches!(
            Bflim::parse(b"abc"),
            Err(Nw4fError::Truncated { .. })
        ));
        let mut bytes = fixture();
        let last = bytes.len() - 1;
        bytes[last] = 0xFF;
        assert!(matches!(
            Bflim::parse(&bytes),
            Err(Nw4fError::Truncated { .. })
        ));
    }
}
