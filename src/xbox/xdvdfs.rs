//! Xbox DVD filesystem images (XDVDFS, .iso/.xiso).
//!
//! Layout from Andrew de Quincey's XDVDFS notes: a 2048-byte volume
//! descriptor at sector 32 with `MICROSOFT*XBOX*MEDIA` at both ends, the root
//! directory table sector and size at 0x14 and 0x18 and an image timestamp at
//! 0x1C. Directory tables hold entries as a binary tree: left and right
//! subtree offsets in DWORDs, the file sector and size, FAT-style attributes,
//! a name length and the name, padded to a DWORD with 0xFF.

use crate::common::bytes;

pub const MAGIC: [u8; 20] = *b"MICROSOFT*XBOX*MEDIA";
pub const SECTOR_SIZE: usize = 2048;
pub const VOLUME_DESCRIPTOR_SECTOR: usize = 32;
pub const VOLUME_DESCRIPTOR_AT: usize = VOLUME_DESCRIPTOR_SECTOR * SECTOR_SIZE;
pub const ATTRIBUTE_READ_ONLY: u8 = 0x01;
pub const ATTRIBUTE_HIDDEN: u8 = 0x02;
pub const ATTRIBUTE_SYSTEM: u8 = 0x04;
pub const ATTRIBUTE_DIRECTORY: u8 = 0x10;
pub const ATTRIBUTE_ARCHIVE: u8 = 0x20;
pub const ATTRIBUTE_NORMAL: u8 = 0x80;

const ROOT_SECTOR_AT: usize = 0x14;
const ROOT_SIZE_AT: usize = 0x18;
const TIMESTAMP_AT: usize = 0x1C;
const TRAILING_MAGIC_AT: usize = SECTOR_SIZE - MAGIC.len();
const LEFT_AT: usize = 0x00;
const RIGHT_AT: usize = 0x02;
const FILE_SECTOR_AT: usize = 0x04;
const FILE_SIZE_AT: usize = 0x08;
const ATTRIBUTES_AT: usize = 0x0C;
const NAME_LEN_AT: usize = 0x0D;
const NAME_AT: usize = 0x0E;

#[derive(Debug)]
pub enum XdvdfsError {
    Truncated { at: usize },
    BadMagic { at: usize },
    BadHeader { at: usize, detail: &'static str },
}

impl std::fmt::Display for XdvdfsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the XDVDFS image ends at {at:#x}"),
            Self::BadMagic { at } => write!(f, "no MICROSOFT*XBOX*MEDIA at {at:#x}"),
            Self::BadHeader { at, detail } => write!(f, "bad XDVDFS header at {at:#x}: {detail}"),
        }
    }
}

impl std::error::Error for XdvdfsError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeDescriptor {
    pub root_sector: u32,
    pub root_size: u32,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry<'a> {
    pub left: u16,
    pub right: u16,
    pub sector: u32,
    pub size: u32,
    pub attributes: u8,
    pub name: &'a [u8],
}

impl<'a> Entry<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, XdvdfsError> {
        let name_len = usize::from(
            *src.get(NAME_LEN_AT)
                .ok_or(XdvdfsError::Truncated { at: NAME_LEN_AT })?,
        );
        let name = bytes::slice_at(src, NAME_AT, name_len)
            .ok_or(XdvdfsError::Truncated { at: NAME_AT })?;
        Ok(Self {
            left: bytes::be16_at(src, LEFT_AT).ok_or(XdvdfsError::Truncated { at: LEFT_AT })?,
            right: bytes::be16_at(src, RIGHT_AT).ok_or(XdvdfsError::Truncated { at: RIGHT_AT })?,
            sector: bytes::be32_at(src, FILE_SECTOR_AT)
                .ok_or(XdvdfsError::Truncated { at: FILE_SECTOR_AT })?,
            size: bytes::be32_at(src, FILE_SIZE_AT)
                .ok_or(XdvdfsError::Truncated { at: FILE_SIZE_AT })?,
            attributes: src[ATTRIBUTES_AT],
            name,
        })
    }

    /// The entry's on-disc length, padded to a DWORD.
    pub fn len(&self) -> usize {
        (NAME_AT + self.name.len()).div_ceil(4) * 4
    }

    pub fn is_directory(&self) -> bool {
        self.attributes & ATTRIBUTE_DIRECTORY != 0
    }

    pub fn name_str(&self) -> &'a str {
        std::str::from_utf8(self.name).unwrap_or("")
    }
}

