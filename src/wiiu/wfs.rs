//! The WFS filesystem (Wii U) volume header: block 0 carries the metadata header, the device
//! header, the root area header and the root quota area header.
//!
//! Layout from wfslib (`src/structs.h`, `src/area.h`): a metadata block header (flags, 20-byte
//! hash), the device header at 0x18 (IV, version, device type, the root quota metadata, the
//! transactions area), the area header at 0x60 (IV, block counts, root directory block, depth,
//! block size log2, fragments) and the quota area header after it (fragment table). Blocks are
//! read whole with the block size the area header declares.
//!
//! This reads a plain (unencrypted) WFS image. Encrypted devices (a console's MLC or USB drive)
//! need the console's keys and are not read here; the hash in each metadata header is exposed
//! but not verified.

use crate::common::bytes;

pub const VERSION: u32 = 0x0101_0800;

const METADATA_HEADER_AT: usize = 0x00;
const DEVICE_HEADER_AT: usize = 0x18;
const AREA_HEADER_AT: usize = 0x60;
const QUOTA_HEADER_AT: usize = AREA_HEADER_AT + 0x60;
const ENTRY_METADATA_LEN: usize = 0x2C;
const AREA_HEADER_LEN: usize = 0x60;
const QUOTA_HEADER_LEN: usize = 0x8;
const MAX_FRAGMENTS: usize = 480;
const VERSION_AT: usize = DEVICE_HEADER_AT + 4;
const BLOCK_SIZE_LOG2_AT: usize = AREA_HEADER_AT + 0x15;
const FRAGMENTS_COUNT_AT: usize = QUOTA_HEADER_AT + 4;
const FRAGMENTS_AT: usize = QUOTA_HEADER_AT + 8;

#[derive(Debug)]
pub enum WfsError {
    Truncated { at: usize },
    BadVersion { version: u32 },
    BadHeader { at: usize, detail: &'static str },
    BadBlockSize { log2: u8 },
    BadDirectory { at: usize, detail: &'static str },
    BadFile { at: usize, detail: &'static str },
    UnsupportedLayout { category: u8 },
    MissingPath { path: String },
}

impl std::fmt::Display for WfsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the WFS image ends at {at:#x}"),
            Self::BadVersion { version } => {
                write!(f, "WFS version {version:#010x} is not {VERSION:#010x}")
            }
            Self::BadHeader { at, detail } => write!(f, "bad WFS header at {at:#x}: {detail}"),
            Self::BadBlockSize { log2 } => {
                write!(
                    f,
                    "WFS block size 2^{log2} is not a whole number of 512-byte sectors"
                )
            }
            Self::BadDirectory { at, detail } => {
                write!(f, "bad WFS directory record at {at:#x}: {detail}")
            }
            Self::BadFile { at, detail } => write!(f, "bad WFS file record at {at:#x}: {detail}"),
            Self::UnsupportedLayout { category } => {
                write!(f, "WFS file layout category {category} is not read yet")
            }
            Self::MissingPath { path } => write!(f, "the WFS image holds no {path}"),
        }
    }
}

impl std::error::Error for WfsError {}

#[derive(Debug, Clone, Copy)]
pub struct MetadataBlockHeader {
    pub flags: u32,
    pub hash: [u8; 20],
}

impl MetadataBlockHeader {
    pub const AREA: u32 = 0x0040_0000;
    pub const ROOT_AREA: u32 = 0x0080_0000;
    pub const DIRECTORY_LEAF_TREE: u32 = 0x2000_0000;
    pub const DIRECTORY_ROOT_TREE: u32 = 0x4000_0000;
    pub const DIRECTORY: u32 = 0x8000_0000;
    pub const FLAGS_MASK: u32 = 0xFFF0_0000;
}

#[derive(Debug, Clone, Copy)]
pub struct Permissions {
    pub owner: u32,
    pub group: u32,
    pub mode: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct EntryMetadata {
    pub flags: u32,
    pub size_on_disk: u32,
    pub ctime: u32,
    pub mtime: u32,
    pub unknown: u32,
    pub file_size: u32,
    pub directory_block_number: u32,
    pub permissions: Permissions,
    pub metadata_log2_size: u8,
    pub size_category: u8,
    pub filename_length: u8,
    pub case_bitmap: u8,
}

impl EntryMetadata {
    pub const UNENCRYPTED_FILE: u32 = 0x0200_0000;
    pub const LINK: u32 = 0x0400_0000;
    pub const AREA_SIZE_BASIC: u32 = 0x1000_0000;
    pub const AREA_SIZE_REGULAR: u32 = 0x2000_0000;
    pub const QUOTA: u32 = 0x4000_0000;
    pub const DIRECTORY: u32 = 0x8000_0000;

