//! The 3DO Opera disc filesystem: volume header, directory blocks and entries.
//!
//! Layout from 4DO's `FileSystem` (`filesystem.h`, `directory.cpp`), the
//! reference implementation of the Opera filesystem: a 132-byte volume header
//! at the start of the disc (record type, `ZZZZZ` sync, version, flags, a
//! comment, a label, a volume id, block size and count, the root directory id,
//! its block count and size, and eight root directory copies), 20-byte
//! directory headers, and 72-byte directory entries with a variable-length
//! copy table. All fields are big-endian (the 3DO is an ARM6 in big-endian
//! mode).

use crate::common::bytes;

pub const VOLUME_HEADER_LEN: usize = 132;
pub const DIRECTORY_HEADER_LEN: usize = 20;
pub const DIRECTORY_ENTRY_LEN: usize = 72;
pub const SYNC_BYTES: [u8; 5] = *b"ZZZZZ";
pub const RECORD_TYPE: u8 = 1;
pub const RECORD_VERSION: u8 = 1;

pub const ENTRY_TYPE_MASK: u32 = 0x0000_000F;
pub const ENTRY_TYPE_FOLDER: u32 = 0x0000_0007;
pub const ENTRY_POS_MASK: u32 = 0xF000_0000;
pub const ENTRY_POS_LAST_IN_BLOCK: u32 = 0x4000_0000;
pub const ENTRY_POS_LAST_IN_DIR: u32 = 0xC000_0000;

const LABEL_AT: usize = 0x28;
const LABEL_LEN: usize = 32;
const COMMENT_AT: usize = 0x08;
const COMMENT_LEN: usize = 32;
const ID_AT: usize = 0x48;
const BLOCK_SIZE_AT: usize = 0x4C;
const BLOCK_COUNT_AT: usize = 0x50;
const ROOT_DIR_ID_AT: usize = 0x54;
const ROOT_DIR_BLOCKS_AT: usize = 0x58;
const ROOT_DIR_BLOCK_SIZE_AT: usize = 0x5C;
const LAST_ROOT_DIR_COPY_AT: usize = 0x60;
const ROOT_DIR_COPIES_AT: usize = 0x64;
const ROOT_DIR_COPY_COUNT: usize = 8;

const ENTRY_BLOCK_SIZE_AT: usize = 0x0C;
const ENTRY_LENGTH_BYTES_AT: usize = 0x10;
const ENTRY_LENGTH_BLOCKS_AT: usize = 0x14;
const ENTRY_BURST_AT: usize = 0x18;
const ENTRY_GAP_AT: usize = 0x1C;
const ENTRY_NAME_AT: usize = 0x20;
const ENTRY_NAME_LEN: usize = 32;
const ENTRY_LAST_COPY_AT: usize = 0x40;
const ENTRY_COPIES_AT: usize = 0x44;

#[derive(Debug)]
pub enum OperaError {
    Truncated { at: usize },
    BadMagic { actual: [u8; 8] },
    BadHeader { at: usize, detail: &'static str },
}

impl std::fmt::Display for OperaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the 3DO image ends at {at:#x}"),
            Self::BadMagic { actual } => write!(f, "not an Opera filesystem: found {actual:02X?}"),
            Self::BadHeader { at, detail } => {
                write!(f, "bad Opera header at {at:#x}: {detail}")
            }
        }
    }
}

impl std::error::Error for OperaError {}

#[derive(Debug, Clone, Copy)]
pub struct VolumeHeader<'a> {
    pub flags: u8,
    pub comment: &'a [u8],
    pub label: &'a [u8],
    pub id: u32,
    pub block_size: u32,
    pub block_count: u32,
    pub root_dir_id: u32,
    pub root_dir_blocks: u32,
    pub root_dir_block_size: u32,
    pub last_root_dir_copy: u32,
    pub root_dir_copies: [u32; ROOT_DIR_COPY_COUNT],
}

