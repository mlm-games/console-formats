//! The BRRES resource container (Wii): a root index group of folders, each folder an index
//! group of named sections, all offsets relative to their group.
//!
//! Layout from the BRRES format documentation (WiiBrew, Custom Mario Kart wiki): a 0x10 header
//! (`bres`, BOM, padding, file size, root offset, section count), the `root` section, then
//! groups of 0x10-byte entries in a binary search tree. Entry names live in a string table at
//! the end of the file, each string length-prefixed 4 bytes before its bytes.

pub mod mdl0;
pub mod tex0;

use crate::common::bytes;

const HEADER_LEN: usize = 0x10;
const GROUP_HEADER_LEN: usize = 0x8;
const ENTRY_LEN: usize = 0x10;
const ROOT_MAGIC: [u8; 4] = *b"root";

#[derive(Debug)]
pub enum BrresError {
    BadMagic { actual: [u8; 4] },
    Truncated { at: usize },
    BadHeader { at: usize, detail: &'static str },
    BadGroup { at: usize, detail: &'static str },
    BadEntry { index: usize, detail: &'static str },
    BadName { at: usize, detail: &'static str },
    UnsupportedVersion { version: u32 },
    UnsupportedFormat { format: u32 },
    PaletteRequired,
    Decode { detail: String },
}

impl std::fmt::Display for BrresError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(
                f,
                "not a BRRES file: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::Truncated { at } => write!(f, "the BRRES file ends at {at:#x}"),
            Self::BadHeader { at, detail } => write!(f, "bad BRRES header at {at:#x}: {detail}"),
            Self::BadGroup { at, detail } => write!(f, "bad BRRES group at {at:#x}: {detail}"),
            Self::BadEntry { index, detail } => write!(f, "bad BRRES entry {index}: {detail}"),
            Self::BadName { at, detail } => write!(f, "bad BRRES name at {at:#x}: {detail}"),
            Self::UnsupportedVersion { version } => {
                write!(f, "BRRES version {version} is not read")
            }
            Self::UnsupportedFormat { format } => {
                write!(f, "GX texture format {format} is not supported")
            }
            Self::PaletteRequired => write!(f, "a CI texture needs a palette to decode"),
            Self::Decode { detail } => write!(f, "the texture could not be decoded: {detail}"),
        }
    }
}

impl std::error::Error for BrresError {}

#[derive(Debug, Clone, Copy)]
pub struct Section<'a> {
    pub name: &'a str,
    /// The section bytes from its data pointer to the end of the file; the subfile's own size
    /// field bounds it.
    pub data: &'a [u8],
}

#[derive(Debug)]
pub struct Folder<'a> {
    pub name: &'a str,
    pub sections: Vec<Section<'a>>,
}

pub struct Brres<'a> {
    big: bool,
    folders: Vec<Folder<'a>>,
}

#[derive(Debug, Clone, Copy)]
pub struct GroupEntry<'a> {
    pub name: &'a str,
    pub data_at: usize,
}

#[derive(Debug)]
pub struct Group<'a> {
    pub at: usize,
    entries: Vec<GroupEntry<'a>>,
}

impl<'a> Group<'a> {
    pub fn entries(&self) -> impl Iterator<Item = GroupEntry<'a>> + '_ {
        self.entries.iter().copied()
    }

