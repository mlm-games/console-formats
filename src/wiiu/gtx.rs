//! The GTX texture container (Wii U GX2): a 0x20-byte `Gfx2` file header, then `BLK{` blocks
//! carrying the texture descriptor, the image and its mipmaps.
//!
//! Layout from the GTX format documentation (GTX-Extractor wiki): file header `Gfx2`,
//! header size 0x20, major/minor version, GPU version and alignment; each block header is 0x20
//! bytes (`BLK{`, header size, major/minor, block type, data size, identifier, index) and the
//! block data follows. Type 0x0B is the GX2 texture descriptor, 0x0C the image, 0x0D mipmaps.

use super::gx2::TextureDescriptor;
use crate::common::bytes;

const MAGIC: [u8; 4] = *b"Gfx2";
const BLOCK_MAGIC: [u8; 4] = *b"BLK{";
const FILE_HEADER_LEN: usize = 0x20;
const BLOCK_HEADER_LEN: usize = 0x20;
const BLOCK_TEXTURE: u32 = 0x0B;
const BLOCK_IMAGE: u32 = 0x0C;
const BLOCK_MIPMAPS: u32 = 0x0D;

#[derive(Debug)]
pub enum GtxError {
    BadMagic { actual: [u8; 4] },
    Truncated { at: usize },
    BadHeader { at: usize, detail: &'static str },
    BadBlock { at: usize, detail: &'static str },
    MissingTexture,
    MissingImage,
}

impl std::fmt::Display for GtxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(
                f,
                "not a GTX file: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::Truncated { at } => write!(f, "the GTX file ends at {at:#x}"),
            Self::BadHeader { at, detail } => write!(f, "bad GTX header at {at:#x}: {detail}"),
            Self::BadBlock { at, detail } => write!(f, "bad GTX block at {at:#x}: {detail}"),
            Self::MissingTexture => write!(f, "the GTX file carries no texture descriptor"),
            Self::MissingImage => write!(f, "the GTX file carries no image data"),
        }
    }
}

impl std::error::Error for GtxError {}

pub struct Gtx<'a> {
    pub texture: TextureDescriptor,
    pub image: &'a [u8],
    pub mipmaps: &'a [u8],
}

impl crate::Texture for Gtx<'_> {
    type Error = super::gx2::Gx2Error;

    fn width(&self) -> usize {
        self.texture.width as usize
    }

    fn height(&self) -> usize {
        self.texture.height as usize
    }

    fn decode_rgba(&self) -> Result<Vec<u8>, Self::Error> {
        Gtx::decode_rgba(self)
    }
}

impl<'a> Gtx<'a> {
    /// The image and mipmaps in linear order (`wiiu_swizzle`).
    pub fn deswizzle(&self) -> Result<Vec<u8>, super::gx2::Gx2Error> {
        super::gx2::deswizzle(&self.texture, self.image, self.mipmaps)
    }

    /// The base mip as RGBA8, deswizzled first.
    pub fn decode_rgba(&self) -> Result<Vec<u8>, super::gx2::Gx2Error> {
        let linear = self.deswizzle()?;
        super::gx2::decode_rgba(&self.texture, &linear)
    }

