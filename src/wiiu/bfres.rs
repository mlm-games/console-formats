//! The BFRES resource container (Wii U NW4F): a self-relative index-group table of named
//! entries, one group per resource kind.
//!
//! Layout from the Wind Waker HD verify harness's blob reader (`wwhd/tools/verify/src/blobfile.h`)
//! and tomolib's BFRES reader: `FRES`, then the byte order mark (at 0x08 in the Wii U header, at
//! 0x0C in the Switch layout), index group offsets at 0x20, each group a count at +4 and 16-byte
//! entries from +8 whose name and data words are self-relative offsets. Group 11 holds the
//! embedded external files, each a self-relative data offset and a size.

use crate::common::bytes;

const MAGIC: [u8; 4] = *b"FRES";
const GROUP_TABLE_AT: usize = 0x20;
const GROUP_SLOTS: usize = 12;
const EXTERNAL_FILES: usize = 11;
const ENTRY_LEN: usize = 0x10;
const GROUP_HEADER_LEN: usize = 0x8;

#[derive(Debug)]
pub enum BfresError {
    BadMagic {
        actual: [u8; 4],
    },
    Truncated {
        at: usize,
    },
    BadHeader {
        at: usize,
        detail: &'static str,
    },
    BadGroup {
        index: usize,
        at: usize,
        detail: &'static str,
    },
    BadEntry {
        group: usize,
        index: usize,
        detail: &'static str,
    },
    BadName {
        at: usize,
        detail: &'static str,
    },
}

impl std::fmt::Display for BfresError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(
                f,
                "not a BFRES file: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::Truncated { at } => write!(f, "the BFRES file ends at {at:#x}"),
            Self::BadHeader { at, detail } => write!(f, "bad BFRES header at {at:#x}: {detail}"),
            Self::BadGroup { index, at, detail } => {
                write!(f, "bad BFRES group {index} at {at:#x}: {detail}")
            }
            Self::BadEntry {
                group,
                index,
                detail,
            } => write!(f, "bad BFRES entry {index} of group {group}: {detail}"),
            Self::BadName { at, detail } => write!(f, "bad BFRES name at {at:#x}: {detail}"),
        }
    }
}

impl std::error::Error for BfresError {}

#[derive(Debug, Clone, Copy)]
pub struct GroupEntry<'a> {
    pub name: &'a str,
    pub data_at: usize,
}

#[derive(Debug)]
pub struct Group<'a> {
    pub index: usize,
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
}

#[derive(Debug)]
pub struct Bfres<'a> {
    src: &'a [u8],
    groups: Vec<Group<'a>>,
    external: Vec<(&'a str, &'a [u8])>,
}

fn has_bom(src: &[u8], at: usize) -> bool {
    matches!(
        (src.get(at), src.get(at + 1)),
        (Some(&0xFE), Some(&0xFF)) | (Some(&0xFF), Some(&0xFE))
    )
}

fn relative(src: &[u8], field: usize, limit: usize) -> Option<usize> {
    let offset = bytes::be32_at(src, field)? as i32;
    let target = field as i64 + i64::from(offset);
    if target < 0 || target as usize >= limit {
        return None;
    }
    Some(target as usize)
}