    pub fn entry(&self, name: &str) -> Option<GroupEntry<'a>> {
        self.entries
            .iter()
            .copied()
            .find(|entry| entry.name == name)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn u16_at(src: &[u8], at: usize, big: bool) -> Option<u16> {
    if big {
        bytes::be16_at(src, at)
    } else {
        bytes::le16_at(src, at)
    }
}

fn u32_at(src: &[u8], at: usize, big: bool) -> Option<u32> {
    if big {
        bytes::be32_at(src, at)
    } else {
        bytes::le32_at(src, at)
    }
}

impl<'a> Group<'a> {
    pub fn parse(src: &'a [u8], at: usize, big: bool) -> Result<Self, BrresError> {
        let size = u32_at(src, at, big).ok_or(BrresError::Truncated { at })? as usize;
        let count = u32_at(src, at + 4, big).ok_or(BrresError::Truncated { at })? as usize;
        let table_len = count
            .checked_add(1)
            .and_then(|entries| entries.checked_mul(ENTRY_LEN))
            .and_then(|table| table.checked_add(GROUP_HEADER_LEN))
            .ok_or(BrresError::BadGroup {
                at,
                detail: "entry table overflow",
            })?;
        if size < table_len || at.checked_add(size).map(|end| end > src.len()) != Some(false) {
            return Err(BrresError::BadGroup {
                at,
                detail: "group size out of range",
            });
        }
        let mut entries = Vec::with_capacity(count);
        for index in 1..=count {
            let entry_at = at + GROUP_HEADER_LEN + index * ENTRY_LEN;
            let left = usize::from(
                u16_at(src, entry_at + 4, big).ok_or(BrresError::Truncated { at: entry_at })?,
            );
            let right = usize::from(
                u16_at(src, entry_at + 6, big).ok_or(BrresError::Truncated { at: entry_at })?,
            );
            if left > count || right > count {
                return Err(BrresError::BadEntry {
                    index,
                    detail: "tree index out of range",
                });
            }
            let name_ptr = u32_at(src, entry_at + 8, big)
                .ok_or(BrresError::Truncated { at: entry_at })? as usize;
            let data_ptr = u32_at(src, entry_at + 12, big)
                .ok_or(BrresError::Truncated { at: entry_at })? as usize;
            let name_at = at.checked_add(name_ptr).ok_or(BrresError::BadEntry {
                index,
                detail: "name pointer overflow",
            })?;
            let data_at = at.checked_add(data_ptr).ok_or(BrresError::BadEntry {
                index,
                detail: "data pointer overflow",
            })?;
            if data_at >= src.len() {
                return Err(BrresError::BadEntry {
                    index,
                    detail: "data pointer out of range",
                });
            }
            let name_len = name_at
                .checked_sub(4)
                .and_then(|length_at| u32_at(src, length_at, big))
                .ok_or(BrresError::BadName {
                    at: name_at,
                    detail: "name length out of range",
                })? as usize;
            let name_bytes =
                bytes::slice_at(src, name_at, name_len).ok_or(BrresError::BadName {
                    at: name_at,
                    detail: "name out of range",
                })?;
            let name = std::str::from_utf8(name_bytes).map_err(|_| BrresError::BadName {
                at: name_at,
                detail: "name is not utf-8",
            })?;
            entries.push(GroupEntry { name, data_at });
        }
        Ok(Self { at, entries })
    }
}

impl<'a> Brres<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, BrresError> {
        let magic = src.get(..4).ok_or(BrresError::Truncated { at: 0 })?;
        if magic != &b"bres"[..] {
            return Err(BrresError::BadMagic {
                actual: [magic[0], magic[1], magic[2], magic[3]],
            });
        }
        if src.len() < HEADER_LEN {
            return Err(BrresError::Truncated { at: 4 });
        }
        let big = src[4] == 0xFE && src[5] == 0xFF;
        let file_size = u32_at(src, 8, big).ok_or(BrresError::Truncated { at: 8 })? as usize;
        if file_size > src.len() {
            return Err(BrresError::BadHeader {
                at: 8,
                detail: "file size past the end",
            });
        }
        let root_at = u16_at(src, 0xC, big).ok_or(BrresError::Truncated { at: 0xC })? as usize;
        let group_at = root_at.checked_add(8).ok_or(BrresError::BadHeader {
            at: 0xC,
            detail: "root offset overflow",
        })?;
        if bytes::slice_at(src, root_at, 4) != Some(&ROOT_MAGIC[..]) {
            return Err(BrresError::BadHeader {
                at: root_at,
                detail: "root section missing",
            });
        }
        let root_group = Group::parse(src, group_at, big)?;
        let mut folders = Vec::with_capacity(root_group.len());
        for entry in root_group.entries() {
            let folder_group = Group::parse(src, entry.data_at, big)?;
            let sections = folder_group
                .entries()
                .map(|section| Section {
                    name: section.name,
                    data: &src[section.data_at..],
                })
                .collect();
            folders.push(Folder {
                name: entry.name,
                sections,
            });
        }
        Ok(Self { big, folders })
    }

    pub fn big_endian(&self) -> bool {
        self.big
    }

    pub fn folders(&self) -> &[Folder<'a>] {
        &self.folders
    }

    pub fn section(&self, folder: &str, name: &str) -> Option<&'a [u8]> {
        self.folders
            .iter()
            .find(|candidate| candidate.name == folder)
            .and_then(|folder| folder.sections.iter().find(|section| section.name == name))
            .map(|section| section.data)
    }

    pub fn entries(&self) -> impl Iterator<Item = (&'a str, &'a str, &'a [u8])> + '_ {
        self.folders.iter().flat_map(|folder| {
            folder
                .sections
                .iter()
                .map(move |section| (folder.name, section.name, section.data))
        })
    }
}

/// The common BRRES subfile header: a 4-byte magic, the subfile size and version, the outer
/// file offset, then per-format section offsets.
#[derive(Debug, Clone, Copy)]
pub struct Subfile<'a> {
    pub magic: [u8; 4],
    pub version: u32,
    pub size: u32,
    pub outer: i32,
    big: bool,
    data: &'a [u8],
}

