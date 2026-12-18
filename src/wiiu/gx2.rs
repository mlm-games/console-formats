//! The GX2 texture descriptor, shared by GTX files and BFFNT glyph sheets.
//!
//! Field order and offsets from the Wind Waker HD decomp's NW-LYT texture object
//! (`wwhd_src/include/nw/lyt/FontResource.h`, `TextureObject`): dimension, width, height, depth,
//! mip levels, format, anti-alias, usage, image size and pointer, mip size and pointer, tile
//! mode, swizzle, alignment, pitch, 13 mip offsets, then the view fields.

use wiiu_swizzle::{AaMode, Gx2Surface, SurfaceDim, SurfaceFormat, TileMode};

use crate::common::bytes;

pub const LEN: usize = 0x9C;

#[derive(Debug)]
pub enum Gx2Error {
    UnsupportedFormat { format: u32 },
    UnsupportedTileMode { tile_mode: u32 },
    UnsupportedAa { aa: u32 },
    UnsupportedDim { dim: u32 },
    Swizzle { detail: String },
}

impl std::fmt::Display for Gx2Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedFormat { format } => {
                write!(f, "GX2 surface format {format:#x} is not known")
            }
            Self::UnsupportedTileMode { tile_mode } => {
                write!(f, "GX2 tile mode {tile_mode} is not known")
            }
            Self::UnsupportedAa { aa } => write!(f, "GX2 AA mode {aa} is not known"),
            Self::UnsupportedDim { dim } => write!(f, "GX2 surface dimension {dim} is not known"),
            Self::Swizzle { detail } => write!(f, "the surface could not be deswizzled: {detail}"),
        }
    }
}

impl std::error::Error for Gx2Error {}

/// Tiled surface bytes to linear order, for the base mip of the first slice.
///
/// Block-compressed formats address 4x4 blocks, which `wiiu_swizzle` derives from the GX2
/// format; `mipmaps` is the mip data block, empty when the texture has one level.
pub fn deswizzle(
    texture: &TextureDescriptor,
    image: &[u8],
    mipmaps: &[u8],
) -> Result<Vec<u8>, Gx2Error> {
    let format = SurfaceFormat::from_repr(texture.format).ok_or(Gx2Error::UnsupportedFormat {
        format: texture.format,
    })?;
    let tile_mode =
        TileMode::from_repr(texture.tile_mode).ok_or(Gx2Error::UnsupportedTileMode {
            tile_mode: texture.tile_mode,
        })?;
    let aa = AaMode::from_repr(texture.anti_alias).ok_or(Gx2Error::UnsupportedAa {
        aa: texture.anti_alias,
    })?;
    let dim = SurfaceDim::from_repr(texture.dimension).ok_or(Gx2Error::UnsupportedDim {
        dim: texture.dimension,
    })?;
    let surface = Gx2Surface {
        dim,
        width: texture.width,
        height: texture.height,
        depth_or_array_layers: texture.depth.max(1),
        mipmap_count: texture.mip_levels.max(1),
        format,
        aa,
        usage: texture.usage,
        image_data: image,
        mipmap_data: mipmaps,
        tile_mode,
        swizzle: texture.swizzle,
        alignment: texture.alignment,
        pitch: texture.pitch,
        mipmap_offsets: texture.mip_offsets,
    };
    surface.deswizzle().map_err(|error| Gx2Error::Swizzle {
        detail: error.to_string(),
    })
}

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
    fn linear_surfaces_deswizzle_unchanged() {
        let mut src = vec![0_u8; LEN];
        src[0x00..0x04].copy_from_slice(&1_u32.to_be_bytes());
        src[0x04..0x08].copy_from_slice(&4_u32.to_be_bytes());
        src[0x08..0x0C].copy_from_slice(&4_u32.to_be_bytes());
        src[0x0C..0x10].copy_from_slice(&1_u32.to_be_bytes());
        src[0x10..0x14].copy_from_slice(&1_u32.to_be_bytes());
        src[0x14..0x18].copy_from_slice(&0x1A_u32.to_be_bytes());
        src[0x1C..0x20].copy_from_slice(&1_u32.to_be_bytes());
        src[0x30..0x34].copy_from_slice(&1_u32.to_be_bytes());
        src[0x3C..0x40].copy_from_slice(&4_u32.to_be_bytes());
        let descriptor = TextureDescriptor::parse(&src, 0).unwrap();
        let data: Vec<u8> = (0..64).map(|value| value as u8).collect();
        assert_eq!(deswizzle(&descriptor, &data, &[]).unwrap(), data);
    }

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
