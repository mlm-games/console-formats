//! RomFS (3DS): an IVFC hash-tree container whose level 3 is a directory/file metadata tree.
//!
//! Layout from 3dbrew's RomFS page: the 0x5C-byte IVFC header (magic, version 0x10000, master
//! hash size, then offset/size/block-size log2 for each of three levels), level 3 at its logical
//! offset, and inside it the 0x28-byte header of table offsets (directory hash, directory
//! metadata, file hash, file metadata, file data). Directory metadata entries are
//! `{ parent, next sibling, first child, first file, next hash, name length, name }`, file
//! entries `{ directory, next sibling, data offset, data length, next hash, name length, name }`,
//! with 0xFFFFFFFF as the sentinel.

use crate::common::bytes;

const MAGIC: [u8; 4] = *b"IVFC";
const VERSION: u32 = 0x10000;
const IVFC_HEADER_LEN: usize = 0x5C;
const LEVEL3_HEADER_LEN: usize = 0x28;
const NONE: u32 = u32::MAX;
const MAX_DEPTH: usize = 64;

#[derive(Debug)]
pub enum RomFsError {
    BadMagic { actual: [u8; 4] },
    BadVersion { version: u32 },
    Truncated { at: usize },
    BadHeader { at: usize, detail: &'static str },
    BadTree { at: usize, detail: &'static str },
    BadName { at: usize },
    MissingPath { path: String },
}

impl std::fmt::Display for RomFsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(
                f,
                "not a RomFS image: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::BadVersion { version } => write!(f, "IVFC version {version:#x} is not read"),
            Self::Truncated { at } => write!(f, "the RomFS image ends at {at:#x}"),
            Self::BadHeader { at, detail } => write!(f, "bad RomFS header at {at:#x}: {detail}"),
            Self::BadTree { at, detail } => write!(f, "bad RomFS tree at {at:#x}: {detail}"),
            Self::BadName { at } => write!(f, "the RomFS name at {at:#x} is not utf-8"),
            Self::MissingPath { path } => write!(f, "the RomFS image holds no {path}"),
        }
    }
}

impl std::error::Error for RomFsError {}

#[derive(Debug, Clone, Copy)]
pub struct IvfcLevel {
    pub offset: u64,
    pub size: u64,
    pub block_size_log2: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct IvfcHeader {
    pub master_hash_size: u32,
    pub level1: IvfcLevel,
    pub level2: IvfcLevel,
    pub level3: IvfcLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Directory,
    File,
}

#[derive(Debug)]
pub struct RomFsEntry<'a> {
    pub path: String,
    pub kind: EntryKind,
    pub size: u64,
    data: Option<&'a [u8]>,
}

impl<'a> RomFsEntry<'a> {
    pub fn data(&self) -> Option<&'a [u8]> {
        self.data
    }
}

#[derive(Debug)]
struct DirEntry {
    first_child: u32,
    first_file: u32,
    next_sibling: u32,
    name: String,
}

#[derive(Debug)]
struct FileEntry {
    next_sibling: u32,
    data_offset: u64,
    length: u64,
    name: String,
}

pub struct RomFs<'a> {
    pub header: IvfcHeader,
    dir_metadata: &'a [u8],
    file_metadata: &'a [u8],
    file_data: &'a [u8],
    entries: Vec<RomFsEntry<'a>>,
}

fn u32_at(src: &[u8], at: usize) -> Result<u32, RomFsError> {
    bytes::be32_at(src, at).ok_or(RomFsError::Truncated { at })
}

fn u64_at(src: &[u8], at: usize) -> Result<u64, RomFsError> {
    bytes::be64_at(src, at).ok_or(RomFsError::Truncated { at })
}

fn align4(value: usize) -> Option<usize> {
    value.checked_add(3).map(|value| value & !3)
}