    pub fn is_directory(&self) -> bool {
        !self.is_link() && self.flags & Self::DIRECTORY != 0
    }

    pub fn is_file(&self) -> bool {
        !self.is_link() && self.flags & Self::DIRECTORY == 0
    }

    pub fn is_link(&self) -> bool {
        self.flags & Self::LINK != 0
    }

    pub fn is_quota(&self) -> bool {
        self.flags & Self::DIRECTORY != 0 && self.flags & Self::QUOTA != 0
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DeviceHeader {
    pub iv: u32,
    pub version: u32,
    pub device_type: u16,
    pub root_quota: EntryMetadata,
    pub transactions_area_block_number: u32,
    pub transactions_area_blocks_count: u32,
}

impl DeviceHeader {
    pub const MLC: u16 = 0x136A;
    pub const USB: u16 = 0x16A2;
}

#[derive(Debug, Clone, Copy)]
pub struct Fragment {
    pub block_number: u32,
    pub blocks_count: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct AreaHeader {
    pub iv: u32,
    pub blocks_count: u32,
    pub root_directory_block_number: u32,
    pub shadow_directory_block_number_1: u32,
    pub shadow_directory_block_number_2: u32,
    pub depth: u8,
    pub block_size_log2: u8,
    pub large_block_size_log2: u8,
    pub cluster_block_size_log2: u8,
    pub area_type: u8,
    pub remainder_blocks_count: u16,
    pub first_fragments: [Fragment; 8],
    pub fragments_log2_block_size: u32,
}

impl AreaHeader {
    pub const TRANSACTIONS_AREA: u8 = 0;
    pub const QUOTA_AREA: u8 = 1;

    pub fn block_size(&self) -> usize {
        1usize << self.block_size_log2
    }
}

#[derive(Debug)]
pub struct QuotaHeader {
    pub max_fragments_count: u16,
    pub fragments_log2_block_size: u16,
    pub fragments_count: u32,
    pub fragments: Vec<Fragment>,
}

#[derive(Debug)]
pub struct Wfs<'a> {
    src: &'a [u8],
    pub metadata: MetadataBlockHeader,
    pub device: DeviceHeader,
    pub area: AreaHeader,
    pub quota: QuotaHeader,
}

fn u16_at(src: &[u8], at: usize) -> Result<u16, WfsError> {
    bytes::be16_at(src, at).ok_or(WfsError::Truncated { at })
}

fn u32_at(src: &[u8], at: usize) -> Result<u32, WfsError> {
    bytes::be32_at(src, at).ok_or(WfsError::Truncated { at })
}

fn entry_metadata_at(src: &[u8], at: usize) -> Result<EntryMetadata, WfsError> {
    let header = bytes::slice_at(src, at, ENTRY_METADATA_LEN).ok_or(WfsError::Truncated { at })?;
    Ok(EntryMetadata {
        flags: u32_at(header, 0x00)?,
        size_on_disk: u32_at(header, 0x04)?,
        ctime: u32_at(header, 0x08)?,
        mtime: u32_at(header, 0x0C)?,
        unknown: u32_at(header, 0x10)?,
        file_size: u32_at(header, 0x14)?,
        directory_block_number: u32_at(header, 0x18)?,
        permissions: Permissions {
            owner: u32_at(header, 0x1C)?,
            group: u32_at(header, 0x20)?,
            mode: u32_at(header, 0x24)?,
        },
        metadata_log2_size: header[0x28],
        size_category: header[0x29],
        filename_length: header[0x2A],
        case_bitmap: header[0x2B],
    })
}

impl<'a> Wfs<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, WfsError> {
        if src.len() < QUOTA_HEADER_AT + QUOTA_HEADER_LEN {
            return Err(WfsError::Truncated { at: 0 });
        }
        let flags = u32_at(src, METADATA_HEADER_AT)?;
        let mut hash = [0_u8; 20];
        hash.copy_from_slice(
            bytes::slice_at(src, METADATA_HEADER_AT + 4, 20)
                .ok_or(WfsError::Truncated { at: 4 })?,
        );
        let metadata = MetadataBlockHeader { flags, hash };
        let version = u32_at(src, VERSION_AT)?;
        if version != VERSION {
            return Err(WfsError::BadVersion { version });
        }
        let device = DeviceHeader {
            iv: u32_at(src, DEVICE_HEADER_AT)?,
            version,
            device_type: u16_at(src, DEVICE_HEADER_AT + 8)?,
            root_quota: entry_metadata_at(src, DEVICE_HEADER_AT + 0xC)?,
            transactions_area_block_number: u32_at(src, DEVICE_HEADER_AT + 0x38)?,
            transactions_area_blocks_count: u32_at(src, DEVICE_HEADER_AT + 0x3C)?,
        };
        let block_size_log2 = *src.get(BLOCK_SIZE_LOG2_AT).ok_or(WfsError::Truncated {
            at: BLOCK_SIZE_LOG2_AT,
        })?;
        if !(9..=16).contains(&block_size_log2) {
            return Err(WfsError::BadBlockSize {
                log2: block_size_log2,
            });
        }
        let block_size = 1usize << block_size_log2;
        if src.len() < block_size {
            return Err(WfsError::Truncated { at: block_size });
        }
        if bytes::slice_at(src, AREA_HEADER_AT, AREA_HEADER_LEN).is_none()
            || bytes::slice_at(src, QUOTA_HEADER_AT, QUOTA_HEADER_LEN).is_none()
        {
            return Err(WfsError::Truncated { at: AREA_HEADER_AT });
        }
        let mut first_fragments = [Fragment {
            block_number: 0,
            blocks_count: 0,
        }; 8];
        for (index, fragment) in first_fragments.iter_mut().enumerate() {
            let at = AREA_HEADER_AT + 0x1C + index * 8;
            fragment.block_number = u32_at(src, at)?;
            fragment.blocks_count = u32_at(src, at + 4)?;
        }
        let area = AreaHeader {
            iv: u32_at(src, AREA_HEADER_AT)?,
            blocks_count: u32_at(src, AREA_HEADER_AT + 4)?,
            root_directory_block_number: u32_at(src, AREA_HEADER_AT + 8)?,
            shadow_directory_block_number_1: u32_at(src, AREA_HEADER_AT + 12)?,
            shadow_directory_block_number_2: u32_at(src, AREA_HEADER_AT + 16)?,
            depth: src[AREA_HEADER_AT + 0x14],
            block_size_log2,
            large_block_size_log2: src[AREA_HEADER_AT + 0x16],
            cluster_block_size_log2: src[AREA_HEADER_AT + 0x17],
            area_type: src[AREA_HEADER_AT + 0x18],
            remainder_blocks_count: u16_at(src, AREA_HEADER_AT + 0x1A)?,
            first_fragments,
            fragments_log2_block_size: u32_at(src, AREA_HEADER_AT + 0x5C)?,
        };
        if area.blocks_count == 0 {
            return Err(WfsError::BadHeader {
                at: AREA_HEADER_AT + 4,
                detail: "area has no blocks",
            });
        }
        let max_fragments_count = u16_at(src, QUOTA_HEADER_AT)?;
        let fragments_log2_block_size = u16_at(src, QUOTA_HEADER_AT + 2)?;
        let fragments_count = u32_at(src, FRAGMENTS_COUNT_AT)? as usize;
        if fragments_count > usize::from(max_fragments_count) || fragments_count > MAX_FRAGMENTS {
            return Err(WfsError::BadHeader {
                at: FRAGMENTS_COUNT_AT,
                detail: "quota fragment count out of range",
            });
        }
        if FRAGMENTS_AT
            .checked_add(fragments_count * 8)
            .map(|end| end > block_size)
            != Some(false)
        {
            return Err(WfsError::BadHeader {
                at: FRAGMENTS_AT,
                detail: "quota fragments past the block",
            });
        }
        let mut fragments = Vec::with_capacity(fragments_count);
        for index in 0..fragments_count {
            let at = FRAGMENTS_AT + index * 8;
            fragments.push(Fragment {
                block_number: u32_at(src, at)?,
                blocks_count: u32_at(src, at + 4)?,
            });
        }
        Ok(Self {
            src,
            metadata,
            device,
            area,
            quota: QuotaHeader {
                max_fragments_count,
                fragments_log2_block_size,
                fragments_count: fragments_count as u32,
                fragments,
            },
        })
    }