impl<'a> VolumeHeader<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, OperaError> {
        let header = src
            .get(..VOLUME_HEADER_LEN)
            .ok_or(OperaError::Truncated { at: src.len() })?;
        if header[0] != RECORD_TYPE
            || header.get(1..6) != Some(&SYNC_BYTES[..])
            || header[6] != RECORD_VERSION
        {
            return Err(OperaError::BadMagic {
                actual: [
                    header[0], header[1], header[2], header[3], header[4], header[5], header[6],
                    header[7],
                ],
            });
        }
        let mut root_dir_copies = [0_u32; ROOT_DIR_COPY_COUNT];
        for (index, copy) in root_dir_copies.iter_mut().enumerate() {
            *copy = bytes::be32_at(header, ROOT_DIR_COPIES_AT + index * 4).unwrap_or(0);
        }
        Ok(Self {
            flags: header[7],
            comment: &header[COMMENT_AT..COMMENT_AT + COMMENT_LEN],
            label: &header[LABEL_AT..LABEL_AT + LABEL_LEN],
            id: bytes::be32_at(header, ID_AT).unwrap_or(0),
            block_size: bytes::be32_at(header, BLOCK_SIZE_AT).unwrap_or(0),
            block_count: bytes::be32_at(header, BLOCK_COUNT_AT).unwrap_or(0),
            root_dir_id: bytes::be32_at(header, ROOT_DIR_ID_AT).unwrap_or(0),
            root_dir_blocks: bytes::be32_at(header, ROOT_DIR_BLOCKS_AT).unwrap_or(0),
            root_dir_block_size: bytes::be32_at(header, ROOT_DIR_BLOCK_SIZE_AT).unwrap_or(0),
            last_root_dir_copy: bytes::be32_at(header, LAST_ROOT_DIR_COPY_AT).unwrap_or(0),
            root_dir_copies,
        })
    }

    /// The label up to its first NUL.
    pub fn label_str(&self) -> &'a str {
        let end = self
            .label
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(self.label.len());
        std::str::from_utf8(&self.label[..end]).unwrap_or("")
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DirectoryHeader {
    pub next_block: i32,
    pub prev_block: i32,
    pub flags: u32,
    pub unused_offset: u32,
    pub directory_offset: u32,
}

impl DirectoryHeader {
    pub fn parse(src: &[u8]) -> Option<Self> {
        Some(Self {
            next_block: bytes::be32_at(src, 0)? as i32,
            prev_block: bytes::be32_at(src, 4)? as i32,
            flags: bytes::be32_at(src, 8)?,
            unused_offset: bytes::be32_at(src, 0x0C)?,
            directory_offset: bytes::be32_at(src, 0x10)?,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DirectoryEntry<'a> {
    pub flags: u32,
    pub id: u32,
    pub block_size: u32,
    pub entry_length_bytes: u32,
    pub entry_length_blocks: u32,
    pub burst: u32,
    pub gap: u32,
    pub file_name: &'a [u8],
    pub last_copy: u32,
    copies: &'a [u8],
}

impl<'a> DirectoryEntry<'a> {
    pub fn parse(src: &'a [u8]) -> Option<Self> {
        let fixed = src.get(..DIRECTORY_ENTRY_LEN)?;
        let last_copy = bytes::be32_at(fixed, ENTRY_LAST_COPY_AT)?;
        let copies_len = (last_copy as usize).checked_add(1)?.checked_mul(4)?;
        let copies = bytes::slice_at(src, ENTRY_COPIES_AT, copies_len)?;
        Some(Self {
            flags: bytes::be32_at(fixed, 0)?,
            id: bytes::be32_at(fixed, 4)?,
            block_size: bytes::be32_at(fixed, ENTRY_BLOCK_SIZE_AT)?,
            entry_length_bytes: bytes::be32_at(fixed, ENTRY_LENGTH_BYTES_AT)?,
            entry_length_blocks: bytes::be32_at(fixed, ENTRY_LENGTH_BLOCKS_AT)?,
            burst: bytes::be32_at(fixed, ENTRY_BURST_AT)?,
            gap: bytes::be32_at(fixed, ENTRY_GAP_AT)?,
            file_name: &fixed[ENTRY_NAME_AT..ENTRY_NAME_AT + ENTRY_NAME_LEN],
            last_copy,
            copies,
        })
    }

    /// The on-disc length of the entry: the fixed part and its copy table.
    pub fn len(&self) -> usize {
        DIRECTORY_ENTRY_LEN + self.copies.len()
    }

    pub fn is_directory(&self) -> bool {
        self.flags & ENTRY_TYPE_MASK == ENTRY_TYPE_FOLDER
    }

    /// The first data block of the entry, from its first copy.
    pub fn first_block(&self) -> Option<u32> {
        bytes::be32_at(self.copies, 0)
    }

    /// The file name up to its first NUL.
    pub fn name(&self) -> &'a str {
        let end = self
            .file_name
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(self.file_name.len());
        std::str::from_utf8(&self.file_name[..end]).unwrap_or("")
    }

    /// The entry's data in the disc image, from its first copy.
    pub fn data(&self, image: &'a [u8], block_size: usize) -> Option<&'a [u8]> {
        let start = (self.first_block()? as usize).checked_mul(block_size)?;
        let len = self.entry_length_bytes as usize;
        image.get(start..start.checked_add(len)?)
    }
}

/// An Opera filesystem over a disc image.
pub struct Disc<'a> {
    pub volume: VolumeHeader<'a>,
    src: &'a [u8],
}

impl<'a> Disc<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, OperaError> {
        let volume = VolumeHeader::parse(src)?;
        if volume.block_size == 0 {
            return Err(OperaError::BadHeader {
                at: BLOCK_SIZE_AT,
                detail: "zero block size",
            });
        }
        Ok(Self { volume, src })
    }

