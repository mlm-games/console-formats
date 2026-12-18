//! The GX2 texture descriptor, shared by GTX files and BFFNT glyph sheets.
//!
//! Field order and offsets from the Wind Waker HD decomp's NW-LYT texture object
//! (`wwhd_src/include/nw/lyt/FontResource.h`, `TextureObject`): dimension, width, height, depth,
//! mip levels, format, anti-alias, usage, image size and pointer, mip size and pointer, tile
//! mode, swizzle, alignment, pitch, 13 mip offsets, then the view fields.

use crate::common::bytes;

pub const LEN: usize = 0x9C;

#[derive(Debug, Clone, Copy)]
pub struct TextureDescriptor {
    pub dimension: u32,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub mip_levels: u32,
    pub format: u32,
    pub anti_alias: u32,
    pub usage: u32,
    pub image_size: u32,
    pub image: u32,
    pub mip_size: u32,
    pub mipmaps: u32,
    pub tile_mode: u32,
    pub swizzle: u32,
    pub alignment: u32,
    pub pitch: u32,
    pub mip_offsets: [u32; 13],
    pub first_mip: u32,
    pub view_mip_levels: u32,
    pub first_slice: u32,
    pub slice_count: u32,
    pub components: u32,
    pub registers: [u32; 5],
}

impl TextureDescriptor {
    pub fn parse(src: &[u8], at: usize) -> Option<Self> {
        let word = |offset: usize| bytes::be32_at(src, at.checked_add(offset)?);
        let mut mip_offsets = [0_u32; 13];
        for (index, slot) in mip_offsets.iter_mut().enumerate() {
            *slot = word(0x40 + index * 4)?;
        }
        let mut registers = [0_u32; 5];
        for (index, slot) in registers.iter_mut().enumerate() {
            *slot = word(0x88 + index * 4)?;
        }
        Some(Self {
            dimension: word(0x00)?,
            width: word(0x04)?,
            height: word(0x08)?,
            depth: word(0x0C)?,
            mip_levels: word(0x10)?,
            format: word(0x14)?,
            anti_alias: word(0x18)?,
            usage: word(0x1C)?,
            image_size: word(0x20)?,
            image: word(0x24)?,
            mip_size: word(0x28)?,
            mipmaps: word(0x2C)?,
            tile_mode: word(0x30)?,
            swizzle: word(0x34)?,
            alignment: word(0x38)?,
            pitch: word(0x3C)?,
            mip_offsets,
            first_mip: word(0x74)?,
            view_mip_levels: word(0x78)?,
            first_slice: word(0x7C)?,
            slice_count: word(0x80)?,
            components: word(0x84)?,
            registers,
        })
    }

    /// GX2 tile mode 0 is a linear surface; every other mode is a tiled/swizzled one.
    pub fn is_linear(&self) -> bool {
        self.tile_mode == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_field_table() {
        let mut src = vec![0_u8; LEN];
        for (index, offset) in (0..LEN).step_by(4).enumerate() {
            src[offset..offset + 4].copy_from_slice(&(index as u32).to_be_bytes());
        }
        let descriptor = TextureDescriptor::parse(&src, 0).unwrap();
        assert_eq!(descriptor.dimension, 0);
        assert_eq!(descriptor.width, 1);
        assert_eq!(descriptor.height, 2);
        assert_eq!(descriptor.format, 5);
        assert_eq!(descriptor.mip_offsets[0], 16);
        assert_eq!(descriptor.first_mip, 29);
        assert_eq!(descriptor.registers[0], 34);
        assert!(!descriptor.is_linear());
        assert!(TextureDescriptor::parse(&src, 1).is_none());
    }
}
