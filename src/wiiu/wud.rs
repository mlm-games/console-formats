//! Wii U disc images (WUD): the disc title, the partition table and the SI
//! partition's file table.
//!
//! Layout from the Go `wud` package (`wud.go`): an image is 25,025,314,816
//! bytes of 0x8000-byte sectors. The first ten bytes are the disc title. Sector
//! 3 holds the partition table, AES-CBC encrypted with the game key; once
//! decrypted it is a big-endian header (magic 0xCCA6E67B, a SHA-1 of the rest
//! of the sector, the partition count), then at 0x800 the 0x80-byte entries (a
//! NUL-padded name, the start sector). The SI partition's second sector is its
//! file table, encrypted the same way: a header (`FST\0`, the file offset
//! factor, the secondary header count) and 0x10-byte entries (type and name
//! offset, offset, size, flags, storage cluster), the names after the entries.
//!
//! Only plaintext is read here: the encrypted sectors are taken already
//! decrypted, because the keys are the caller's (as with WFS).

use crate::common::bytes;

pub const SECTOR_SIZE: u32 = 0x8000;
pub const IMAGE_SIZE: u64 = 25_025_314_816;

const TITLE_LEN: usize = 10;
const PARTITION_MAGIC: u32 = 0xCCA6_E67B;
const PARTITION_CHECKSUM_AT: usize = 0x08;
const PARTITION_CHECKSUM_LEN: usize = 20;
const PARTITION_COUNT_AT: usize = 0x1C;
const PARTITION_ENTRIES_AT: usize = 0x800;
const PARTITION_ENTRY_LEN: usize = 0x80;
const PARTITION_NAME_LEN: usize = 0x1F;
const PARTITION_START_AT: usize = 0x20;
const FST_MAGIC: u32 = 0x4653_5400;
const FST_HEADER_LEN: usize = 0x20;
const FST_SECONDARY_HEADER_LEN: usize = 0x20;
const FST_ENTRY_LEN: usize = 0x10;
const FST_TYPE_NAME_AT: usize = 0x00;
const FST_OFFSET_AT: usize = 0x04;
const FST_SIZE_AT: usize = 0x08;
const FST_FLAGS_AT: usize = 0x0C;
const FST_CLUSTER_AT: usize = 0x0E;
const FST_NAME_MASK: u32 = 0x00FF_FFFF;

#[derive(Debug)]
pub enum WudError {
    Truncated { at: usize },
    BadMagic { at: usize, found: u32 },
    BadName { at: usize },
    BadHeader { at: usize, detail: &'static str },
}

impl std::fmt::Display for WudError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the WUD data ends at {at:#x}"),
            Self::BadMagic { at, found } => {
                write!(f, "WUD magic {found:#010x} at {at:#x} is wrong")
            }
            Self::BadName { at } => write!(f, "the WUD name at {at:#x} is not UTF-8"),
            Self::BadHeader { at, detail } => write!(f, "bad WUD header at {at:#x}: {detail}"),
        }
    }
}

impl std::error::Error for WudError {}

#[derive(Debug, Clone, Copy)]
pub struct DiscHeader<'a> {
    /// The first ten bytes of the image, usually an ASCII title.
    pub title: &'a [u8],
}

impl<'a> DiscHeader<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, WudError> {
        let title = bytes::slice_at(src, 0, TITLE_LEN).ok_or(WudError::Truncated { at: 0 })?;
        Ok(Self { title })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Partition<'a> {
    pub name: &'a str,
    pub start_sector: u32,
}

impl Partition<'_> {
    pub fn start(&self) -> u64 {
        u64::from(self.start_sector) * u64::from(SECTOR_SIZE)
    }
}

#[derive(Debug)]
pub struct PartitionTable<'a> {
    pub checksum: [u8; PARTITION_CHECKSUM_LEN],
    hashed: &'a [u8],
    partitions: Vec<Partition<'a>>,
}