    pub fn src(&self) -> &'a [u8] {
        self.src
    }

    pub fn block_size(&self) -> usize {
        self.area.block_size()
    }
}

const SUB_BLOCK_HEADER_AT: usize = 0x18;
const SUB_BLOCK_HEADER_LEN: usize = 0x20;
const DIRECTORY_TREE_HEADER_AT: usize = SUB_BLOCK_HEADER_AT + SUB_BLOCK_HEADER_LEN;
const MAX_DIRECTORY_DEPTH: usize = 32;
const MAX_TREE_DEPTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Directory,
    File,
    Link,
    Quota,
}

#[derive(Debug)]
pub struct DirectoryEntry {
    pub path: String,
    pub name: String,
    pub metadata: EntryMetadata,
    pub kind: EntryKind,
    /// The metadata block (an area block number) and the record's offset in it.
    pub block: u32,
    pub offset: usize,
}

impl<'a> Wfs<'a> {
    /// Every entry under the root directory, depth first, with names restored from
    /// their case bitmaps.
    pub fn walk(&self) -> Result<Vec<DirectoryEntry>, WfsError> {
        let mut out = Vec::new();
        let mut visited = std::collections::HashSet::new();
        self.walk_directory(
            self.area.root_directory_block_number,
            "",
            &mut out,
            &mut visited,
            0,
        )?;
        Ok(out)
    }