pub struct Xdvdfs<'a> {
    pub volume: VolumeDescriptor,
    src: &'a [u8],
}

impl<'a> Xdvdfs<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, XdvdfsError> {
        let descriptor = src
            .get(VOLUME_DESCRIPTOR_AT..VOLUME_DESCRIPTOR_AT + SECTOR_SIZE)
            .ok_or(XdvdfsError::Truncated {
                at: VOLUME_DESCRIPTOR_AT,
            })?;
        if descriptor.get(..MAGIC.len()) != Some(&MAGIC[..]) {
            return Err(XdvdfsError::BadMagic {
                at: VOLUME_DESCRIPTOR_AT,
            });
        }
        if descriptor.get(TRAILING_MAGIC_AT..TRAILING_MAGIC_AT + MAGIC.len()) != Some(&MAGIC[..]) {
            return Err(XdvdfsError::BadMagic {
                at: VOLUME_DESCRIPTOR_AT + TRAILING_MAGIC_AT,
            });
        }
        Ok(Self {
            volume: VolumeDescriptor {
                root_sector: bytes::be32_at(descriptor, ROOT_SECTOR_AT).unwrap_or(0),
                root_size: bytes::be32_at(descriptor, ROOT_SIZE_AT).unwrap_or(0),
                timestamp: bytes::be64_at(descriptor, TIMESTAMP_AT).unwrap_or(0),
            },
            src,
        })
    }

    fn table(&self, sector: u32, size: u32) -> Result<&'a [u8], XdvdfsError> {
        let at = (sector as usize)
            .checked_mul(SECTOR_SIZE)
            .ok_or(XdvdfsError::BadHeader {
                at: 0,
                detail: "directory offset overflows",
            })?;
        bytes::slice_at(self.src, at, size as usize).ok_or(XdvdfsError::Truncated { at })
    }

    /// The root directory entry.
    pub fn root(&self) -> Result<Entry<'a>, XdvdfsError> {
        let table = self.table(self.volume.root_sector, self.volume.root_size)?;
        Entry::parse(table)
    }

    /// The entries of a directory table, walking the binary tree.
    pub fn entries(&self, sector: u32, size: u32) -> Result<Vec<Entry<'a>>, XdvdfsError> {
        let table = self.table(sector, size)?;
        let mut out = Vec::new();
        let mut stack = vec![0_usize];
        let mut visited = std::collections::HashSet::new();
        while let Some(offset) = stack.pop() {
            if !visited.insert(offset) {
                return Err(XdvdfsError::BadHeader {
                    at: offset,
                    detail: "directory tree loops",
                });
            }
            let entry = Entry::parse(table.get(offset..).unwrap_or(&[]))?;
            if entry.right != 0 {
                stack.push(usize::from(entry.right) * 4);
            }
            if entry.left != 0 {
                stack.push(usize::from(entry.left) * 4);
            }
            out.push(entry);
        }
        Ok(out)
    }

    /// The entries of a directory entry.
    pub fn read_dir(&self, entry: &Entry) -> Result<Vec<Entry<'a>>, XdvdfsError> {
        if !entry.is_directory() {
            return Err(XdvdfsError::BadHeader {
                at: entry.sector as usize,
                detail: "not a directory",
            });
        }
        self.entries(entry.sector, entry.size)
    }

    /// A file entry's data.
    pub fn file(&self, entry: &Entry) -> Option<&'a [u8]> {
        if entry.is_directory() {
            return None;
        }
        let at = (entry.sector as usize).checked_mul(SECTOR_SIZE)?;
        self.src.get(at..at.checked_add(entry.size as usize)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: usize = 33;
    const FILE: usize = 34;
    const DIR: usize = 35;
    const INNER: usize = 36;

    fn image() -> Vec<u8> {
        let mut out = vec![0_u8; (INNER + 1) * SECTOR_SIZE];
        let descriptor = VOLUME_DESCRIPTOR_AT;
        out[descriptor..descriptor + MAGIC.len()].copy_from_slice(&MAGIC);
        out[descriptor + ROOT_SECTOR_AT..descriptor + ROOT_SECTOR_AT + 4]
            .copy_from_slice(&(ROOT as u32).to_be_bytes());
        out[descriptor + ROOT_SIZE_AT..descriptor + ROOT_SIZE_AT + 4]
            .copy_from_slice(&0x100_u32.to_be_bytes());
        out[descriptor + TIMESTAMP_AT..descriptor + TIMESTAMP_AT + 8]
            .copy_from_slice(&0x1234_u64.to_be_bytes());
        out[descriptor + TRAILING_MAGIC_AT..descriptor + TRAILING_MAGIC_AT + MAGIC.len()]
            .copy_from_slice(&MAGIC);

        let root = ROOT * SECTOR_SIZE;
        out[root + RIGHT_AT..root + RIGHT_AT + 2].copy_from_slice(&4_u16.to_be_bytes());
        out[root + FILE_SECTOR_AT..root + FILE_SECTOR_AT + 4]
            .copy_from_slice(&(FILE as u32).to_be_bytes());
        out[root + FILE_SIZE_AT..root + FILE_SIZE_AT + 4].copy_from_slice(&5_u32.to_be_bytes());
        out[root + NAME_LEN_AT] = 5;
        out[root + NAME_AT..root + NAME_AT + 5].copy_from_slice(b"A.TXT");

        let dir = root + 0x10;
        out[dir + FILE_SECTOR_AT..dir + FILE_SECTOR_AT + 4]
            .copy_from_slice(&(DIR as u32).to_be_bytes());
        out[dir + FILE_SIZE_AT..dir + FILE_SIZE_AT + 4].copy_from_slice(&0x100_u32.to_be_bytes());
        out[dir + ATTRIBUTES_AT] = ATTRIBUTE_DIRECTORY;
        out[dir + NAME_LEN_AT] = 3;
        out[dir + NAME_AT..dir + NAME_AT + 3].copy_from_slice(b"DIR");

        let inner_table = DIR * SECTOR_SIZE;
        out[inner_table + FILE_SECTOR_AT..inner_table + FILE_SECTOR_AT + 4]
            .copy_from_slice(&(INNER as u32).to_be_bytes());
        out[inner_table + FILE_SIZE_AT..inner_table + FILE_SIZE_AT + 4]
            .copy_from_slice(&3_u32.to_be_bytes());
        out[inner_table + NAME_LEN_AT] = 5;
        out[inner_table + NAME_AT..inner_table + NAME_AT + 5].copy_from_slice(b"B.TXT");

        out[FILE * SECTOR_SIZE..FILE * SECTOR_SIZE + 5].copy_from_slice(b"hello");
        out[INNER * SECTOR_SIZE..INNER * SECTOR_SIZE + 3].copy_from_slice(b"abc");
        out
    }

    #[test]
    fn reads_the_volume() {
        let bytes = image();
        let fs = Xdvdfs::parse(&bytes).unwrap();
        assert_eq!(fs.volume.root_sector, ROOT as u32);
        assert_eq!(fs.volume.root_size, 0x100);
        assert_eq!(fs.volume.timestamp, 0x1234);
    }

    #[test]
    fn walks_directories_and_files() {
        let bytes = image();
        let fs = Xdvdfs::parse(&bytes).unwrap();
        let root = fs.root().unwrap();
        assert_eq!(root.name_str(), "A.TXT");
        assert!(!root.is_directory());
        assert_eq!(fs.file(&root), Some(&b"hello"[..]));
        let entries = fs
            .entries(fs.volume.root_sector, fs.volume.root_size)
            .unwrap();
        assert_eq!(entries.len(), 2);
        let dir = entries.iter().find(|entry| entry.is_directory()).unwrap();
        assert_eq!(dir.name_str(), "DIR");
        let inner = fs.read_dir(dir).unwrap();
        assert_eq!(inner.len(), 1);
        assert_eq!(inner[0].name_str(), "B.TXT");
        assert_eq!(fs.file(&inner[0]), Some(&b"abc"[..]));
        assert_eq!(fs.file(dir), None);
    }

    #[test]
    fn malformed_images_are_errors() {
        assert!(matches!(
            Xdvdfs::parse(&[]),
            Err(XdvdfsError::Truncated { .. })
        ));
        let bytes = image();
        assert!(matches!(
            Xdvdfs::parse(&bytes[..VOLUME_DESCRIPTOR_AT]),
            Err(XdvdfsError::Truncated { .. })
        ));
        let mut bad = image();
        bad[VOLUME_DESCRIPTOR_AT] = 0;
        assert!(matches!(
            Xdvdfs::parse(&bad),
            Err(XdvdfsError::BadMagic { .. })
        ));
    }
}