impl<'a> PartitionTable<'a> {
    pub fn parse(sector: &'a [u8]) -> Result<Self, WudError> {
        let magic = bytes::be32_at(sector, 0).ok_or(WudError::Truncated { at: 0 })?;
        if magic != PARTITION_MAGIC {
            return Err(WudError::BadMagic {
                at: 0,
                found: magic,
            });
        }
        let checksum_bytes = bytes::slice_at(sector, PARTITION_CHECKSUM_AT, PARTITION_CHECKSUM_LEN)
            .ok_or(WudError::Truncated {
                at: PARTITION_CHECKSUM_AT,
            })?;
        let mut checksum = [0_u8; PARTITION_CHECKSUM_LEN];
        checksum.copy_from_slice(checksum_bytes);
        let count = bytes::be32_at(sector, PARTITION_COUNT_AT).ok_or(WudError::Truncated {
            at: PARTITION_COUNT_AT,
        })? as usize;
        let hashed = sector
            .get(PARTITION_ENTRIES_AT..)
            .ok_or(WudError::Truncated {
                at: PARTITION_ENTRIES_AT,
            })?;
        let len = count
            .checked_mul(PARTITION_ENTRY_LEN)
            .ok_or(WudError::BadHeader {
                at: PARTITION_ENTRIES_AT,
                detail: "partition count overflows",
            })?;
        let entries = hashed.get(..len).ok_or(WudError::Truncated {
            at: PARTITION_ENTRIES_AT,
        })?;
        let mut partitions = Vec::with_capacity(count);
        for (index, entry) in entries.chunks_exact(PARTITION_ENTRY_LEN).enumerate() {
            let name_at = PARTITION_ENTRIES_AT + index * PARTITION_ENTRY_LEN;
            partitions.push(Partition {
                name: partition_name(entry, name_at)?,
                start_sector: bytes::be32_at(entry, PARTITION_START_AT).ok_or(
                    WudError::Truncated {
                        at: name_at + PARTITION_START_AT,
                    },
                )?,
            });
        }
        Ok(Self {
            checksum,
            hashed,
            partitions,
        })
    }

    pub fn partitions(&self) -> &[Partition<'a>] {
        &self.partitions
    }

    pub fn find(&self, name: &str) -> Option<&Partition<'a>> {
        self.partitions
            .iter()
            .find(|partition| partition.name == name)
    }

    /// The first partition whose name starts with a prefix, as the game
    /// partition is found by its `GM` prefix.
    pub fn find_prefix(&self, prefix: &str) -> Option<&Partition<'a>> {
        self.partitions
            .iter()
            .find(|partition| partition.name.starts_with(prefix))
    }

    /// Every byte after the first 0x800 of the sector, which the checksum
    /// covers; verifying it needs SHA-1.
    pub fn checksum_region(&self) -> &'a [u8] {
        self.hashed
    }
}

fn partition_name(src: &[u8], at: usize) -> Result<&str, WudError> {
    let field = bytes::slice_at(src, 0, PARTITION_NAME_LEN).ok_or(WudError::Truncated { at })?;
    let end = field
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(PARTITION_NAME_LEN);
    std::str::from_utf8(&field[..end]).map_err(|_| WudError::BadName { at })
}

#[derive(Debug, Clone, Copy)]
pub struct FstEntry<'a> {
    pub name: &'a str,
    pub kind: u8,
    pub offset: u32,
    pub size: u32,
    pub flags: u16,
    pub storage_cluster: u16,
}

impl FstEntry<'_> {
    /// The type is the low bit of the type byte; 0 is a file and 1 a
    /// directory.
    pub fn is_file(&self) -> bool {
        self.kind & 0x01 == 0
    }

    pub fn is_directory(&self) -> bool {
        self.kind & 0x01 == 1
    }

    pub fn is_link(&self) -> bool {
        self.kind & 0x80 != 0
    }

    /// For a directory, the parent's entry index.
    pub fn parent(&self) -> Option<u32> {
        self.is_directory().then_some(self.offset)
    }

    /// For a directory, the index one past its last child.
    pub fn end_index(&self) -> Option<u32> {
        self.is_directory().then_some(self.size)
    }
}

#[derive(Debug)]
pub struct Fst<'a> {
    pub file_offset_factor: u32,
    pub secondary_headers: u32,
    entries: Vec<FstEntry<'a>>,
}

