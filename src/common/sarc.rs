//! The SARC archive, shared by Wii U, 3DS and Switch tools: a SFAT node table over a SFNT name
//! table, in either byte order (the BOM field says which).

use super::bytes;

const MAGIC: [u8; 4] = *b"SARC";
const FAT_MAGIC: [u8; 4] = *b"SFAT";
const NAME_TABLE_MAGIC: [u8; 4] = *b"SFNT";
const HEADER_LEN: usize = 0x14;
const NODE_LEN: usize = 0x10;

#[derive(Debug)]
pub enum SarcError {
    BadMagic { actual: [u8; 4] },
    Truncated { at: usize },
    BadHeader { at: usize, detail: &'static str },
    BadFat { at: usize, detail: &'static str },
    BadNameTable { at: usize, detail: &'static str },
    BadEntry { index: usize, detail: &'static str },
    MissingEntry { name: String },
}

impl std::fmt::Display for SarcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(
                f,
                "not a SARC archive: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::Truncated { at } => write!(f, "the SARC archive ends at {at:#x}"),
            Self::BadHeader { at, detail } => write!(f, "bad SARC header at {at:#x}: {detail}"),
            Self::BadFat { at, detail } => write!(f, "bad SARC node table at {at:#x}: {detail}"),
            Self::BadNameTable { at, detail } => {
                write!(f, "bad SARC name table at {at:#x}: {detail}")
            }
            Self::BadEntry { index, detail } => {
                write!(f, "bad SARC entry {index}: {detail}")
            }
            Self::MissingEntry { name } => write!(f, "the archive holds no {name}"),
        }
    }
}

impl std::error::Error for SarcError {}

#[derive(Debug, Clone, Copy)]
pub struct SarcEntry<'a> {
    pub hash: u32,
    /// The entry's name bytes, absent for entries stored by hash only.
    pub name: Option<&'a [u8]>,
    pub data: &'a [u8],
}

impl<'a> SarcEntry<'a> {
    pub fn name(&self) -> Option<&'a str> {
        self.name.and_then(|name| std::str::from_utf8(name).ok())
    }
}

#[derive(Debug)]
struct RawEntry {
    hash: u32,
    name_at: Option<usize>,
    start: usize,
    end: usize,
}

#[derive(Debug)]
pub struct Sarc<'a> {
    src: &'a [u8],
    big: bool,
    hash_key: u32,
    data_offset: usize,
    entries: Vec<RawEntry>,
}

impl<'a> crate::Archive<'a> for Sarc<'a> {
    type Error = SarcError;

    fn read(&self, path: &str) -> Result<&'a [u8], Self::Error> {
        Sarc::read(self, path)
    }

    fn len(&self) -> usize {
        Sarc::len(self)
    }

    fn is_empty(&self) -> bool {
        Sarc::is_empty(self)
    }
}

pub fn name_hash(name: &[u8], key: u32) -> u32 {
    name.iter().fold(0_u32, |hash, &byte| {
        hash.wrapping_mul(key).wrapping_add(u32::from(byte))
    })
}