impl<'a> RomFs<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, RomFsError> {
        if src.len() < IVFC_HEADER_LEN {
            return Err(RomFsError::Truncated { at: 0 });
        }
        let magic = [src[0], src[1], src[2], src[3]];
        if magic != MAGIC {
            return Err(RomFsError::BadMagic { actual: magic });
        }
        let version = u32_at(src, 4)?;
        if version != VERSION {
            return Err(RomFsError::BadVersion { version });
        }
        let master_hash_size = u32_at(src, 8)?;
        let level1 = IvfcLevel {
            offset: u64_at(src, 0xC)?,
            size: u64_at(src, 0x14)?,
            block_size_log2: u32_at(src, 0x1C)?,
        };
        let level2 = IvfcLevel {
            offset: u64_at(src, 0x24)?,
            size: u64_at(src, 0x2C)?,
            block_size_log2: u32_at(src, 0x34)?,
        };
        let level3 = IvfcLevel {
            offset: u64_at(src, 0x3C)?,
            size: u64_at(src, 0x44)?,
            block_size_log2: u32_at(src, 0x4C)?,
        };
        let header = IvfcHeader {
            master_hash_size,
            level1,
            level2,
            level3,
        };
        let level3_at = usize::try_from(level3.offset).map_err(|_| RomFsError::BadHeader {
            at: 0x3C,
            detail: "level 3 offset too large",
        })?;
        let level3_size = usize::try_from(level3.size).map_err(|_| RomFsError::BadHeader {
            at: 0x44,
            detail: "level 3 size too large",
        })?;
        let level3_data =
            bytes::slice_at(src, level3_at, level3_size).ok_or(RomFsError::BadHeader {
                at: 0x3C,
                detail: "level 3 past the end",
            })?;
        if level3_data.len() < LEVEL3_HEADER_LEN {
            return Err(RomFsError::Truncated {
                at: level3_at + LEVEL3_HEADER_LEN,
            });
        }
        let table = |at: usize, what: &'static str| -> Result<&'a [u8], RomFsError> {
            let offset = u32_at(level3_data, at)? as usize;
            let len = u32_at(level3_data, at + 4)? as usize;
            level3_data
                .get(offset..offset.saturating_add(len))
                .ok_or(RomFsError::BadHeader {
                    at: level3_at + at,
                    detail: what,
                })
        };
        let dir_metadata = table(0xC, "directory metadata table out of range")?;
        let file_metadata = table(0x1C, "file metadata table out of range")?;
        let file_data_offset = u32_at(level3_data, 0x24)? as usize;
        let file_data = level3_data
            .get(file_data_offset..)
            .ok_or(RomFsError::BadHeader {
                at: level3_at + 0x24,
                detail: "file data offset out of range",
            })?;
        let mut romfs = Self {
            header,
            dir_metadata,
            file_metadata,
            file_data,
            entries: Vec::new(),
        };
        let mut visited = std::collections::HashSet::new();
        romfs.walk(0, String::new(), &mut visited, 0)?;
        Ok(romfs)
    }

    pub fn entries(&self) -> impl Iterator<Item = &RomFsEntry<'a>> + '_ {
        self.entries.iter()
    }

    pub fn read(&self, path: &str) -> Result<&'a [u8], RomFsError> {
        let wanted = path.trim_matches('/');
        self.entries
            .iter()
            .find(|entry| entry.kind == EntryKind::File && entry.path == wanted)
            .and_then(|entry| entry.data)
            .ok_or_else(|| RomFsError::MissingPath {
                path: path.to_owned(),
            })
    }

    fn dir_entry(&self, at: u32) -> Result<DirEntry, RomFsError> {
        let at = at as usize;
        let header = bytes::slice_at(self.dir_metadata, at, 0x18).ok_or(RomFsError::BadTree {
            at,
            detail: "directory entry out of range",
        })?;
        let name_len = u32_at(header, 0x14)? as usize;
        let name =
            bytes::slice_at(self.dir_metadata, at + 0x18, name_len).ok_or(RomFsError::BadTree {
                at,
                detail: "directory name out of range",
            })?;
        Ok(DirEntry {
            first_child: u32_at(header, 8)?,
            first_file: u32_at(header, 0xC)?,
            next_sibling: u32_at(header, 4)?,
            name: std::str::from_utf8(name)
                .map_err(|_| RomFsError::BadName { at: at + 0x18 })?
                .to_owned(),
        })
    }

    fn file_entry(&self, at: u32) -> Result<FileEntry, RomFsError> {
        let at = at as usize;
        let header = bytes::slice_at(self.file_metadata, at, 0x20).ok_or(RomFsError::BadTree {
            at,
            detail: "file entry out of range",
        })?;
        let name_len = u32_at(header, 0x1C)? as usize;
        let name = bytes::slice_at(self.file_metadata, at + 0x20, name_len).ok_or(
            RomFsError::BadTree {
                at,
                detail: "file name out of range",
            },
        )?;
        Ok(FileEntry {
            next_sibling: u32_at(header, 4)?,
            data_offset: u64_at(header, 8)?,
            length: u64_at(header, 0x10)?,
            name: std::str::from_utf8(name)
                .map_err(|_| RomFsError::BadName { at: at + 0x20 })?
                .to_owned(),
        })
    }

    fn walk(
        &mut self,
        dir: u32,
        prefix: String,
        visited: &mut std::collections::HashSet<u32>,
        depth: usize,
    ) -> Result<(), RomFsError> {
        if depth > MAX_DEPTH {
            return Err(RomFsError::BadTree {
                at: dir as usize,
                detail: "directory tree nests too deeply",
            });
        }
        if !visited.insert(dir) {
            return Err(RomFsError::BadTree {
                at: dir as usize,
                detail: "directory reached twice",
            });
        }
        let root = self.dir_entry(dir)?;
        let mut file = root.first_file;
        let mut guard = 0_usize;
        while file != NONE {
            guard += 1;
            if guard > self.file_metadata.len() / 0x20 + 1 {
                return Err(RomFsError::BadTree {
                    at: file as usize,
                    detail: "file sibling chain loops",
                });
            }
            let entry = self.file_entry(file)?;
            let path = format!("{prefix}{}", entry.name);
            let start = usize::try_from(entry.data_offset).map_err(|_| RomFsError::BadTree {
                at: file as usize,
                detail: "file data offset too large",
            })?;
            let len = usize::try_from(entry.length).map_err(|_| RomFsError::BadTree {
                at: file as usize,
                detail: "file length too large",
            })?;
            let data = bytes::slice_at(self.file_data, start, len).ok_or(RomFsError::BadTree {
                at: file as usize,
                detail: "file data past the end",
            })?;
            self.entries.push(RomFsEntry {
                path,
                kind: EntryKind::File,
                size: entry.length,
                data: Some(data),
            });
            file = entry.next_sibling;
        }
        let mut child = root.first_child;
        let mut guard = 0_usize;
        while child != NONE {
            guard += 1;
            if guard > self.dir_metadata.len() / 0x18 + 1 {
                return Err(RomFsError::BadTree {
                    at: child as usize,
                    detail: "directory sibling chain loops",
                });
            }
            let entry = self.dir_entry(child)?;
            let path = format!("{prefix}{}/", entry.name);
            self.entries.push(RomFsEntry {
                path: path.clone(),
                kind: EntryKind::Directory,
                size: 0,
                data: None,
            });
            self.walk(child, path, visited, depth + 1)?;
            child = entry.next_sibling;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put32(out: &mut [u8], at: usize, value: u32) {
        out[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }

    fn fixture() -> Vec<u8> {
        let level3_at = 0x1000_usize;
        let mut dir_meta = Vec::new();
        // root: first child at 0x18, first file at 0
        dir_meta.extend_from_slice(&0_u32.to_be_bytes());
        dir_meta.extend_from_slice(&NONE.to_be_bytes());
        dir_meta.extend_from_slice(&0x18_u32.to_be_bytes());
        dir_meta.extend_from_slice(&0_u32.to_be_bytes());
        dir_meta.extend_from_slice(&NONE.to_be_bytes());
        dir_meta.extend_from_slice(&0_u32.to_be_bytes());
        // sub
        dir_meta.extend_from_slice(&0_u32.to_be_bytes());
        dir_meta.extend_from_slice(&NONE.to_be_bytes());
        dir_meta.extend_from_slice(&NONE.to_be_bytes());
        dir_meta.extend_from_slice(&NONE.to_be_bytes());
        dir_meta.extend_from_slice(&NONE.to_be_bytes());
        dir_meta.extend_from_slice(&3_u32.to_be_bytes());
        dir_meta.extend_from_slice(b"sub\0");
        let mut file_meta = Vec::new();
        file_meta.extend_from_slice(&0_u32.to_be_bytes());
        file_meta.extend_from_slice(&NONE.to_be_bytes());
        file_meta.extend_from_slice(&0_u64.to_be_bytes());
        file_meta.extend_from_slice(&5_u64.to_be_bytes());
        file_meta.extend_from_slice(&NONE.to_be_bytes());
        file_meta.extend_from_slice(&5_u32.to_be_bytes());
        file_meta.extend_from_slice(b"a.bin\0\0\0");
        let file_data_at = LEVEL3_HEADER_LEN + dir_meta.len() + file_meta.len();
        let mut level3 = vec![0_u8; 0x1000];
        put32(&mut level3, 0, LEVEL3_HEADER_LEN as u32);
        put32(&mut level3, 4, 0x28);
        put32(&mut level3, 8, 0);
        put32(&mut level3, 0xC, 0x28);
        put32(&mut level3, 0x10, dir_meta.len() as u32);
        put32(&mut level3, 0x14, (0x28 + dir_meta.len()) as u32);
        put32(&mut level3, 0x18, 0);
        put32(&mut level3, 0x1C, (0x28 + dir_meta.len()) as u32);
        put32(&mut level3, 0x20, file_meta.len() as u32);
        put32(&mut level3, 0x24, file_data_at as u32);
        level3[0x28..0x28 + dir_meta.len()].copy_from_slice(&dir_meta);
        let file_meta_at = 0x28 + dir_meta.len();
        level3[file_meta_at..file_meta_at + file_meta.len()].copy_from_slice(&file_meta);
        level3[file_data_at..file_data_at + 5].copy_from_slice(b"hello");
        let mut out = vec![0_u8; level3_at + level3.len()];
        out[0..4].copy_from_slice(&MAGIC);
        out[4..8].copy_from_slice(&VERSION.to_be_bytes());
        out[0x3C..0x44].copy_from_slice(&(level3_at as u64).to_be_bytes());
        out[0x44..0x4C].copy_from_slice(&(level3.len() as u64).to_be_bytes());
        out[0x4C..0x50].copy_from_slice(&12_u32.to_be_bytes());
        out[level3_at..].copy_from_slice(&level3);
        out
    }

    #[test]
    fn walks_the_tree() {
        let bytes = fixture();
        let romfs = RomFs::parse(&bytes).unwrap();
        assert_eq!(romfs.header.level3.offset, 0x1000);
        let entries: Vec<_> = romfs.entries().collect();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].path, "a.bin");
        assert_eq!(entries[0].kind, EntryKind::File);
        assert_eq!(entries[0].size, 5);
        assert_eq!(entries[1].path, "sub/");
        assert_eq!(entries[1].kind, EntryKind::Directory);
        assert_eq!(romfs.read("a.bin").unwrap(), b"hello");
        assert_eq!(romfs.read("/a.bin").unwrap(), b"hello");
        assert!(matches!(
            romfs.read("nope"),
            Err(RomFsError::MissingPath { .. })
        ));
    }

    #[test]
    fn malformed_images_are_errors() {
        assert!(matches!(
            RomFs::parse(&[0; 8]),
            Err(RomFsError::Truncated { .. })
        ));
        let mut bytes = fixture();
        bytes[0] = 0;
        assert!(matches!(
            RomFs::parse(&bytes),
            Err(RomFsError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        bytes[0x3C..0x44].copy_from_slice(&0xFFFF_u64.to_be_bytes());
        assert!(matches!(
            RomFs::parse(&bytes),
            Err(RomFsError::BadHeader { .. })
        ));
    }
}
