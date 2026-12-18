//! The TEX0 texture subfile of a BRRES file: a texture header and one image section, in the GX
//! texture formats.
//!
//! Version 3 layout (Custom Mario Kart wiki, TEX0): the common subfile header (0x18 bytes, one
//! section offset and the name offset), then the texture header at 0x18 (`flag`, width, height,
//! GX format, mipmap count, min/max LOD). Section 0 holds the tiled image followed by its
//! mipmaps; a CI image takes its palette from a PLT0 section.

use super::{BrresError, Subfile};
use crate::gc::texture_codec;

const MAGIC: [u8; 4] = *b"TEX0";
const VERSION: u32 = 3;
const HEADER_AT: usize = 0x18;
const FLAG_CI: u32 = 0x01;
const SECTION_OFFSET_AT: usize = 0x10;

pub struct Tex0<'a> {
    pub ci: bool,
    pub width: u16,
    pub height: u16,
    pub format: u32,
    pub mipmaps: u32,
    pub min_lod: f32,
    pub max_lod: f32,
    data: &'a [u8],
}

impl<'a> Tex0<'a> {
    pub fn parse(section: &'a [u8], big: bool) -> Result<Self, BrresError> {
        let subfile = Subfile::parse(section, big)?;
        if subfile.magic != MAGIC {
            return Err(BrresError::BadMagic {
                actual: subfile.magic,
            });
        }
        if subfile.version != VERSION {
            return Err(BrresError::UnsupportedVersion {
                version: subfile.version,
            });
        }
        if subfile.size as usize > section.len() {
            return Err(BrresError::BadHeader {
                at: 4,
                detail: "size past the end",
            });
        }
        let flag = subfile.u32(HEADER_AT)?;
        let width = subfile.u16(HEADER_AT + 4)?;
        let height = subfile.u16(HEADER_AT + 6)?;
        let format = subfile.u32(HEADER_AT + 8)?;
        let mipmaps = subfile.u32(HEADER_AT + 0xC)?;
        let min_lod = subfile.f32(HEADER_AT + 0x10)?;
        let max_lod = subfile.f32(HEADER_AT + 0x14)?;
        if width == 0 || height == 0 {
            return Err(BrresError::BadHeader {
                at: HEADER_AT + 4,
                detail: "zero-sized texture",
            });
        }
        let data = subfile.section(subfile.u32(SECTION_OFFSET_AT)?)?;
        Ok(Self {
            ci: flag & FLAG_CI != 0,
            width,
            height,
            format,
            mipmaps,
            min_lod,
            max_lod,
            data,
        })
    }

    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    pub fn decode_rgba(&self) -> Result<Vec<u8>, BrresError> {
        if self.ci {
            return Err(BrresError::PaletteRequired);
        }
        self.decode(None)
    }

    pub fn decode_rgba_with_palette(&self, palette: &[[u8; 4]]) -> Result<Vec<u8>, BrresError> {
        self.decode(Some(palette))
    }

    fn decode(&self, palette: Option<&[[u8; 4]]>) -> Result<Vec<u8>, BrresError> {
        let format = texture_codec::format_from_gx(self.format).map_err(|_| {
            BrresError::UnsupportedFormat {
                format: self.format,
            }
        })?;
        texture_codec::decode(self.data, self.width, self.height, format, palette).map_err(
            |error| BrresError::Decode {
                detail: error.to_string(),
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let header_at = 0x18_usize;
        let data_at = header_at + 0x1C;
        let image = vec![0x40_u8; 4 * 4 * 4];
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&((data_at + image.len()) as u32).to_be_bytes());
        out.extend_from_slice(&VERSION.to_be_bytes());
        out.extend_from_slice(&0_u32.to_be_bytes());
        out.extend_from_slice(&(data_at as u32).to_be_bytes());
        out.extend_from_slice(&0_u32.to_be_bytes());
        out.extend_from_slice(&0_u32.to_be_bytes());
        out.extend_from_slice(&4_u16.to_be_bytes());
        out.extend_from_slice(&4_u16.to_be_bytes());
        out.extend_from_slice(&6_u32.to_be_bytes());
        out.extend_from_slice(&1_u32.to_be_bytes());
        out.extend_from_slice(&0.0_f32.to_be_bytes());
        out.extend_from_slice(&1.0_f32.to_be_bytes());
        out.extend_from_slice(&0_u32.to_be_bytes());
        out.extend_from_slice(&image);
        out
    }

    #[test]
    fn rgba8_section_decodes() {
        let bytes = fixture();
        let tex = Tex0::parse(&bytes, true).unwrap();
        assert_eq!((tex.width, tex.height), (4, 4));
        assert_eq!(tex.format, 6);
        assert!(!tex.ci);
        assert_eq!(tex.data().len(), 64);
        assert_eq!(tex.decode_rgba().unwrap().len(), 64);
    }

    #[test]
    fn malformed_sections_are_errors() {
        assert!(Tex0::parse(b"TEX0", true).is_err());
        let mut bytes = fixture();
        bytes[3] = b'X';
        assert!(matches!(
            Tex0::parse(&bytes, true),
            Err(BrresError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        bytes[0x10..0x14].copy_from_slice(&0xFFFF_u32.to_be_bytes());
        assert!(matches!(
            Tex0::parse(&bytes, true),
            Err(BrresError::Truncated { .. })
        ));
    }
}