impl<'a> Fst<'a> {
    pub fn parse(sector: &'a [u8]) -> Result<Self, WudError> {
        let magic = bytes::be32_at(sector, 0).ok_or(WudError::Truncated { at: 0 })?;
        if magic != FST_MAGIC {
            return Err(WudError::BadMagic {
                at: 0,
                found: magic,
            });
        }
        let file_offset_factor = bytes::be32_at(sector, 4).ok_or(WudError::Truncated { at: 4 })?;
        let secondary_headers = bytes::be32_at(sector, 8).ok_or(WudError::Truncated { at: 8 })?;
        let entries_at = usize::try_from(secondary_headers)
            .ok()
            .and_then(|count| count.checked_mul(FST_SECONDARY_HEADER_LEN))
            .and_then(|len| len.checked_add(FST_HEADER_LEN))
            .ok_or(WudError::BadHeader {
                at: 8,
                detail: "secondary header count overflows",
            })?;
        let root = bytes::slice_at(sector, entries_at, FST_ENTRY_LEN)
            .ok_or(WudError::Truncated { at: entries_at })?;
        let root_type =
            bytes::be32_at(root, FST_TYPE_NAME_AT).ok_or(WudError::Truncated { at: entries_at })?;
        let count = bytes::be32_at(root, FST_SIZE_AT).ok_or(WudError::Truncated {
            at: entries_at + FST_SIZE_AT,
        })? as usize;
        if root_type >> 24 != 1 || root_type & FST_NAME_MASK != 0 || count == 0 {
            return Err(WudError::BadHeader {
                at: entries_at,
                detail: "bad root entry",
            });
        }
        let len = count
            .checked_mul(FST_ENTRY_LEN)
            .ok_or(WudError::BadHeader {
                at: entries_at,
                detail: "entry count overflows",
            })?;
        let entries_src = bytes::slice_at(sector, entries_at, len)
            .ok_or(WudError::Truncated { at: entries_at })?;
        let names_at = entries_at.checked_add(len).ok_or(WudError::BadHeader {
            at: entries_at,
            detail: "name table overflows",
        })?;
        let mut entries = Vec::with_capacity(count);
        for (index, entry) in entries_src.chunks_exact(FST_ENTRY_LEN).enumerate() {
            let at = index * FST_ENTRY_LEN;
            let type_name = bytes::be32_at(entry, FST_TYPE_NAME_AT).ok_or(WudError::Truncated {
                at: entries_at + at,
            })?;
            let name_at = names_at
                .checked_add((type_name & FST_NAME_MASK) as usize)
                .ok_or(WudError::BadHeader {
                    at: entries_at,
                    detail: "name offset overflows",
                })?;
            let name = bytes::c_str_at(sector, name_at).ok_or(WudError::BadHeader {
                at: name_at,
                detail: "unterminated name",
            })?;
            let name = std::str::from_utf8(name).map_err(|_| WudError::BadName { at: name_at })?;
            entries.push(FstEntry {
                name,
                kind: (type_name >> 24) as u8,
                offset: bytes::be32_at(entry, FST_OFFSET_AT).ok_or(WudError::Truncated {
                    at: entries_at + at,
                })?,
                size: bytes::be32_at(entry, FST_SIZE_AT).ok_or(WudError::Truncated {
                    at: entries_at + at,
                })?,
                flags: bytes::be16_at(entry, FST_FLAGS_AT).ok_or(WudError::Truncated {
                    at: entries_at + at,
                })?,
                storage_cluster: bytes::be16_at(entry, FST_CLUSTER_AT).ok_or(
                    WudError::Truncated {
                        at: entries_at + at,
                    },
                )?,
            });
        }
        Ok(Self {
            file_offset_factor,
            secondary_headers,
            entries,
        })
    }

    pub fn entries(&self) -> &[FstEntry<'a>] {
        &self.entries
    }

