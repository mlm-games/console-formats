//! The TPL texture container (GameCube and Wii): a texture table whose entries point at a GX
//! texture header and an optional palette header.

use crate::common::bytes;
use crate::gc::texture_codec;

const MAGIC: u32 = 0x0020_AF30;
const TEXTURE_HEADER_LEN: usize = 0x24;
const PALETTE_HEADER_LEN: usize = 0xC;

#[derive(Debug)]
pub enum TplError {
    BadMagic { actual: u32 },
    Truncated { at: usize },
    BadHeader { at: usize, detail: &'static str },
    BadTexture { index: usize, detail: &'static str },
    UnsupportedFormat { format: u32 },
    UnsupportedPalette { format: u32 },
    Decode { index: usize, detail: String },
}

impl std::fmt::Display for TplError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(f, "not a TPL file: magic {actual:#010x}"),
            Self::Truncated { at } => write!(f, "the TPL file ends at {at:#x}"),
            Self::BadHeader { at, detail } => write!(f, "bad TPL header at {at:#x}: {detail}"),
            Self::BadTexture { index, detail } => {
                write!(f, "bad TPL texture {index}: {detail}")
            }
            Self::UnsupportedFormat { format } => {
                write!(f, "GX texture format {format} is not supported")
            }
            Self::UnsupportedPalette { format } => {
                write!(f, "palette format {format} is not supported")
            }
            Self::Decode { index, detail } => {
                write!(f, "TPL texture {index} could not be decoded: {detail}")
            }
        }
    }
}

impl std::error::Error for TplError {}

#[derive(Debug)]
struct RawTexture {
    width: u16,
    height: u16,
    format: u32,
    wrap_s: u32,
    wrap_t: u32,
    min_filter: u32,
    mag_filter: u32,
    data_at: usize,
    palette: Option<RawPalette>,
}

#[derive(Debug)]
struct RawPalette {
    format: u32,
    count: u16,
    data_at: usize,
}

#[derive(Clone, Copy)]
pub struct Palette<'a> {
    pub format: u32,
    pub count: u16,
    pub data: &'a [u8],
}

pub struct Texture<'a> {
    pub index: usize,
    pub width: u16,
    pub height: u16,
    pub format: u32,
    pub wrap_s: u32,
    pub wrap_t: u32,
    pub min_filter: u32,
    pub mag_filter: u32,
    data: &'a [u8],
    palette: Option<Palette<'a>>,
}

#[derive(Debug)]
pub struct Tpl<'a> {
    src: &'a [u8],
    textures: Vec<RawTexture>,
}

impl<'a> Texture<'a> {
    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    pub fn palette(&self) -> Option<Palette<'a>> {
        self.palette
    }

    pub fn decode_rgba(&self) -> Result<Vec<u8>, TplError> {
        let format = texture_codec::format_from_gx(self.format).map_err(|_| {
            TplError::UnsupportedFormat {
                format: self.format,
            }
        })?;
        let palette = match self.palette {
            Some(palette) => {
                let palette_format = texture_codec::palette_format_from_gx(palette.format)
                    .map_err(|_| TplError::UnsupportedPalette {
                        format: palette.format,
                    })?;
                Some((palette.data, palette_format, palette.count))
            }
            None => None,
        };
        texture_codec::decode_with_palette_raw(self.data, self.width, self.height, format, palette)
            .map_err(|error| TplError::Decode {
                index: self.index,
                detail: error.to_string(),
            })
    }
}

impl crate::Texture for Texture<'_> {
    type Error = TplError;

    fn width(&self) -> usize {
        usize::from(self.width)
    }

    fn height(&self) -> usize {
        usize::from(self.height)
    }

    fn decode_rgba(&self) -> Result<Vec<u8>, Self::Error> {
        Texture::decode_rgba(self)
    }
}

