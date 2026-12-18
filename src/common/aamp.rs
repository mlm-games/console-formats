//! The AAMP parameter archive (Wii U/3DS/Switch): a root list of lists and objects, each record
//! carrying its own byte size, in either byte order.
//!
//! The layout is the one the Wind Waker HD decomp's `agl::ResParameterArchive` walks
//! (`wwhd_src/include/agl/ResParameterArchive.h`): a 0x18-byte header, the type name, then the
//! root list. A list holds child lists followed by objects, an object holds parameters, and a
//! parameter is a 0xC-byte header plus its value bytes.

use super::bytes;

const MAGIC: [u8; 4] = *b"AAMP";
const HEADER_LEN: usize = 0x18;
const VERSION: u32 = 2;
const LIST_HEADER_LEN: usize = 0x10;
const OBJECT_HEADER_LEN: usize = 0x10;
const PARAM_HEADER_LEN: usize = 0xC;
const MAX_DEPTH: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endian {
    Big,
    Little,
}

impl Endian {
    fn u32(self, src: &[u8], at: usize) -> Option<u32> {
        match self {
            Self::Big => bytes::be32_at(src, at),
            Self::Little => bytes::le32_at(src, at),
        }
    }
}

#[derive(Debug)]
pub enum AampError {
    BadMagic { actual: [u8; 4] },
    UnsupportedVersion { version: u32 },
    Truncated { at: usize },
    BadHeader { at: usize, detail: &'static str },
    BadRecord { at: usize, detail: &'static str },
    TooDeep { at: usize },
}

impl std::fmt::Display for AampError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(
                f,
                "not an AAMP archive: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::UnsupportedVersion { version } => write!(f, "AAMP version {version} is not read"),
            Self::Truncated { at } => write!(f, "the AAMP archive ends at {at:#x}"),
            Self::BadHeader { at, detail } => write!(f, "bad AAMP header at {at:#x}: {detail}"),
            Self::BadRecord { at, detail } => write!(f, "bad AAMP record at {at:#x}: {detail}"),
            Self::TooDeep { at } => write!(f, "the AAMP list at {at:#x} nests too deeply"),
        }
    }
}

impl std::error::Error for AampError {}

#[derive(Debug)]
pub struct Aamp<'a> {
    endian: Endian,
    type_name: &'a [u8],
    root: List<'a>,
}

#[derive(Debug)]
pub struct List<'a> {
    pub name_hash: u32,
    pub lists: Vec<List<'a>>,
    pub objects: Vec<Object<'a>>,
    size: usize,
}

#[derive(Debug)]
pub struct Object<'a> {
    pub name_hash: u32,
    pub params: Vec<Param<'a>>,
}

#[derive(Debug)]
pub struct Param<'a> {
    pub type_id: u32,
    pub name_hash: u32,
    value: &'a [u8],
    endian: Endian,
}

impl<'a> Param<'a> {
    pub fn value(&self) -> &'a [u8] {
        self.value
    }

    pub fn as_bool(&self) -> Option<bool> {
        self.value.first().map(|&byte| byte != 0)
    }

    pub fn as_u32(&self) -> Option<u32> {
        self.endian.u32(self.value, 0)
    }

    pub fn as_i32(&self) -> Option<i32> {
        self.as_u32().map(|value| value as i32)
    }

    pub fn as_f32(&self) -> Option<f32> {
        self.as_u32().map(f32::from_bits)
    }

    pub fn as_f32s(&self) -> Vec<f32> {
        self.value
            .chunks_exact(4)
            .map(|word| match self.endian {
                Endian::Big => f32::from_be_bytes([word[0], word[1], word[2], word[3]]),
                Endian::Little => f32::from_le_bytes([word[0], word[1], word[2], word[3]]),
            })
            .collect()
    }

    pub fn as_str(&self) -> Option<&'a str> {
        let end = self
            .value
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(self.value.len());
        std::str::from_utf8(&self.value[..end]).ok()
    }
}

impl<'a> Object<'a> {
    pub fn param(&self, name_hash: u32) -> Option<&Param<'a>> {
        self.params
            .iter()
            .find(|param| param.name_hash == name_hash)
    }
}

impl<'a> List<'a> {
    pub fn size(&self) -> usize {
        self.size
    }