    pub fn root(&self) -> Option<&FstEntry<'a>> {
        self.entries.first()
    }

    pub fn find(&self, name: &str) -> Option<&FstEntry<'a>> {
        self.entries.iter().find(|entry| entry.name == name)
    }

    /// A path for every entry, built from the directory ranges: the root is
    /// empty and a directory owns the entries up to its end index.
    pub fn paths(&self) -> Result<Vec<String>, WudError> {
        let root = self.entries.first().ok_or(WudError::BadHeader {
            at: 0,
            detail: "empty file table",
        })?;
        if !root.is_directory() || root.offset != 0 || root.size as usize > self.entries.len() {
            return Err(WudError::BadHeader {
                at: 0,
                detail: "bad root entry",
            });
        }
        let mut paths = vec![String::new(); self.entries.len()];
        let mut stack: Vec<(usize, usize)> = vec![(0, self.entries.len())];
        for (index, entry) in self.entries.iter().enumerate() {
            while stack.last().map(|&(_, end)| index >= end).unwrap_or(false) {
                if stack.len() == 1 {
                    return Err(WudError::BadHeader {
                        at: 0,
                        detail: "directory range does not cover the entry",
                    });
                }
                stack.pop();
            }
            let parent = *stack.last().ok_or(WudError::BadHeader {
                at: 0,
                detail: "entry outside every directory",
            })?;
            let path = if index == 0 {
                String::new()
            } else if parent.0 == 0 {
                entry.name.to_string()
            } else {
                format!("{}/{}", paths[parent.0], entry.name)
            };
            if entry.is_directory() {
                let end = entry.size as usize;
                if entry.offset as usize != parent.0 || end < index || end > parent.1 {
                    return Err(WudError::BadHeader {
                        at: 0,
                        detail: "bad directory range",
                    });
                }
                stack.push((index, end));
            }
            paths[index] = path;
        }
        Ok(paths)
    }

    /// The offset of a file's data from the start of its partition: two
    /// sectors past the file table, then the entry offset in file offset factor
    /// units.
    pub fn file_offset(&self, entry: &FstEntry) -> Option<u64> {
        if !entry.is_file() {
            return None;
        }
        let data = u64::from(entry.offset).checked_mul(u64::from(self.file_offset_factor))?;
        (u64::from(SECTOR_SIZE) * 2).checked_add(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn be32(out: &mut [u8], at: usize, value: u32) {
        out[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }

    fn partition_sector() -> Vec<u8> {
        let mut out = vec![0_u8; SECTOR_SIZE as usize];
        be32(&mut out, 0, PARTITION_MAGIC);
        out[PARTITION_CHECKSUM_AT..PARTITION_CHECKSUM_AT + PARTITION_CHECKSUM_LEN].fill(0x11);
        be32(&mut out, PARTITION_COUNT_AT, 2);
        out[PARTITION_ENTRIES_AT..PARTITION_ENTRIES_AT + 2].copy_from_slice(b"SI");
        be32(&mut out, PARTITION_ENTRIES_AT + PARTITION_START_AT, 5);
        let second = PARTITION_ENTRIES_AT + PARTITION_ENTRY_LEN;
        out[second..second + 18].copy_from_slice(b"GM0000000000000000");
        be32(&mut out, second + PARTITION_START_AT, 0x10);
        out
    }

    const ENTRIES_AT: usize = FST_HEADER_LEN + FST_SECONDARY_HEADER_LEN;

    fn fst_sector() -> Vec<u8> {
        let mut out = vec![0_u8; SECTOR_SIZE as usize];
        be32(&mut out, 0, FST_MAGIC);
        be32(&mut out, 4, 0x20);
        be32(&mut out, 8, 1);
        be32(&mut out, ENTRIES_AT, 0x0100_0000);
        be32(&mut out, ENTRIES_AT + FST_SIZE_AT, 4);
        let file = ENTRIES_AT + FST_ENTRY_LEN;
        be32(&mut out, file, 1);
        be32(&mut out, file + FST_OFFSET_AT, 4);
        be32(&mut out, file + FST_SIZE_AT, 0x1234);
        out[file + FST_FLAGS_AT..file + FST_FLAGS_AT + 2].copy_from_slice(&3_u16.to_be_bytes());
        out[file + FST_CLUSTER_AT..file + FST_CLUSTER_AT + 2].copy_from_slice(&2_u16.to_be_bytes());
        let dir = ENTRIES_AT + 2 * FST_ENTRY_LEN;
        be32(&mut out, dir, 0x0100_0000 | 10);
        be32(&mut out, dir + FST_SIZE_AT, 4);
        let nested = ENTRIES_AT + 3 * FST_ENTRY_LEN;
        be32(&mut out, nested, 14);
        let names_at = ENTRIES_AT + 4 * FST_ENTRY_LEN;
        out[names_at + 1..names_at + 9].copy_from_slice(b"file.bin");
        out[names_at + 10..names_at + 13].copy_from_slice(b"dir");
        out[names_at + 14..names_at + 24].copy_from_slice(b"nested.bin");
        out
    }

    #[test]
    fn reads_the_title_and_partitions() {
        let header = DiscHeader::parse(b"WUP-M-TEST").unwrap();
        assert_eq!(header.title, b"WUP-M-TEST");
        assert_eq!(
            DiscHeader::parse(&[0xFF; 10]).unwrap().title,
            &[0xFF; 10][..]
        );
        let sector = partition_sector();
        let table = PartitionTable::parse(&sector).unwrap();
        assert_eq!(table.checksum, [0x11; 20]);
        assert_eq!(
            table.checksum_region().len(),
            SECTOR_SIZE as usize - PARTITION_ENTRIES_AT
        );
        assert_eq!(table.partitions().len(), 2);
        assert_eq!(table.partitions()[0].name, "SI");
        assert_eq!(table.partitions()[0].start(), 5 * 0x8000);
        assert_eq!(table.find("SI").unwrap().start_sector, 5);
        assert_eq!(table.partitions()[1].name, "GM0000000000000000");
        assert_eq!(table.find("nope"), None);
        assert_eq!(
            table
                .find_prefix("GM")
                .map(|partition| partition.start_sector),
            Some(0x10)
        );
    }

    #[test]
    fn reads_the_file_table() {
        let sector = fst_sector();
        let fst = Fst::parse(&sector).unwrap();
        assert_eq!(fst.file_offset_factor, 0x20);
        assert_eq!(fst.secondary_headers, 1);
        let entries = fst.entries();
        assert_eq!(entries.len(), 4);
        assert_eq!(fst.root().unwrap().name, "");
        assert_eq!(entries[1].name, "file.bin");
        assert!(entries[1].is_file());
        assert_eq!(entries[1].offset, 4);
        assert_eq!(entries[1].size, 0x1234);
        assert_eq!(entries[1].flags, 3);
        assert_eq!(entries[1].storage_cluster, 2);
        assert_eq!(entries[2].name, "dir");
        assert!(!entries[2].is_file());
        assert!(entries[2].is_directory());
        assert_eq!(entries[2].parent(), Some(0));
        assert_eq!(entries[2].end_index(), Some(4));
        let paths = fst.paths().unwrap();
        assert_eq!(paths[0], "");
        assert_eq!(paths[1], "file.bin");
        assert_eq!(paths[2], "dir");
        assert_eq!(paths[3], "dir/nested.bin");
        assert_eq!(fst.file_offset(&entries[1]), Some(0x10080));
        assert_eq!(fst.file_offset(&entries[2]), None);
        assert_eq!(fst.find("file.bin").map(|entry| entry.size), Some(0x1234));
        assert!(fst.find("missing").is_none());
    }

    #[test]
    fn malformed_images_are_errors() {
        assert!(matches!(
            DiscHeader::parse(b"short"),
            Err(WudError::Truncated { .. })
        ));
        assert!(matches!(
            PartitionTable::parse(&[]),
            Err(WudError::Truncated { .. })
        ));
        let mut sector = partition_sector();
        be32(&mut sector, 0, 0);
        assert!(matches!(
            PartitionTable::parse(&sector),
            Err(WudError::BadMagic { .. })
        ));
        let mut sector = partition_sector();
        be32(&mut sector, PARTITION_COUNT_AT, 0xFFFF_FFFF);
        assert!(matches!(
            PartitionTable::parse(&sector),
            Err(WudError::Truncated { .. }) | Err(WudError::BadHeader { .. })
        ));
        let mut sector = fst_sector();
        be32(&mut sector, 0, 0);
        assert!(matches!(
            Fst::parse(&sector),
            Err(WudError::BadMagic { .. })
        ));
        let mut sector = fst_sector();
        be32(
            &mut sector,
            FST_HEADER_LEN + FST_SECONDARY_HEADER_LEN,
            0x0200_0000,
        );
        assert!(matches!(
            Fst::parse(&sector),
            Err(WudError::BadHeader { .. })
        ));
        let mut sector = fst_sector();
        be32(
            &mut sector,
            ENTRIES_AT + 2 * FST_ENTRY_LEN + FST_OFFSET_AT,
            5,
        );
        let fst = Fst::parse(&sector).unwrap();
        assert!(matches!(fst.paths(), Err(WudError::BadHeader { .. })));
        let mut sector = fst_sector();
        be32(&mut sector, 8, 0xFFFF_FFFF);
        assert!(matches!(
            Fst::parse(&sector),
            Err(WudError::Truncated { .. }) | Err(WudError::BadHeader { .. })
        ));
    }
}