impl<'a> Tpl<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, TplError> {
        let magic = bytes::be32_at(src, 0).ok_or(TplError::Truncated { at: 0 })?;
        if magic != MAGIC {
            return Err(TplError::BadMagic { actual: magic });
        }
        let count = bytes::be32_at(src, 4).ok_or(TplError::Truncated { at: 4 })? as usize;
        let table_at = bytes::be32_at(src, 8).ok_or(TplError::Truncated { at: 8 })? as usize;
        if table_at
            .checked_add(count.checked_mul(8).ok_or(TplError::BadHeader {
                at: table_at,
                detail: "texture table overflow",
            })?)
            .map(|end| end > src.len())
            != Some(false)
        {
            return Err(TplError::BadHeader {
                at: table_at,
                detail: "texture table out of range",
            });
        }
        let mut textures = Vec::with_capacity(count);
        for index in 0..count {
            let entry = table_at + index * 8;
            let texture_at =
                bytes::be32_at(src, entry).ok_or(TplError::Truncated { at: entry })? as usize;
            let palette_at = bytes::be32_at(src, entry + 4)
                .ok_or(TplError::Truncated { at: entry + 4 })?
                as usize;
            let header = bytes::slice_at(src, texture_at, TEXTURE_HEADER_LEN).ok_or(
                TplError::BadTexture {
                    index,
                    detail: "texture header out of range",
                },
            )?;
            let height = bytes::be16_at(header, 0).unwrap_or(0);
            let width = bytes::be16_at(header, 2).unwrap_or(0);
            let format = bytes::be32_at(header, 4).unwrap_or(0);
            let data_at = bytes::be32_at(header, 8).unwrap_or(0) as usize;
            if width == 0 || height == 0 {
                return Err(TplError::BadTexture {
                    index,
                    detail: "zero-sized texture",
                });
            }
            if data_at >= src.len() {
                return Err(TplError::BadTexture {
                    index,
                    detail: "texture data out of range",
                });
            }
            let palette = if palette_at == 0 {
                None
            } else {
                let header = bytes::slice_at(src, palette_at, PALETTE_HEADER_LEN).ok_or(
                    TplError::BadTexture {
                        index,
                        detail: "palette header out of range",
                    },
                )?;
                let format = bytes::be32_at(header, 0).unwrap_or(0);
                let data_at = bytes::be32_at(header, 4).unwrap_or(0) as usize;
                let count = bytes::be16_at(header, 8).unwrap_or(0);
                if data_at >= src.len() || count == 0 {
                    return Err(TplError::BadTexture {
                        index,
                        detail: "palette data out of range",
                    });
                }
                Some(RawPalette {
                    format,
                    count,
                    data_at,
                })
            };
            textures.push(RawTexture {
                width,
                height,
                format,
                wrap_s: bytes::be32_at(header, 0xC).unwrap_or(0),
                wrap_t: bytes::be32_at(header, 0x10).unwrap_or(0),
                min_filter: bytes::be32_at(header, 0x14).unwrap_or(0),
                mag_filter: bytes::be32_at(header, 0x18).unwrap_or(0),
                data_at,
                palette,
            });
        }
        Ok(Self { src, textures })
    }

    pub fn len(&self) -> usize {
        self.textures.len()
    }

    pub fn is_empty(&self) -> bool {
        self.textures.is_empty()
    }

    pub fn textures(&self) -> impl Iterator<Item = Texture<'a>> + '_ {
        self.textures
            .iter()
            .enumerate()
            .map(move |(index, raw)| Texture {
                index,
                width: raw.width,
                height: raw.height,
                format: raw.format,
                wrap_s: raw.wrap_s,
                wrap_t: raw.wrap_t,
                min_filter: raw.min_filter,
                mag_filter: raw.mag_filter,
                data: &self.src[raw.data_at..],
                palette: raw.palette.as_ref().map(|palette| Palette {
                    format: palette.format,
                    count: palette.count,
                    data: &self.src[palette.data_at..],
                }),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(
        format: u32,
        width: u16,
        height: u16,
        data: &[u8],
        palette: Option<(u32, u16, &[u8])>,
    ) -> Vec<u8> {
        let table_at = 0xC_usize;
        let texture_at = table_at + 8;
        let palette_at = if palette.is_some() {
            texture_at + TEXTURE_HEADER_LEN
        } else {
            0
        };
        let data_at =
            texture_at + TEXTURE_HEADER_LEN + palette.map(|_| PALETTE_HEADER_LEN).unwrap_or(0);
        let palette_data_at = data_at + data.len();
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC.to_be_bytes());
        out.extend_from_slice(&1_u32.to_be_bytes());
        out.extend_from_slice(&(table_at as u32).to_be_bytes());
        out.extend_from_slice(&(texture_at as u32).to_be_bytes());
        out.extend_from_slice(&(palette_at as u32).to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&format.to_be_bytes());
        out.extend_from_slice(&(data_at as u32).to_be_bytes());
        out.extend_from_slice(&[0; 4 * 4]);
        out.extend_from_slice(&[0; 8]);
        if let Some((palette_format, count, palette_data)) = palette {
            out.extend_from_slice(&palette_format.to_be_bytes());
            out.extend_from_slice(&(palette_data_at as u32).to_be_bytes());
            out.extend_from_slice(&count.to_be_bytes());
            out.extend_from_slice(&[0; 2]);
            out.extend_from_slice(data);
            out.extend_from_slice(palette_data);
        } else {
            out.extend_from_slice(data);
        }
        out
    }

    #[test]
    fn rgba8_decodes() {
        let data = vec![0x40; 4 * 4 * 4];
        let bytes = fixture(6, 4, 4, &data, None);
        let tpl = Tpl::parse(&bytes).unwrap();
        let texture = tpl.textures().next().unwrap();
        assert_eq!((texture.width, texture.height), (4, 4));
        let rgba = texture.decode_rgba().unwrap();
        assert_eq!(rgba.len(), 4 * 4 * 4);
    }

    #[test]
    fn paletted_decodes() {
        let data = vec![0x12; 32];
        let palette = vec![0xFF; 32];
        let bytes = fixture(0, 8, 8, &data, Some((0, 16, &palette)));
        let tpl = Tpl::parse(&bytes).unwrap();
        let texture = tpl.textures().next().unwrap();
        assert_eq!(texture.palette().unwrap().count, 16);
        assert_eq!(texture.decode_rgba().unwrap().len(), 8 * 8 * 4);
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(
            Tpl::parse(b"short").unwrap_err(),
            TplError::BadMagic { .. }
        ));
        let mut bytes = fixture(6, 4, 4, &[0; 64], None);
        bytes[3] = 0;
        assert!(matches!(
            Tpl::parse(&bytes).unwrap_err(),
            TplError::BadMagic { .. }
        ));
        let mut bytes = fixture(6, 4, 4, &[0; 64], None);
        let table = 0xC;
        bytes[table + 3] = 0xFF;
        assert!(matches!(
            Tpl::parse(&bytes).unwrap_err(),
            TplError::BadTexture { .. }
        ));
    }
}