    fn block(&self, number: u32) -> Result<&'a [u8], WfsError> {
        if number >= self.area.blocks_count {
            return Err(WfsError::BadDirectory {
                at: number as usize,
                detail: "block past the area",
            });
        }
        let size = self.block_size();
        let start = (number as usize)
            .checked_mul(size)
            .ok_or(WfsError::BadDirectory {
                at: 0,
                detail: "block offset overflow",
            })?;
        bytes::slice_at(self.src, start, size).ok_or(WfsError::Truncated { at: start })
    }

    fn walk_directory(
        &self,
        number: u32,
        prefix: &str,
        out: &mut Vec<DirectoryEntry>,
        visited: &mut std::collections::HashSet<u32>,
        depth: usize,
    ) -> Result<(), WfsError> {
        if depth > MAX_DIRECTORY_DEPTH {
            return Err(WfsError::BadDirectory {
                at: number as usize,
                detail: "directory nests too deeply",
            });
        }
        if !visited.insert(number) {
            return Ok(());
        }
        let block = self.block(number)?;
        self.walk_tree_block(number, block, prefix, out, visited, depth, 0)
    }

    fn walk_tree_block(
        &self,
        block_number: u32,
        block: &'a [u8],
        prefix: &str,
        out: &mut Vec<DirectoryEntry>,
        visited: &mut std::collections::HashSet<u32>,
        directory_depth: usize,
        tree_depth: usize,
    ) -> Result<(), WfsError> {
        if tree_depth > MAX_TREE_DEPTH {
            return Err(WfsError::BadDirectory {
                at: 0,
                detail: "directory tree nests too deeply",
            });
        }
        let root = usize::from(u16_at(block, DIRECTORY_TREE_HEADER_AT)?);
        self.walk_tree_node(
            block_number,
            block,
            root,
            prefix,
            out,
            visited,
            directory_depth,
            tree_depth,
        )
    }

    fn walk_tree_node(
        &self,
        block_number: u32,
        block: &'a [u8],
        offset: usize,
        prefix: &str,
        out: &mut Vec<DirectoryEntry>,
        visited: &mut std::collections::HashSet<u32>,
        directory_depth: usize,
        tree_depth: usize,
    ) -> Result<(), WfsError> {
        let leaf_block = u32_at(block, 0)? & MetadataBlockHeader::DIRECTORY_LEAF_TREE != 0;
        let header = bytes::slice_at(block, offset, 2).ok_or(WfsError::BadDirectory {
            at: offset,
            detail: "node header out of range",
        })?;
        let prefix_len = usize::from(header[0]);
        let keys_count = usize::from(header[1]);
        let prefix_at = offset + 2;
        let key0_at = prefix_at + prefix_len;
        let has_leaf = keys_count > 0 && block.get(key0_at) == Some(&0);
        let leaf_size = if leaf_block { 2 } else { 4 };
        let mut size = 2 + prefix_len + keys_count * 3;
        if has_leaf && leaf_size != 2 {
            size += leaf_size - 2;
        }
        let node_size = size.next_power_of_two();
        let node_end = offset
            .checked_add(node_size)
            .filter(|&end| end <= block.len())
            .ok_or(WfsError::BadDirectory {
                at: offset,
                detail: "node past the block",
            })?;
        let values_base = if !leaf_block && has_leaf {
            node_end.checked_sub(4)
        } else {
            node_end.checked_sub(2)
        };
        let values_base = values_base.ok_or(WfsError::BadDirectory {
            at: offset,
            detail: "node too short for its values",
        })?;
        let prefix_bytes =
            bytes::slice_at(block, prefix_at, prefix_len).ok_or(WfsError::BadDirectory {
                at: prefix_at,
                detail: "node prefix out of range",
            })?;
        let node_prefix =
            std::str::from_utf8(prefix_bytes).map_err(|_| WfsError::BadDirectory {
                at: prefix_at,
                detail: "node prefix is not utf-8",
            })?;
        let full = format!("{prefix}{node_prefix}");
        let first = usize::from(has_leaf);
        for index in first..keys_count {
            let key = *block.get(key0_at + index).ok_or(WfsError::BadDirectory {
                at: key0_at + index,
                detail: "node key out of range",
            })?;
            let value_at = values_base
                .checked_sub(index * 2)
                .ok_or(WfsError::BadDirectory {
                    at: values_base,
                    detail: "node value out of range",
                })?;
            let value = usize::from(u16_at(block, value_at)?);
            let child = format!("{full}{}", char::from(key));
            if leaf_block {
                self.walk_tree_node(
                    block_number,
                    block,
                    value,
                    &child,
                    out,
                    visited,
                    directory_depth,
                    tree_depth + 1,
                )?;
            } else {
                let child_block = self.block(value as u32)?;
                self.walk_tree_block(
                    value as u32,
                    child_block,
                    &child,
                    out,
                    visited,
                    directory_depth,
                    tree_depth + 1,
                )?;
            }
        }
        if has_leaf && leaf_block {
            let metadata_at = usize::from(u16_at(block, values_base)?);
            let metadata = entry_metadata_at(block, metadata_at)?;
            let bitmap_at = metadata_at
                .checked_add(0x2B)
                .ok_or(WfsError::BadDirectory {
                    at: metadata_at,
                    detail: "metadata offset overflow",
                })?;
            let bitmap = block.get(bitmap_at..).ok_or(WfsError::BadDirectory {
                at: bitmap_at,
                detail: "case bitmap out of range",
            })?;
            if usize::from(metadata.filename_length) != full.len() {
                return Err(WfsError::BadDirectory {
                    at: metadata_at,
                    detail: "name length disagrees with the key",
                });
            }
            let mut name = full.into_bytes();
            for (index, byte) in name.iter_mut().enumerate() {
                let upper = bitmap
                    .get(index / 8)
                    .map(|bits| (bits >> (index % 8)) & 1 == 1)
                    .unwrap_or(false);
                *byte = if upper {
                    byte.to_ascii_uppercase()
                } else {
                    byte.to_ascii_lowercase()
                };
            }
            let name = String::from_utf8(name).map_err(|_| WfsError::BadDirectory {
                at: metadata_at,
                detail: "name is not utf-8",
            })?;
            let kind = if metadata.is_link() {
                EntryKind::Link
            } else if metadata.is_quota() {
                EntryKind::Quota
            } else if metadata.is_directory() {
                EntryKind::Directory
            } else {
                EntryKind::File
            };
            let path = if kind == EntryKind::Directory {
                format!("{prefix}{name}/")
            } else {
                format!("{prefix}{name}")
            };
            out.push(DirectoryEntry {
                path: path.clone(),
                name,
                metadata,
                kind,
                block: block_number,
                offset: metadata_at,
            });
            if kind == EntryKind::Directory {
                self.walk_directory(
                    metadata.directory_block_number,
                    &path,
                    out,
                    visited,
                    directory_depth + 1,
                )?;
            }
        }
        Ok(())
    }
}

