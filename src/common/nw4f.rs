//! The NintendoWare resource-file header (NW4F/NW4R): a magic, byte order mark, header size,
//! version, file size and block count, followed by size-prefixed blocks.
//!
//! Layout from the Wind Waker HD decomp's NW-LYT resource reader
//! (`wwhd_src/include/nw/lyt/FontResource.h`, `ResourceHelpers.cpp`): the 0x14-byte header and
//! `{ tag, size }` blocks walked from `headerSize`, each block `size` bytes including its header.

use super::bytes;

pub const HEADER_LEN: usize = 0x14;
pub const BLOCK_HEADER_LEN: usize = 0x8;

#[derive(Debug)]
pub enum Nw4fError {
    BadMagic { actual: [u8; 4] },
    Truncated { at: usize },
    BadByteOrder { actual: [u8; 2] },
    BadHeader { at: usize, detail: &'static str },
    BadBlock { at: usize, detail: &'static str },
}

impl std::fmt::Display for Nw4fError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(
                f,
                "unexpected resource magic {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::Truncated { at } => write!(f, "the resource file ends at {at:#x}"),
            Self::BadByteOrder { actual } => {
                write!(f, "unknown byte order mark {actual:02X?}")
            }
            Self::BadHeader { at, detail } => {
                write!(f, "bad resource header at {at:#x}: {detail}")
            }
            Self::BadBlock { at, detail } => write!(f, "bad resource block at {at:#x}: {detail}"),
        }
    }
}

impl std::error::Error for Nw4fError {}

#[derive(Debug, Clone, Copy)]
pub struct Block<'a> {
    pub tag: [u8; 4],
    /// The block payload after its `{ tag, size }` header.
    pub data: &'a [u8],
    /// The payload's offset in the file.
    pub at: usize,
}

impl<'a> Block<'a> {
    pub fn tag_str(&self) -> String {
        String::from_utf8_lossy(&self.tag).into_owned()
    }
}

#[derive(Debug)]
pub struct ResourceFile<'a> {
    big: bool,
    version: u32,
    size: usize,
    block_count: u16,
    header_size: u16,
    data: &'a [u8],
}

impl<'a> ResourceFile<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Nw4fError> {
        if data.len() < HEADER_LEN {
            return Err(Nw4fError::Truncated { at: 0 });
        }
        let order = [data[4], data[5]];
        let big = match order {
            [0xFE, 0xFF] => true,
            [0xFF, 0xFE] => false,
            actual => return Err(Nw4fError::BadByteOrder { actual }),
        };
        let header_size = Self::u16_in(data, 6, big).ok_or(Nw4fError::Truncated { at: 6 })?;
        let version = Self::u32_in(data, 8, big).ok_or(Nw4fError::Truncated { at: 8 })?;
        let size = Self::u32_in(data, 0xC, big).ok_or(Nw4fError::Truncated { at: 0xC })? as usize;
        let block_count = Self::u16_in(data, 0x10, big).ok_or(Nw4fError::Truncated { at: 0x10 })?;
        if size > data.len() || size < HEADER_LEN {
            return Err(Nw4fError::BadHeader {
                at: 0xC,
                detail: "file size out of range",
            });
        }
        if usize::from(header_size) < HEADER_LEN || usize::from(header_size) > size {
            return Err(Nw4fError::BadHeader {
                at: 6,
                detail: "header size out of range",
            });
        }
        let file = Self {
            big,
            version,
            size,
            block_count,
            header_size,
            data,
        };
        let mut at = usize::from(header_size);
        for _ in 0..block_count {
            let block = file.block_at(at).ok_or(Nw4fError::BadBlock {
                at,
                detail: "block header out of range",
            })?;
            at =
                at.checked_add(BLOCK_HEADER_LEN + block.data.len())
                    .ok_or(Nw4fError::BadBlock {
                        at,
                        detail: "block size overflow",
                    })?;
        }
        if at > size {
            return Err(Nw4fError::BadBlock {
                at,
                detail: "blocks past the end",
            });
        }
        Ok(file)
    }

    fn u16_in(data: &[u8], at: usize, big: bool) -> Option<u16> {
        if big {
            bytes::be16_at(data, at)
        } else {
            bytes::le16_at(data, at)
        }
    }

    fn u32_in(data: &[u8], at: usize, big: bool) -> Option<u32> {
        if big {
            bytes::be32_at(data, at)
        } else {
            bytes::le32_at(data, at)
        }
    }

    fn block_at(&self, at: usize) -> Option<Block<'a>> {
        let tag = self.data.get(at..at + 4)?;
        let size = self.u32(at + 4)? as usize;
        if size < BLOCK_HEADER_LEN {
            return None;
        }
        let end = at.checked_add(size)?;
        if end > self.size {
            return None;
        }
        Some(Block {
            tag: [tag[0], tag[1], tag[2], tag[3]],
            data: self.data.get(at + BLOCK_HEADER_LEN..end)?,
            at: at + BLOCK_HEADER_LEN,
        })
    }

    pub fn big_endian(&self) -> bool {
        self.big
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn size(&self) -> usize {
        self.size
    }

    pub fn block_count(&self) -> u16 {
        self.block_count
    }

    pub fn header_size(&self) -> u16 {
        self.header_size
    }

    pub fn magic(&self) -> [u8; 4] {
        [self.data[0], self.data[1], self.data[2], self.data[3]]
    }

    pub fn u16(&self, at: usize) -> Option<u16> {
        Self::u16_in(self.data, at, self.big)
    }

    pub fn u32(&self, at: usize) -> Option<u32> {
        Self::u32_in(self.data, at, self.big)
    }

    pub fn f32(&self, at: usize) -> Option<f32> {
        self.u32(at).map(f32::from_bits)
    }

    pub fn blocks(&self) -> impl Iterator<Item = Block<'a>> + '_ {
        let mut at = usize::from(self.header_size);
        (0..self.block_count).filter_map(move |_| {
            let block = self.block_at(at)?;
            at += BLOCK_HEADER_LEN + block.data.len();
            Some(block)
        })
    }

    pub fn block(&self, tag: &[u8; 4]) -> Option<Block<'a>> {
        self.blocks().find(|block| &block.tag == tag)
    }
}