    pub fn list(&self, name_hash: u32) -> Option<&List<'a>> {
        self.lists.iter().find(|list| list.name_hash == name_hash)
    }

    pub fn object(&self, name_hash: u32) -> Option<&Object<'a>> {
        self.objects
            .iter()
            .find(|object| object.name_hash == name_hash)
    }

    fn read(
        src: &'a [u8],
        endian: Endian,
        at: usize,
        parent_end: usize,
        depth: usize,
    ) -> Result<Self, AampError> {
        if depth > MAX_DEPTH {
            return Err(AampError::TooDeep { at });
        }
        let header =
            bytes::slice_at(src, at, LIST_HEADER_LEN).ok_or(AampError::Truncated { at })?;
        let size = endian.u32(header, 0).ok_or(AampError::Truncated { at })? as usize;
        let name_hash = endian.u32(header, 4).ok_or(AampError::Truncated { at })?;
        let list_count = endian.u32(header, 8).ok_or(AampError::Truncated { at })?;
        let object_count = endian.u32(header, 12).ok_or(AampError::Truncated { at })?;
        if size < LIST_HEADER_LEN {
            return Err(AampError::BadRecord {
                at,
                detail: "list shorter than its header",
            });
        }
        let end = at
            .checked_add(size)
            .filter(|&end| end <= parent_end)
            .ok_or(AampError::BadRecord {
                at,
                detail: "list size out of range",
            })?;
        let mut cursor = at + LIST_HEADER_LEN;
        let mut lists = Vec::new();
        for _ in 0..list_count {
            let child = List::read(src, endian, cursor, end, depth + 1)?;
            cursor += child.size;
            lists.push(child);
        }
        let mut objects = Vec::new();
        for _ in 0..object_count {
            let (object, object_size) = Object::read(src, endian, cursor, end)?;
            cursor += object_size;
            objects.push(object);
        }
        if cursor > end {
            return Err(AampError::BadRecord {
                at,
                detail: "list count overruns its size",
            });
        }
        if src[cursor..end].iter().any(|&byte| byte != 0) {
            return Err(AampError::BadRecord {
                at: cursor,
                detail: "list has non-zero trailing bytes",
            });
        }
        Ok(Self {
            name_hash,
            lists,
            objects,
            size,
        })
    }
}

impl<'a> Object<'a> {
    fn read(
        src: &'a [u8],
        endian: Endian,
        at: usize,
        parent_end: usize,
    ) -> Result<(Self, usize), AampError> {
        let header =
            bytes::slice_at(src, at, OBJECT_HEADER_LEN).ok_or(AampError::Truncated { at })?;
        let size = endian.u32(header, 0).ok_or(AampError::Truncated { at })? as usize;
        let param_count = endian.u32(header, 4).ok_or(AampError::Truncated { at })?;
        let name_hash = endian.u32(header, 8).ok_or(AampError::Truncated { at })?;
        if size < OBJECT_HEADER_LEN {
            return Err(AampError::BadRecord {
                at,
                detail: "object shorter than its header",
            });
        }
        let end = at
            .checked_add(size)
            .filter(|&end| end <= parent_end)
            .ok_or(AampError::BadRecord {
                at,
                detail: "object size out of range",
            })?;
        let mut cursor = at + OBJECT_HEADER_LEN;
        let mut params = Vec::new();
        for _ in 0..param_count {
            let param_size = endian
                .u32(src, cursor)
                .ok_or(AampError::Truncated { at: cursor })? as usize;
            if param_size < PARAM_HEADER_LEN {
                return Err(AampError::BadRecord {
                    at: cursor,
                    detail: "parameter shorter than its header",
                });
            }
            let param_end = cursor
                .checked_add(param_size)
                .filter(|&param_end| param_end <= end)
                .ok_or(AampError::BadRecord {
                    at: cursor,
                    detail: "parameter size out of range",
                })?;
            let header = bytes::slice_at(src, cursor, PARAM_HEADER_LEN)
                .ok_or(AampError::Truncated { at: cursor })?;
            let type_id = endian
                .u32(header, 4)
                .ok_or(AampError::Truncated { at: cursor })?;
            let name_hash = endian
                .u32(header, 8)
                .ok_or(AampError::Truncated { at: cursor })?;
            let value = src
                .get(cursor + PARAM_HEADER_LEN..param_end)
                .ok_or(AampError::Truncated { at: cursor })?;
            params.push(Param {
                type_id,
                name_hash,
                value,
                endian,
            });
            cursor = param_end;
        }
        if cursor > end {
            return Err(AampError::BadRecord {
                at,
                detail: "object parameter count overruns its size",
            });
        }
        if src[cursor..end].iter().any(|&byte| byte != 0) {
            return Err(AampError::BadRecord {
                at: cursor,
                detail: "object has non-zero trailing bytes",
            });
        }
        Ok((Self { name_hash, params }, size))
    }
}