impl<'a> Subfile<'a> {
    pub fn parse(data: &'a [u8], big: bool) -> Result<Self, BrresError> {
        let magic = data.get(..4).ok_or(BrresError::Truncated { at: 0 })?;
        let magic = [magic[0], magic[1], magic[2], magic[3]];
        let size = u32_at(data, 4, big).ok_or(BrresError::Truncated { at: 4 })?;
        let version = u32_at(data, 8, big).ok_or(BrresError::Truncated { at: 8 })?;
        let outer = u32_at(data, 0xC, big).ok_or(BrresError::Truncated { at: 0xC })? as i32;
        Ok(Self {
            magic,
            version,
            size,
            outer,
            big,
            data,
        })
    }

    pub fn u16(&self, at: usize) -> Result<u16, BrresError> {
        u16_at(self.data, at, self.big).ok_or(BrresError::Truncated { at })
    }

    pub fn u32(&self, at: usize) -> Result<u32, BrresError> {
        u32_at(self.data, at, self.big).ok_or(BrresError::Truncated { at })
    }

    pub fn f32(&self, at: usize) -> Result<f32, BrresError> {
        self.u32(at).map(f32::from_bits)
    }

    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    /// The bytes from a section offset to the end of the subfile; the section's own records
    /// bound it.
    pub fn section(&self, offset: u32) -> Result<&'a [u8], BrresError> {
        let offset = offset as usize;
        self.data
            .get(offset..)
            .ok_or(BrresError::Truncated { at: offset })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put_u16(out: &mut Vec<u8>, value: u16) {
        out.extend_from_slice(&value.to_be_bytes());
    }

    fn put_u32(out: &mut Vec<u8>, value: u32) {
        out.extend_from_slice(&value.to_be_bytes());
    }

    fn entry(out: &mut Vec<u8>, name_ptr: u32, data_ptr: u32) {
        put_u16(out, 0);
        put_u16(out, 0);
        put_u16(out, 1);
        put_u16(out, 1);
        put_u32(out, name_ptr);
        put_u32(out, data_ptr);
    }

    fn fixture() -> Vec<u8> {
        let root_at = 0x10_usize;
        let root_group = 0x18_usize;
        let folder_name = 0x44_usize;
        let folder_group = 0x48_usize;
        let section_name = 0x74_usize;
        let section_data = 0x78_usize;
        let payload = b"TEX0payload!";
        let mut out = Vec::new();
        out.extend_from_slice(b"bres");
        out.extend_from_slice(&[0xFE, 0xFF, 0, 0]);
        put_u32(&mut out, (section_data + payload.len()) as u32);
        put_u16(&mut out, root_at as u16);
        put_u16(&mut out, 2);
        out.extend_from_slice(b"root");
        put_u32(&mut out, 0x30);
        put_u32(&mut out, 0x28);
        put_u32(&mut out, 1);
        entry(&mut out, 0, 0);
        entry(
            &mut out,
            (folder_name - root_group) as u32,
            (folder_group - root_group) as u32,
        );
        put_u32(&mut out, 2);
        out.extend_from_slice(b"3d");
        out.resize(folder_group, 0);
        put_u32(&mut out, 0x28);
        put_u32(&mut out, 1);
        entry(&mut out, 0, 0);
        entry(
            &mut out,
            (section_name - folder_group) as u32,
            (section_data - folder_group) as u32,
        );
        out.resize(section_name - 4, 0);
        put_u32(&mut out, 4);
        out.extend_from_slice(b"TEX0");
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn walks_folders_and_sections() {
        let bytes = fixture();
        let brres = Brres::parse(&bytes).unwrap();
        assert!(brres.big_endian());
        assert_eq!(brres.folders().len(), 1);
        assert_eq!(brres.folders()[0].name, "3d");
        assert_eq!(brres.folders()[0].sections[0].name, "TEX0");
        assert_eq!(brres.section("3d", "TEX0"), Some(&b"TEX0payload!"[..]));
        assert_eq!(brres.section("3d", "MDL0"), None);
        assert_eq!(brres.entries().count(), 1);
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(
            Brres::parse(b"shrt"),
            Err(BrresError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        bytes[0x44] = 0xFF;
        assert!(matches!(
            Brres::parse(&bytes),
            Err(BrresError::BadName { .. })
        ));
        let mut bytes = fixture();
        bytes.truncate(0x60);
        bytes[8..12].copy_from_slice(&0x60_u32.to_be_bytes());
        assert!(matches!(
            Brres::parse(&bytes),
            Err(BrresError::BadGroup { .. })
        ));
    }
}