impl<'a> Wfs<'a> {
    /// Read a file entry's bytes. Inline data sits after the metadata record; block,
    /// large-block and cluster layouts keep their data-unit table at the end of the
    /// metadata allocation, in reverse unit order.
    pub fn read_file(&self, entry: &DirectoryEntry) -> Result<Vec<u8>, WfsError> {
        if entry.kind != EntryKind::File {
            return Err(WfsError::BadFile {
                at: entry.offset,
                detail: "entry is not a file",
            });
        }
        let metadata = entry.metadata;
        let file_size = metadata.file_size as usize;
        let size_on_disk = metadata.size_on_disk as usize;
        if file_size > size_on_disk {
            return Err(WfsError::BadFile {
                at: entry.offset,
                detail: "file size past its blocks",
            });
        }
        let block = self.block(entry.block)?;
        let base = entry.offset + 0x2B + (usize::from(metadata.filename_length) + 7) / 8;
        let allocation_size = 1usize
            .checked_shl(u32::from(metadata.metadata_log2_size))
            .ok_or(WfsError::BadFile {
                at: entry.offset,
                detail: "metadata size out of range",
            })?;
        let allocation_end = entry
            .offset
            .checked_add(allocation_size)
            .filter(|&end| end <= block.len())
            .ok_or(WfsError::BadFile {
                at: entry.offset,
                detail: "metadata allocation past the block",
            })?;
        let mut out = Vec::new();
        out.try_reserve_exact(file_size)
            .map_err(|_| WfsError::BadFile {
                at: entry.offset,
                detail: "file is too large to hold",
            })?;
        let block_size_log2 = self.area.block_size_log2;
        let single = 1usize << block_size_log2;
        let (unit_size, item_len) = match metadata.size_category {
            0 => (1, 0),
            1 => (single, 0x18),
            2 => (single << 3, 0x18),
            3 => (single << 6, 0xA4),
            category => return Err(WfsError::UnsupportedLayout { category }),
        };
        let count = size_on_disk.div_ceil(unit_size.max(1));
        if metadata.size_category == 0 {
            let len = file_size.min(size_on_disk);
            let data = bytes::slice_at(block, base, len).ok_or(WfsError::BadFile {
                at: base,
                detail: "inline data past the block",
            })?;
            if base + len > allocation_end {
                return Err(WfsError::BadFile {
                    at: base,
                    detail: "inline data past the allocation",
                });
            }
            out.extend_from_slice(data);
            return Ok(out);
        }
        let items_start = metadata_items_start(base, count, item_len)?;
        if items_start < base {
            return Err(WfsError::BadFile {
                at: items_start,
                detail: "data-unit table overlaps the metadata",
            });
        }
        if items_start + count * item_len > allocation_end {
            return Err(WfsError::BadFile {
                at: items_start,
                detail: "data-unit table past the allocation",
            });
        }
        let mut offset = 0_usize;
        if metadata.size_category == 3 {
            let large = single << 3;
            let large_count = size_on_disk.div_ceil(large);
            for index in 0..large_count {
                let cluster = index / 8;
                let within = index % 8;
                let item = items_start + (count - 1 - cluster) * item_len;
                let base_number = u32_at(block, item)?;
                let number =
                    base_number
                        .checked_add((within as u32) * 8)
                        .ok_or(WfsError::BadFile {
                            at: item,
                            detail: "data block number overflow",
                        })?;
                let take = (file_size - offset).min(large);
                let data = self.block_bytes(number, large)?;
                out.extend_from_slice(&data[..take]);
                offset += take;
                if offset >= file_size {
                    break;
                }
            }
        } else {
            for unit in 0..count {
                let item = items_start + (count - 1 - unit) * item_len;
                let number = u32_at(block, item)?;
                let take = (file_size - offset).min(unit_size);
                let data = self.block_bytes(number, unit_size)?;
                out.extend_from_slice(&data[..take]);
                offset += take;
                if offset >= file_size {
                    break;
                }
            }
        }
        if out.len() != file_size {
            return Err(WfsError::BadFile {
                at: entry.offset,
                detail: "file data shorter than its size",
            });
        }
        Ok(out)
    }