    /// The root directory entries, following the directory block chain.
    pub fn root_entries(&self) -> Result<Vec<DirectoryEntry<'a>>, OperaError> {
        let block_size = self.volume.root_dir_block_size as usize;
        if block_size == 0 {
            return Err(OperaError::BadHeader {
                at: ROOT_DIR_BLOCK_SIZE_AT,
                detail: "zero root directory block size",
            });
        }
        let mut at = (self.volume.root_dir_copies[0] as usize)
            .checked_mul(block_size)
            .ok_or(OperaError::BadHeader {
                at: ROOT_DIR_COPIES_AT,
                detail: "root directory offset overflows",
            })?;
        let mut header = DirectoryHeader::parse(self.src.get(at..).unwrap_or(&[])).ok_or(
            OperaError::BadHeader {
                at,
                detail: "root directory header truncated",
            },
        )?;
        let mut cursor = at
            .checked_add(DIRECTORY_HEADER_LEN)
            .ok_or(OperaError::BadHeader {
                at,
                detail: "root directory offset overflows",
            })?;
        let mut out = Vec::new();
        loop {
            let entry = DirectoryEntry::parse(self.src.get(cursor..).unwrap_or(&[])).ok_or(
                OperaError::BadHeader {
                    at: cursor,
                    detail: "directory entry truncated",
                },
            )?;
            cursor = cursor
                .checked_add(entry.len())
                .ok_or(OperaError::BadHeader {
                    at: cursor,
                    detail: "directory entry offset overflows",
                })?;
            let position = entry.flags & ENTRY_POS_MASK;
            let finished = position == ENTRY_POS_LAST_IN_DIR;
            out.push(entry);
            if finished {
                break;
            }
            if position == ENTRY_POS_LAST_IN_BLOCK {
                let next = cursor
                    .checked_add(block_size)
                    .and_then(|next| next.checked_sub(header.unused_offset as usize))
                    .ok_or(OperaError::BadHeader {
                        at: cursor,
                        detail: "next directory block overflows",
                    })?;
                header = DirectoryHeader::parse(self.src.get(next..).unwrap_or(&[])).ok_or(
                    OperaError::BadHeader {
                        at: next,
                        detail: "directory header truncated",
                    },
                )?;
                cursor = next
                    .checked_add(DIRECTORY_HEADER_LEN)
                    .ok_or(OperaError::BadHeader {
                        at: next,
                        detail: "directory offset overflows",
                    })?;
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: usize = 0x800;

    fn volume() -> Vec<u8> {
        let mut out = vec![0_u8; BLOCK * 2];
        out[0] = RECORD_TYPE;
        out[1..6].copy_from_slice(&SYNC_BYTES);
        out[6] = RECORD_VERSION;
        out[7] = 2;
        out[0x08..0x0D].copy_from_slice(b"Heads");
        out[0x28..0x2D].copy_from_slice(b"Label");
        out[0x48..0x4C].copy_from_slice(&7_u32.to_be_bytes());
        out[0x4C..0x50].copy_from_slice(&(BLOCK as u32).to_be_bytes());
        out[0x50..0x54].copy_from_slice(&2_u32.to_be_bytes());
        out[0x54..0x58].copy_from_slice(&1_u32.to_be_bytes());
        out[0x58..0x5C].copy_from_slice(&1_u32.to_be_bytes());
        out[0x5C..0x60].copy_from_slice(&(BLOCK as u32).to_be_bytes());
        out[0x64..0x68].copy_from_slice(&1_u32.to_be_bytes());
        out
    }

    fn with_entry(mut image: Vec<u8>, flags: u32) -> Vec<u8> {
        let block = BLOCK;
        let header = 0_usize;
        image[block + header + 0x0C..block + header + 0x10].copy_from_slice(&0_u32.to_be_bytes());
        let entry = block + DIRECTORY_HEADER_LEN;
        image[entry..entry + 4].copy_from_slice(&flags.to_be_bytes());
        image[entry + 4..entry + 8].copy_from_slice(&1_u32.to_be_bytes());
        image[entry + 0x10..entry + 0x14].copy_from_slice(&4_u32.to_be_bytes());
        image[entry + 0x14..entry + 0x18].copy_from_slice(&1_u32.to_be_bytes());
        image[entry + 0x20..entry + 0x24].copy_from_slice(b"File");
        image[entry + 0x40..entry + 0x44].copy_from_slice(&0_u32.to_be_bytes());
        image[entry + 0x44..entry + 0x48].copy_from_slice(&1_u32.to_be_bytes());
        image
    }

    #[test]
    fn reads_the_volume_header() {
        let image = volume();
        let header = VolumeHeader::parse(&image).unwrap();
        assert_eq!(header.flags, 2);
        assert_eq!(&header.comment[..5], b"Heads");
        assert_eq!(header.label_str(), "Label");
        assert_eq!(header.id, 7);
        assert_eq!(header.block_size, BLOCK as u32);
        assert_eq!(header.block_count, 2);
        assert_eq!(header.root_dir_copies[0], 1);
        assert_eq!(header.root_dir_copies[1], 0);
    }

    #[test]
    fn reads_the_root_directory() {
        let image = with_entry(volume(), ENTRY_POS_LAST_IN_DIR);
        let disc = Disc::parse(&image).unwrap();
        let entries = disc.root_entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert!(!entries[0].is_directory());
        assert_eq!(entries[0].name(), "File");
        assert_eq!(entries[0].first_block(), Some(1));
        assert_eq!(entries[0].data(&image, BLOCK).unwrap().len(), 4);
    }

    #[test]
    fn folders_are_recognized() {
        let image = with_entry(volume(), ENTRY_TYPE_FOLDER | ENTRY_POS_LAST_IN_DIR);
        let disc = Disc::parse(&image).unwrap();
        assert!(disc.root_entries().unwrap()[0].is_directory());
    }

    #[test]
    fn malformed_images_are_errors() {
        assert!(matches!(
            VolumeHeader::parse(&[]),
            Err(OperaError::Truncated { .. })
        ));
        assert!(matches!(
            VolumeHeader::parse(&[0; VOLUME_HEADER_LEN]),
            Err(OperaError::BadMagic { .. })
        ));
        let mut image = volume();
        image[0x4C..0x50].copy_from_slice(&0_u32.to_be_bytes());
        assert!(matches!(
            Disc::parse(&image),
            Err(OperaError::BadHeader { .. })
        ));
    }
}