impl<'a> Bfres<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, BfresError> {
        let magic = src.get(..4).ok_or(BfresError::Truncated { at: 0 })?;
        if magic != &MAGIC[..] {
            return Err(BfresError::BadMagic {
                actual: [magic[0], magic[1], magic[2], magic[3]],
            });
        }
        // The byte order mark sits at 0x08 in the Wii U header (the blob reader checks it
        // there) and at 0x0C in the Switch layout (tomolib reads it there); accept either.
        let bom_at = if has_bom(src, 8) {
            8
        } else if has_bom(src, 0xC) {
            0xC
        } else {
            return Err(BfresError::BadHeader {
                at: 8,
                detail: "no byte order mark",
            });
        };
        if src.get(bom_at..bom_at + 2) != Some(&[0xFE, 0xFF][..]) {
            return Err(BfresError::BadHeader {
                at: bom_at,
                detail: "not a big-endian BFRES",
            });
        }
        let file_size = src.len();
        let mut groups = Vec::new();
        let mut external = Vec::new();
        for index in 0..GROUP_SLOTS {
            let field = GROUP_TABLE_AT + index * 4;
            let Some(offset) = bytes::be32_at(src, field) else {
                return Err(BfresError::Truncated { at: field });
            };
            if offset == 0 {
                continue;
            }
            let at = relative(src, field, file_size).ok_or(BfresError::BadGroup {
                index,
                at: field,
                detail: "group offset out of range",
            })?;
            let count = bytes::be32_at(src, at + 4).ok_or(BfresError::BadGroup {
                index,
                at,
                detail: "group header truncated",
            })? as usize;
            count
                .checked_add(1)
                .and_then(|entries| entries.checked_mul(ENTRY_LEN))
                .and_then(|table| at.checked_add(GROUP_HEADER_LEN)?.checked_add(table))
                .filter(|&end| end <= file_size)
                .ok_or(BfresError::BadGroup {
                    index,
                    at,
                    detail: "entry table out of range",
                })?;
            let mut entries = Vec::with_capacity(count);
            for entry_index in 1..=count {
                let entry_at = at + GROUP_HEADER_LEN + entry_index * ENTRY_LEN;
                let name_field = entry_at + 8;
                let name_at = relative(src, name_field, file_size).ok_or(BfresError::BadEntry {
                    group: index,
                    index: entry_index,
                    detail: "name offset out of range",
                })?;
                let name_bytes =
                    bytes::c_str_at(&src[..file_size], name_at).ok_or(BfresError::BadName {
                        at: name_at,
                        detail: "name not terminated",
                    })?;
                let name = std::str::from_utf8(name_bytes).map_err(|_| BfresError::BadName {
                    at: name_at,
                    detail: "name is not utf-8",
                })?;
                let data_field = entry_at + 12;
                let data_at = relative(src, data_field, file_size).ok_or(BfresError::BadEntry {
                    group: index,
                    index: entry_index,
                    detail: "data offset out of range",
                })?;
                if index == EXTERNAL_FILES {
                    let file_offset = bytes::be32_at(src, data_at).ok_or(BfresError::BadEntry {
                        group: index,
                        index: entry_index,
                        detail: "file record truncated",
                    })? as i32;
                    let size = bytes::be32_at(src, data_at + 4).ok_or(BfresError::BadEntry {
                        group: index,
                        index: entry_index,
                        detail: "file record truncated",
                    })? as usize;
                    let start = data_at as i64 + i64::from(file_offset);
                    let end = start + size as i64;
                    if start < 0 || end > file_size as i64 {
                        return Err(BfresError::BadEntry {
                            group: index,
                            index: entry_index,
                            detail: "file data out of range",
                        });
                    }
                    external.push((name, &src[start as usize..end as usize]));
                }
                entries.push(GroupEntry { name, data_at });
            }
            groups.push(Group { index, entries });
        }
        Ok(Self {
            src,
            groups,
            external,
        })
    }

    pub fn src(&self) -> &'a [u8] {
        self.src
    }

    pub fn group(&self, index: usize) -> Option<&Group<'a>> {
        self.groups.iter().find(|group| group.index == index)
    }

    pub fn groups(&self) -> impl Iterator<Item = &Group<'a>> + '_ {
        self.groups.iter()
    }

    pub fn external_files(&self) -> impl Iterator<Item = (&'a str, &'a [u8])> + '_ {
        self.external.iter().copied()
    }

    pub fn external_file(&self, name: &str) -> Option<&'a [u8]> {
        self.external
            .iter()
            .find(|(candidate, _)| *candidate == name)
            .map(|(_, data)| *data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let group_at = 0x50_usize;
        let name_at = 0x78_usize;
        let record_at = 0x84_usize;
        let data_at = 0x8C_usize;
        let mut out = vec![0_u8; 0x90];
        out[0..4].copy_from_slice(&MAGIC);
        out[4..8].copy_from_slice(&0x0008_0001_u32.to_be_bytes());
        out[8..10].copy_from_slice(&[0xFE, 0xFF]);
        let file_size = out.len() as u32;
        out[0xC..0x10].copy_from_slice(&file_size.to_be_bytes());
        let field = GROUP_TABLE_AT + EXTERNAL_FILES * 4;
        out[field..field + 4].copy_from_slice(&((group_at - field) as i32).to_be_bytes());
        out[group_at + 4..group_at + 8].copy_from_slice(&1_u32.to_be_bytes());
        let entry_at = group_at + GROUP_HEADER_LEN + ENTRY_LEN;
        let name_field = entry_at + 8;
        out[name_field..name_field + 4]
            .copy_from_slice(&((name_at - name_field) as i32).to_be_bytes());
        let data_field = entry_at + 12;
        out[data_field..data_field + 4]
            .copy_from_slice(&((record_at - data_field) as i32).to_be_bytes());
        out[name_at..name_at + 9].copy_from_slice(b"data.bin\0");
        out[record_at..record_at + 4]
            .copy_from_slice(&((data_at - record_at) as i32).to_be_bytes());
        out[record_at + 4..record_at + 8].copy_from_slice(&4_u32.to_be_bytes());
        out[data_at..data_at + 4].copy_from_slice(b"ABCD");
        out
    }

    #[test]
    fn reads_index_groups_and_external_files() {
        let bytes = fixture();
        let bfres = Bfres::parse(&bytes).unwrap();
        assert_eq!(bfres.groups().count(), 1);
        let group = bfres.group(EXTERNAL_FILES).unwrap();
        assert_eq!(group.entries().count(), 1);
        let entry = group.entry("data.bin").unwrap();
        assert_eq!(entry.data_at, 0x84);
        assert_eq!(bfres.external_file("data.bin"), Some(&b"ABCD"[..]));
        assert_eq!(bfres.external_files().count(), 1);
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(
            Bfres::parse(b"ab"),
            Err(BfresError::Truncated { .. })
        ));
        let mut bytes = fixture();
        bytes[0] = 0;
        assert!(matches!(
            Bfres::parse(&bytes),
            Err(BfresError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        let field = GROUP_TABLE_AT + EXTERNAL_FILES * 4;
        bytes[field..field + 4].copy_from_slice(&0x7FFF_FFFF_i32.to_be_bytes());
        assert!(matches!(
            Bfres::parse(&bytes),
            Err(BfresError::BadGroup { .. })
        ));
    }
}