    /// Find a file by path (case insensitive) and read it.
    pub fn read_path(&self, path: &str) -> Result<Vec<u8>, WfsError> {
        let wanted = path.trim_matches('/');
        let entries = self.walk()?;
        let entry = entries
            .iter()
            .find(|entry| {
                entry
                    .path
                    .trim_end_matches('/')
                    .eq_ignore_ascii_case(wanted)
            })
            .ok_or_else(|| WfsError::MissingPath {
                path: path.to_owned(),
            })?;
        self.read_file(entry)
    }

    fn block_bytes(&self, number: u32, len: usize) -> Result<&'a [u8], WfsError> {
        let start = (number as usize)
            .checked_mul(self.block_size())
            .ok_or(WfsError::BadFile {
                at: 0,
                detail: "block offset overflow",
            })?;
        bytes::slice_at(self.src, start, len).ok_or(WfsError::Truncated { at: start })
    }
}

fn metadata_items_start(base: usize, count: usize, item_len: usize) -> Result<usize, WfsError> {
    let items = count.checked_mul(item_len).ok_or(WfsError::BadFile {
        at: base,
        detail: "data-unit table overflow",
    })?;
    let region = base
        .checked_add(items)
        .and_then(|size| size.checked_next_power_of_two())
        .ok_or(WfsError::BadFile {
            at: base,
            detail: "data-unit table overflow",
        })?;
    region.checked_sub(items).ok_or(WfsError::BadFile {
        at: base,
        detail: "data-unit table underflow",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let block_size = 0x1000_usize;
        let mut out = vec![0_u8; block_size];
        out[0..4].copy_from_slice(&MetadataBlockHeader::AREA.to_be_bytes());
        out[DEVICE_HEADER_AT..DEVICE_HEADER_AT + 4].copy_from_slice(&0_u32.to_be_bytes());
        out[VERSION_AT..VERSION_AT + 4].copy_from_slice(&VERSION.to_be_bytes());
        out[DEVICE_HEADER_AT + 8..DEVICE_HEADER_AT + 10]
            .copy_from_slice(&DeviceHeader::USB.to_be_bytes());
        let quota_at = DEVICE_HEADER_AT + 0xC;
        out[quota_at..quota_at + 4]
            .copy_from_slice(&(EntryMetadata::DIRECTORY | EntryMetadata::QUOTA).to_be_bytes());
        out[AREA_HEADER_AT + 4..AREA_HEADER_AT + 8].copy_from_slice(&0x100_u32.to_be_bytes());
        out[AREA_HEADER_AT + 8..AREA_HEADER_AT + 12].copy_from_slice(&3_u32.to_be_bytes());
        out[AREA_HEADER_AT + 0x15] = 12;
        out[AREA_HEADER_AT + 0x16] = 15;
        out[AREA_HEADER_AT + 0x17] = 18;
        out[AREA_HEADER_AT + 0x18] = AreaHeader::QUOTA_AREA;
        out[QUOTA_HEADER_AT..QUOTA_HEADER_AT + 2].copy_from_slice(&480_u16.to_be_bytes());
        out[QUOTA_HEADER_AT + 2..QUOTA_HEADER_AT + 4].copy_from_slice(&9_u16.to_be_bytes());
        out[FRAGMENTS_COUNT_AT..FRAGMENTS_COUNT_AT + 4].copy_from_slice(&2_u32.to_be_bytes());
        out[FRAGMENTS_AT..FRAGMENTS_AT + 4].copy_from_slice(&0_u32.to_be_bytes());
        out[FRAGMENTS_AT + 4..FRAGMENTS_AT + 8].copy_from_slice(&0x100_u32.to_be_bytes());
        out[FRAGMENTS_AT + 8..FRAGMENTS_AT + 12].copy_from_slice(&0x40_u32.to_be_bytes());
        out[FRAGMENTS_AT + 12..FRAGMENTS_AT + 16].copy_from_slice(&0xC0_u32.to_be_bytes());
        out
    }

    fn directory_fixture() -> Vec<u8> {
        let mut out = fixture();
        out.resize(0x4000, 0);
        let block = 0x3000;
        out[block..block + 4].copy_from_slice(
            &(MetadataBlockHeader::DIRECTORY | MetadataBlockHeader::DIRECTORY_LEAF_TREE)
                .to_be_bytes(),
        );
        let tree = block + DIRECTORY_TREE_HEADER_AT;
        out[tree..tree + 2].copy_from_slice(&0x40_u16.to_be_bytes());
        out[tree + 2..tree + 4].copy_from_slice(&1_u16.to_be_bytes());
        let node = block + 0x40;
        out[node] = 4;
        out[node + 1] = 1;
        out[node + 2..node + 6].copy_from_slice(b"test");
        out[node + 6] = 0;
        out[node + 14..node + 16].copy_from_slice(&0x60_u16.to_be_bytes());
        let metadata = block + 0x60;
        out[metadata + 0x04..metadata + 0x08].copy_from_slice(&4_u32.to_be_bytes());
        out[metadata + 0x14..metadata + 0x18].copy_from_slice(&4_u32.to_be_bytes());
        out[metadata + 0x28] = 6;
        out[metadata + 0x2A] = 4;
        out[metadata + 0x2B] = 0b0000_0001;
        out[metadata + 0x2C..metadata + 0x30].copy_from_slice(b"DATA");
        out
    }

    #[test]
    fn reads_inline_files() {
        let bytes = directory_fixture();
        let wfs = Wfs::parse(&bytes).unwrap();
        let entries = wfs.walk().unwrap();
        assert_eq!(wfs.read_file(&entries[0]).unwrap(), b"DATA");
        assert_eq!(wfs.read_path("/test").unwrap(), b"DATA");
        assert!(matches!(
            wfs.read_path("nope"),
            Err(WfsError::MissingPath { .. })
        ));
    }

    #[test]
    fn walks_the_root_directory() {
        let bytes = directory_fixture();
        let wfs = Wfs::parse(&bytes).unwrap();
        let entries = wfs.walk().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "Test");
        assert_eq!(entries[0].path, "Test");
        assert_eq!(entries[0].kind, EntryKind::File);
    }

    #[test]
    fn malformed_directories_are_errors() {
        let mut bytes = directory_fixture();
        let tree = 0x3000 + DIRECTORY_TREE_HEADER_AT;
        bytes[tree..tree + 2].copy_from_slice(&0xFFFF_u16.to_be_bytes());
        let wfs = Wfs::parse(&bytes).unwrap();
        assert!(matches!(wfs.walk(), Err(WfsError::BadDirectory { .. })));
    }

    #[test]
    fn reads_the_volume_header() {
        let bytes = fixture();
        let wfs = Wfs::parse(&bytes).unwrap();
        assert_eq!(wfs.device.version, VERSION);
        assert_eq!(wfs.device.device_type, DeviceHeader::USB);
        assert!(wfs.device.root_quota.is_quota());
        assert!(wfs.device.root_quota.is_directory());
        assert_eq!(wfs.area.block_size_log2, 12);
        assert_eq!(wfs.block_size(), 0x1000);
        assert_eq!(wfs.area.root_directory_block_number, 3);
        assert_eq!(wfs.area.blocks_count, 0x100);
        assert_eq!(wfs.quota.fragments_count, 2);
        assert_eq!(wfs.quota.fragments[1].blocks_count, 0xC0);
    }

    #[test]
    fn malformed_images_are_errors() {
        assert!(matches!(
            Wfs::parse(&[0; 8]),
            Err(WfsError::Truncated { .. })
        ));
        let mut bytes = fixture();
        bytes[VERSION_AT] = 0;
        assert!(matches!(
            Wfs::parse(&bytes),
            Err(WfsError::BadVersion { .. })
        ));
        let mut bytes = fixture();
        bytes[BLOCK_SIZE_LOG2_AT] = 3;
        assert!(matches!(
            Wfs::parse(&bytes),
            Err(WfsError::BadBlockSize { .. })
        ));
        let mut bytes = fixture();
        bytes[FRAGMENTS_COUNT_AT] = 0xFF;
        assert!(matches!(
            Wfs::parse(&bytes),
            Err(WfsError::BadHeader { .. })
        ));
    }
}