/// A NUL-terminated UTF-8 name inside a fixed field.
pub fn name_at(src: &[u8], at: usize, max: usize) -> Option<&str> {
    let field = bytes::slice_at(src, at, max)?;
    let end = field
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(field.len());
    std::str::from_utf8(&field[..end]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(order: [u8; 2], big: bool) -> Vec<u8> {
        let put16 = |out: &mut Vec<u8>, value: u16| {
            out.extend_from_slice(&if big {
                value.to_be_bytes()
            } else {
                value.to_le_bytes()
            });
        };
        let put32 = |out: &mut Vec<u8>, value: u32| {
            out.extend_from_slice(&if big {
                value.to_be_bytes()
            } else {
                value.to_le_bytes()
            });
        };
        let block_data = b"payload";
        let block_size = BLOCK_HEADER_LEN + block_data.len();
        let mut out = Vec::new();
        out.extend_from_slice(b"TEST");
        out.extend_from_slice(&order);
        put16(&mut out, HEADER_LEN as u16);
        put32(&mut out, 0x0004_0000);
        put32(&mut out, (HEADER_LEN + block_size) as u32);
        put16(&mut out, 1);
        put16(&mut out, 0);
        out.extend_from_slice(b"blk1");
        put32(&mut out, block_size as u32);
        out.extend_from_slice(block_data);
        out
    }

    #[test]
    fn both_byte_orders_read() {
        for (order, big) in [([0xFE, 0xFF], true), ([0xFF, 0xFE], false)] {
            let bytes = fixture(order, big);
            let file = ResourceFile::parse(&bytes).unwrap();
            assert_eq!(file.big_endian(), big);
            assert_eq!(file.magic(), *b"TEST");
            assert_eq!(file.block_count(), 1);
            let block = file.block(b"blk1").unwrap();
            assert_eq!(block.data, b"payload");
            assert_eq!(block.tag_str(), "blk1");
            assert_eq!(file.blocks().count(), 1);
        }
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(
            ResourceFile::parse(b"short"),
            Err(Nw4fError::Truncated { .. })
        ));
        let mut bytes = fixture([0xFE, 0xFF], true);
        bytes[4] = 0;
        assert!(matches!(
            ResourceFile::parse(&bytes),
            Err(Nw4fError::BadByteOrder { .. })
        ));
        let mut bytes = fixture([0xFE, 0xFF], true);
        let last = bytes.len() - 1;
        bytes[12..16].copy_from_slice(&(last as u32 - 4).to_be_bytes());
        assert!(matches!(
            ResourceFile::parse(&bytes),
            Err(Nw4fError::BadBlock { .. })
        ));
    }
}
