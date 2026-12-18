//! BFFNT font files (Wii U NW4F): a resource header and its FONT, TGLP, CWDH, CMAP, GLGR and
//! KRNG blocks.
//!
//! The header and block walk are the NW4F resource file (`wwhd_src/include/nw/lyt/FontResource.h`:
//! `Magic`, byte order, header size, version, size, block count, then `{ tag, size }` blocks).
//! The per-block font tables are the next stage.

use crate::common::nw4f::{Block, Nw4fError, ResourceFile};

const MAGIC: [u8; 4] = *b"FFNT";

pub struct Bffnt<'a> {
    file: ResourceFile<'a>,
}

impl<'a> Bffnt<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, Nw4fError> {
        let file = ResourceFile::parse(src)?;
        let magic = file.magic();
        if magic != MAGIC {
            return Err(Nw4fError::BadMagic { actual: magic });
        }
        Ok(Self { file })
    }

    pub fn file(&self) -> &ResourceFile<'a> {
        &self.file
    }

    pub fn block(&self, tag: &[u8; 4]) -> Option<Block<'a>> {
        self.file.block(tag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut out = Vec::new();
        let payload = b"font info";
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&[0xFE, 0xFF]);
        out.extend_from_slice(&0x14_u16.to_be_bytes());
        out.extend_from_slice(&0x0004_0000_u32.to_be_bytes());
        let size = 0x14 + 8 + payload.len();
        out.extend_from_slice(&(size as u32).to_be_bytes());
        out.extend_from_slice(&1_u16.to_be_bytes());
        out.extend_from_slice(&0_u16.to_be_bytes());
        out.extend_from_slice(b"FONT");
        out.extend_from_slice(&((payload.len() + 8) as u32).to_be_bytes());
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn reads_blocks() {
        let bytes = fixture();
        let font = Bffnt::parse(&bytes).unwrap();
        assert_eq!(font.file().block_count(), 1);
        assert_eq!(font.block(b"FONT").unwrap().data, b"font info");
        assert!(font.block(b"TGLP").is_none());
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(
            Bffnt::parse(b"short"),
            Err(Nw4fError::Truncated { .. })
        ));
        let mut bytes = fixture();
        bytes[0] = 0;
        assert!(matches!(
            Bffnt::parse(&bytes),
            Err(Nw4fError::BadMagic { .. })
        ));
    }
}