impl<'a> Sarc<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, SarcError> {
        if src.len() < HEADER_LEN {
            return Err(SarcError::Truncated { at: 0 });
        }
        let magic = [src[0], src[1], src[2], src[3]];
        if magic != MAGIC {
            return Err(SarcError::BadMagic { actual: magic });
        }
        let big = src[6] == 0xFE && src[7] == 0xFF;
        let u16_at = |at: usize| {
            if big {
                bytes::be16_at(src, at)
            } else {
                bytes::le16_at(src, at)
            }
        };
        let u32_at = |at: usize| {
            if big {
                bytes::be32_at(src, at)
            } else {
                bytes::le32_at(src, at)
            }
        };
        let header_len = usize::from(u16_at(4).ok_or(SarcError::Truncated { at: 4 })?);
        if header_len < HEADER_LEN || header_len > src.len() {
            return Err(SarcError::BadHeader {
                at: 4,
                detail: "header size out of range",
            });
        }
        let file_size = u32_at(8).ok_or(SarcError::Truncated { at: 8 })? as usize;
        if file_size > src.len() {
            return Err(SarcError::BadHeader {
                at: 8,
                detail: "file size past the end",
            });
        }
        let data_offset = u32_at(0xC).ok_or(SarcError::Truncated { at: 0xC })? as usize;
        if data_offset > src.len() {
            return Err(SarcError::BadHeader {
                at: 0xC,
                detail: "data offset past the end",
            });
        }
        let fat_at = header_len;
        if bytes::slice_at(src, fat_at, 4) != Some(&FAT_MAGIC[..]) {
            return Err(SarcError::BadFat {
                at: fat_at,
                detail: "missing SFAT",
            });
        }
        let fat_len = usize::from(u16_at(fat_at + 4).ok_or(SarcError::BadFat {
            at: fat_at + 4,
            detail: "SFAT header truncated",
        })?);
        if fat_len < 0xC {
            return Err(SarcError::BadFat {
                at: fat_at + 4,
                detail: "SFAT header too short",
            });
        }
        let count = usize::from(u16_at(fat_at + 6).ok_or(SarcError::BadFat {
            at: fat_at + 6,
            detail: "node count truncated",
        })?);
        let hash_key = u32_at(fat_at + 8).ok_or(SarcError::BadFat {
            at: fat_at + 8,
            detail: "hash key truncated",
        })?;
        let nodes_at = fat_at
            .checked_add(fat_len)
            .filter(|&at| at <= src.len())
            .ok_or(SarcError::BadFat {
                at: fat_at,
                detail: "node table past the end",
            })?;
        let name_table_at = nodes_at
            .checked_add(count.checked_mul(NODE_LEN).ok_or(SarcError::BadFat {
                at: nodes_at,
                detail: "node table overflow",
            })?)
            .filter(|&at| at <= src.len())
            .ok_or(SarcError::BadFat {
                at: nodes_at,
                detail: "node table past the end",
            })?;
        if bytes::slice_at(src, name_table_at, 4) != Some(&NAME_TABLE_MAGIC[..]) {
            return Err(SarcError::BadNameTable {
                at: name_table_at,
                detail: "missing SFNT",
            });
        }
        let name_table_len =
            usize::from(u16_at(name_table_at + 4).ok_or(SarcError::BadNameTable {
                at: name_table_at + 4,
                detail: "SFNT header truncated",
            })?);
        let names_at = name_table_at
            .checked_add(name_table_len)
            .filter(|&at| at <= src.len())
            .ok_or(SarcError::BadNameTable {
                at: name_table_at,
                detail: "name table past the end",
            })?;
        let mut entries = Vec::with_capacity(count);
        for index in 0..count {
            let at = nodes_at + index * NODE_LEN;
            let hash = u32_at(at).ok_or(SarcError::BadEntry {
                index,
                detail: "node truncated",
            })?;
            let attributes = u32_at(at + 4).ok_or(SarcError::BadEntry {
                index,
                detail: "node truncated",
            })?;
            let start = u32_at(at + 8).ok_or(SarcError::BadEntry {
                index,
                detail: "node truncated",
            })? as usize;
            let end = u32_at(at + 12).ok_or(SarcError::BadEntry {
                index,
                detail: "node truncated",
            })? as usize;
            if end < start {
                return Err(SarcError::BadEntry {
                    index,
                    detail: "entry range reversed",
                });
            }
            if data_offset
                .checked_add(end)
                .map(|stop| stop > src.len())
                .unwrap_or(true)
            {
                return Err(SarcError::BadEntry {
                    index,
                    detail: "entry data past the end",
                });
            }
            let name_at = if attributes >> 24 != 0 {
                let name_at = names_at
                    .checked_add((attributes & 0xFFFF) as usize * 4)
                    .filter(|&at| at < src.len())
                    .ok_or(SarcError::BadEntry {
                        index,
                        detail: "name offset past the end",
                    })?;
                if bytes::c_str_at(src, name_at).is_none() {
                    return Err(SarcError::BadEntry {
                        index,
                        detail: "name not terminated",
                    });
                }
                Some(name_at)
            } else {
                None
            };
            entries.push(RawEntry {
                hash,
                name_at,
                start,
                end,
            });
        }
        Ok(Self {
            src,
            big,
            hash_key,
            data_offset,
            entries,
        })
    }

    pub fn big_endian(&self) -> bool {
        self.big
    }

    pub fn hash_key(&self) -> u32 {
        self.hash_key
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> impl Iterator<Item = SarcEntry<'a>> + '_ {
        self.entries.iter().map(move |entry| SarcEntry {
            hash: entry.hash,
            name: entry.name_at.and_then(|at| bytes::c_str_at(self.src, at)),
            data: &self.src[self.data_offset + entry.start..self.data_offset + entry.end],
        })
    }

    pub fn read(&self, path: &str) -> Result<&'a [u8], SarcError> {
        let wanted = name_hash(path.as_bytes(), self.hash_key);
        for entry in self.entries() {
            let matches = match entry.name {
                Some(name) => name == path.as_bytes(),
                None => entry.hash == wanted,
            };
            if matches {
                return Ok(entry.data);
            }
        }
        Err(SarcError::MissingEntry {
            name: path.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(big: bool) -> Vec<u8> {
        let name = b"hello.txt";
        let payload = b"hello sarc";
        let header_len = 0x14_usize;
        let node_count = 1_u16;
        let fat_len = 0xC_usize;
        let names_at = header_len + fat_len + usize::from(node_count) * NODE_LEN;
        let name_table_len = 8_usize;
        let data_offset = names_at + name_table_len + name.len() + 1;
        let total = data_offset + payload.len();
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
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        put16(&mut out, header_len as u16);
        put16(&mut out, 0xFEFF);
        put32(&mut out, total as u32);
        put32(&mut out, data_offset as u32);
        put16(&mut out, 0x0100);
        put16(&mut out, 0);
        out.extend_from_slice(&FAT_MAGIC);
        put16(&mut out, fat_len as u16);
        put16(&mut out, node_count);
        put32(&mut out, 0x65);
        put32(&mut out, name_hash(name, 0x65));
        put32(&mut out, 0x0100_0000);
        put32(&mut out, 0);
        put32(&mut out, payload.len() as u32);
        out.extend_from_slice(&NAME_TABLE_MAGIC);
        put16(&mut out, name_table_len as u16);
        put16(&mut out, 0);
        out.extend_from_slice(name);
        out.push(0);
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn both_byte_orders_read() {
        for big in [true, false] {
            let bytes = fixture(big);
            let sarc = Sarc::parse(&bytes).unwrap();
            assert_eq!(sarc.big_endian(), big);
            assert_eq!(sarc.read("hello.txt").unwrap(), b"hello sarc");
            let entry = sarc.entries().next().unwrap();
            assert_eq!(entry.name(), Some("hello.txt"));
            assert!(matches!(
                sarc.read("missing"),
                Err(SarcError::MissingEntry { .. })
            ));
        }
    }

    #[test]
    fn malformed_archives_are_errors() {
        assert!(matches!(
            Sarc::parse(b"Nope").unwrap_err(),
            SarcError::Truncated { .. }
        ));
        let mut bytes = fixture(true);
        bytes[0x18..0x1A].copy_from_slice(&0_u16.to_be_bytes());
        assert!(matches!(
            Sarc::parse(&bytes).unwrap_err(),
            SarcError::BadFat { .. }
        ));
        let mut bytes = fixture(true);
        let len = bytes.len();
        bytes[len - 1] = 0;
        let sarc = Sarc::parse(&bytes).unwrap();
        assert_eq!(sarc.read("hello.txt").unwrap().len(), 10);
        let mut bytes = fixture(true);
        let node = 0x14 + 0xC;
        bytes[node + 12] = 0xFF;
        bytes[node + 13] = 0xFF;
        assert!(matches!(
            Sarc::parse(&bytes).unwrap_err(),
            SarcError::BadEntry { .. }
        ));
    }
}