impl<'a> Aamp<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, AampError> {
        if src.len() < HEADER_LEN {
            return Err(AampError::Truncated { at: 0 });
        }
        let magic = [src[0], src[1], src[2], src[3]];
        if magic != MAGIC {
            return Err(AampError::BadMagic { actual: magic });
        }
        let endian = if bytes::be32_at(src, 4) == Some(VERSION) {
            Endian::Big
        } else if bytes::le32_at(src, 4) == Some(VERSION) {
            Endian::Little
        } else {
            return Err(AampError::UnsupportedVersion {
                version: bytes::be32_at(src, 4).unwrap_or(0),
            });
        };
        let file_size = endian
            .u32(src, 0xC)
            .ok_or(AampError::Truncated { at: 0xC })? as usize;
        if file_size > src.len() || file_size < HEADER_LEN {
            return Err(AampError::BadHeader {
                at: 0xC,
                detail: "file size out of range",
            });
        }
        let type_name_size = endian
            .u32(src, 0x14)
            .ok_or(AampError::Truncated { at: 0x14 })? as usize;
        let type_name =
            bytes::slice_at(src, HEADER_LEN, type_name_size).ok_or(AampError::BadHeader {
                at: 0x14,
                detail: "type name past the end",
            })?;
        let root_at = HEADER_LEN + type_name_size;
        if root_at >= file_size {
            return Err(AampError::BadHeader {
                at: 0x14,
                detail: "root list past the end",
            });
        }
        let root = List::read(src, endian, root_at, file_size, 0)?;
        Ok(Self {
            endian,
            type_name,
            root,
        })
    }

    pub fn endian(&self) -> Endian {
        self.endian
    }

    pub fn type_name(&self) -> &'a [u8] {
        self.type_name
    }

    pub fn root(&self) -> &List<'a> {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(big: bool) -> Vec<u8> {
        let put32 = |out: &mut Vec<u8>, value: u32| {
            out.extend_from_slice(&if big {
                value.to_be_bytes()
            } else {
                value.to_le_bytes()
            });
        };
        let type_name = b"test";
        let param_size = 0x10_u32;
        let object_size = 0x10 + param_size;
        let list_size = 0x10 + object_size;
        let file_size = (HEADER_LEN + type_name.len()) as u32 + list_size;
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        put32(&mut out, VERSION);
        put32(&mut out, 0);
        put32(&mut out, file_size);
        put32(&mut out, 0);
        put32(&mut out, type_name.len() as u32);
        out.extend_from_slice(type_name);
        put32(&mut out, list_size);
        put32(&mut out, 0x1111);
        put32(&mut out, 0);
        put32(&mut out, 1);
        put32(&mut out, object_size);
        put32(&mut out, 1);
        put32(&mut out, 0x2222);
        put32(&mut out, 0);
        put32(&mut out, param_size);
        put32(&mut out, 1);
        put32(&mut out, 0x3333);
        put32(&mut out, 1.5_f32.to_bits());
        out
    }

    #[test]
    fn both_byte_orders_read() {
        for big in [true, false] {
            let bytes = fixture(big);
            let aamp = Aamp::parse(&bytes).unwrap();
            assert_eq!(
                aamp.endian(),
                if big { Endian::Big } else { Endian::Little }
            );
            assert_eq!(aamp.type_name(), b"test");
            let root = aamp.root();
            assert_eq!(root.name_hash, 0x1111);
            let object = root.object(0x2222).unwrap();
            let param = object.param(0x3333).unwrap();
            assert_eq!(param.type_id, 1);
            assert_eq!(param.as_f32(), Some(1.5));
            assert_eq!(param.as_f32s(), vec![1.5]);
        }
    }

    #[test]
    fn malformed_archives_are_errors() {
        assert!(matches!(
            Aamp::parse(b"AAMP").unwrap_err(),
            AampError::Truncated { .. }
        ));
        let mut bytes = fixture(true);
        bytes[3] = b'X';
        assert!(matches!(
            Aamp::parse(&bytes).unwrap_err(),
            AampError::BadMagic { .. }
        ));
        let mut bytes = fixture(true);
        bytes[7] = 9;
        assert!(matches!(
            Aamp::parse(&bytes).unwrap_err(),
            AampError::UnsupportedVersion { .. }
        ));
        let mut bytes = fixture(true);
        let list_size_at = HEADER_LEN + 4;
        bytes[list_size_at..list_size_at + 4].copy_from_slice(&0xFFFF_u32.to_be_bytes());
        assert!(matches!(
            Aamp::parse(&bytes).unwrap_err(),
            AampError::BadRecord { .. }
        ));
    }
}