    pub fn parse(src: &'a [u8]) -> Result<Self, GtxError> {
        let magic = src.get(..4).ok_or(GtxError::Truncated { at: 0 })?;
        if magic != &MAGIC[..] {
            return Err(GtxError::BadMagic {
                actual: [magic[0], magic[1], magic[2], magic[3]],
            });
        }
        let header_len = bytes::be32_at(src, 4).ok_or(GtxError::Truncated { at: 4 })? as usize;
        if header_len != FILE_HEADER_LEN || header_len > src.len() {
            return Err(GtxError::BadHeader {
                at: 4,
                detail: "file header size is not 0x20",
            });
        }
        let mut cursor = header_len;
        let mut texture = None;
        let mut image = None;
        let mut mipmaps = &[][..];
        while cursor < src.len() {
            if src[cursor..].iter().all(|&byte| byte == 0) {
                break;
            }
            let magic =
                bytes::slice_at(src, cursor, 4).ok_or(GtxError::Truncated { at: cursor })?;
            if magic != &BLOCK_MAGIC[..] {
                return Err(GtxError::BadBlock {
                    at: cursor,
                    detail: "missing BLK{ magic",
                });
            }
            let block_len =
                bytes::be32_at(src, cursor + 4).ok_or(GtxError::Truncated { at: cursor })? as usize;
            if block_len < BLOCK_HEADER_LEN {
                return Err(GtxError::BadBlock {
                    at: cursor,
                    detail: "block header too short",
                });
            }
            let kind =
                bytes::be32_at(src, cursor + 0x10).ok_or(GtxError::Truncated { at: cursor })?;
            let data_len = bytes::be32_at(src, cursor + 0x14)
                .ok_or(GtxError::Truncated { at: cursor })? as usize;
            let data_at = cursor.checked_add(block_len).ok_or(GtxError::BadBlock {
                at: cursor,
                detail: "block size overflow",
            })?;
            let data = bytes::slice_at(src, data_at, data_len).ok_or(GtxError::BadBlock {
                at: cursor,
                detail: "block data past the end",
            })?;
            match kind {
                BLOCK_TEXTURE => {
                    texture =
                        Some(TextureDescriptor::parse(data, 0).ok_or(GtxError::BadBlock {
                            at: cursor,
                            detail: "texture descriptor truncated",
                        })?);
                }
                BLOCK_IMAGE => image = Some(data),
                BLOCK_MIPMAPS => mipmaps = data,
                _ => {}
            }
            cursor = cursor
                .checked_add(block_len)
                .and_then(|at| at.checked_add(data_len))
                .ok_or(GtxError::BadBlock {
                    at: cursor,
                    detail: "block size overflow",
                })?;
        }
        Ok(Self {
            texture: texture.ok_or(GtxError::MissingTexture)?,
            image: image.ok_or(GtxError::MissingImage)?,
            mipmaps,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wiiu::gx2;

    fn fixture() -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&0x20_u32.to_be_bytes());
        out.extend_from_slice(&7_u32.to_be_bytes());
        out.extend_from_slice(&1_u32.to_be_bytes());
        out.extend_from_slice(&2_u32.to_be_bytes());
        out.extend_from_slice(&1_u32.to_be_bytes());
        out.extend_from_slice(&[0; 8]);
        for kind in [BLOCK_TEXTURE, BLOCK_IMAGE] {
            let data: Vec<u8> = match kind {
                BLOCK_TEXTURE => {
                    let mut descriptor = vec![0_u8; gx2::LEN];
                    descriptor[4..8].copy_from_slice(&16_u32.to_be_bytes());
                    descriptor[8..12].copy_from_slice(&8_u32.to_be_bytes());
                    descriptor[0x30..0x34].copy_from_slice(&1_u32.to_be_bytes());
                    descriptor
                }
                _ => b"pixels".to_vec(),
            };
            out.extend_from_slice(&BLOCK_MAGIC);
            out.extend_from_slice(&(BLOCK_HEADER_LEN as u32).to_be_bytes());
            out.extend_from_slice(&1_u32.to_be_bytes());
            out.extend_from_slice(&0_u32.to_be_bytes());
            out.extend_from_slice(&kind.to_be_bytes());
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend_from_slice(&0_u32.to_be_bytes());
            out.extend_from_slice(&0_u32.to_be_bytes());
            out.extend_from_slice(&data);
        }
        out
    }

    #[test]
    fn reads_texture_and_image() {
        let bytes = fixture();
        let gtx = Gtx::parse(&bytes).unwrap();
        assert_eq!(gtx.texture.width, 16);
        assert_eq!(gtx.texture.height, 8);
        assert!(gtx.texture.is_linear());
        assert_eq!(gtx.image, b"pixels");
        assert!(gtx.mipmaps.is_empty());
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(
            Gtx::parse(b"short"),
            Err(GtxError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        bytes[0] = 0;
        assert!(matches!(Gtx::parse(&bytes), Err(GtxError::BadMagic { .. })));
        let bytes = fixture();
        assert!(matches!(
            Gtx::parse(&bytes[..0x30]),
            Err(GtxError::Truncated { .. })
        ));
    }
}
