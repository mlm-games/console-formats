//! The 3DS CSAR sound archive (.bcsar): the block table, the file list and the
//! filename strings.
//!
//! Layout from GBATEK (3DS Files - Sound Archive (CSAR Format)): a `CSAR`
//! header with the byte order, header size, version, total size, block count
//! and 12-byte block entries (RefID, offset, size) for `STRG` (0x2000), `INFO`
//! (0x2001) and `FILE` (0x2002). INFO+8 holds 8-byte entries (RefID, offset
//! from INFO+8) for the resource lists; the File List (RefID 0x2106) is a count
//! and 8-byte entries (RefID 0x220A, offset from the list) whose 0x18-byte
//! records point into FILE+8 or name an external stream. STRG+8 points at the
//! filename string list (RefID 0x2400), a count and 12-byte entries
//! (RefID 0x1F01, offset from the list, size).

use crate::common::bytes;

const MAGIC: [u8; 4] = *b"CSAR";
const STRG_ID: u32 = 0x2000;
const INFO_ID: u32 = 0x2001;
const FILE_ID: u32 = 0x2002;
const BLOCK_COUNT_AT: usize = 0x10;
const BLOCK_TABLE_AT: usize = 0x14;
const BLOCK_ENTRY_LEN: usize = 12;
const HEADER_SIZE_AT: usize = 0x06;
const VERSION_AT: usize = 0x08;
const FILE_SIZE_AT: usize = 0x0C;
const INFO_LISTS_AT: usize = 0x08;
const INFO_LIST_LEN: usize = 8;
const FILE_LIST_ID: u32 = 0x2106;
const LIST_ENTRY_LEN: usize = 8;
const AUDIO_LIST_ID: u32 = 0x2100;
const BANK_LIST_ID: u32 = 0x2101;
const PLAYER_LIST_ID: u32 = 0x2102;
const WAVE_ARCHIVE_LIST_ID: u32 = 0x2103;
const SET_LIST_ID: u32 = 0x2104;
const GROUP_LIST_ID: u32 = 0x2105;
const ENTRY_AUDIO: u32 = 0x2200;
const ENTRY_BANK: u32 = 0x2206;
const ENTRY_PLAYER: u32 = 0x2209;
const ENTRY_WAVE_ARCHIVE: u32 = 0x2207;
const ENTRY_SET: u32 = 0x2204;
const ENTRY_GROUP: u32 = 0x2208;
const FILE_ENTRY_DATA_AT: usize = 0x0C;
const DATA_OFFSET_AT: usize = 0x10;
const DATA_SIZE_AT: usize = 0x14;
const EXT_INTERNAL_ID: u32 = 0x1F00;
const EXT_GROUP_ID: u32 = 0x0000;
const EXT_EXTERNAL_ID: u32 = 0x220D;
const STRG_LIST_AT: usize = 0x08;
const STRG_STRING_LIST_ID: u32 = 0x2400;
const STRG_ENTRY_LEN: usize = 12;
const STRG_FILE_ID: u32 = 0x1F01;
const STRG_SEARCH_TREE_ID: u32 = 0x2401;
const TREE_ENTRY_LEN: usize = 0x14;
const TREE_NAME_AT: usize = 0x0C;
const TREE_RESOURCE_AT: usize = 0x10;

#[derive(Debug)]
pub enum CsarError {
    Truncated { at: usize },
    BadMagic { at: usize, actual: [u8; 4] },
    BadByteOrder { actual: u16 },
    BadHeader { at: usize, detail: &'static str },
    BadName { at: usize },
}

impl std::fmt::Display for CsarError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the CSAR file ends at {at:#x}"),
            Self::BadMagic { at, actual } => write!(
                f,
                "not a CSAR file at {at:#x}: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::BadByteOrder { actual } => write!(f, "unknown byte order mark {actual:04X}"),
            Self::BadHeader { at, detail } => write!(f, "bad CSAR header at {at:#x}: {detail}"),
            Self::BadName { at } => write!(f, "the CSAR name at {at:#x} is not UTF-8"),
        }
    }
}

impl std::error::Error for CsarError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    pub offset: usize,
    pub size: usize,
}

/// One entry of an INFO list: its RefID and the absolute offset of its
/// record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListEntry {
    pub ref_id: u32,
    pub offset: usize,
}

/// One name in the STRG search tree: its index in the string list and the
/// INFO resource id it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameEntry {
    pub name_index: u32,
    pub resource_id: u32,
}

/// One Audio List entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioEntry {
    pub file_index: u32,
    pub player_id: u32,
    pub volume: u32,
    pub name_index: u32,
}

/// One Wave Archive List entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaveArchiveEntry {
    pub file_index: u32,
}

/// One Group List entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupEntry {
    pub file_index: u32,
    pub name_index: u32,
}

/// One Player List entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerEntry {
    pub index: u32,
    pub name_index: u32,
}

/// One Set List entry: the range of sound resource IDs and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetEntry {
    pub first_sound: u32,
    pub last_sound: u32,
    pub name_index: u32,
}

/// One Bank List entry and the wave archives it references.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankEntry {
    pub file_index: u32,
    pub name_index: u32,
    pub wave_archives: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileLocation<'a> {
    /// Inside the FILE block, at an offset from FILE+8.
    Internal { offset: u32, size: u32 },
    /// An external stream file, named by the entry.
    External(&'a str),
}

pub struct Csar<'a> {
    pub big_endian: bool,
    pub version: u32,
    pub strg: Option<Block>,
    pub info: Block,
    pub file: Block,
    src: &'a [u8],
}

impl<'a> Csar<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, CsarError> {
        let magic = src.get(..4).ok_or(CsarError::Truncated { at: 0 })?;
        if magic != &MAGIC[..] {
            return Err(CsarError::BadMagic {
                at: 0,
                actual: [magic[0], magic[1], magic[2], magic[3]],
            });
        }
        let order = bytes::be16_at(src, 4).ok_or(CsarError::Truncated { at: 4 })?;
        let big_endian = match order {
            0xFEFF => true,
            0xFFFE => false,
            actual => return Err(CsarError::BadByteOrder { actual }),
        };
        let header_size = usize::from(
            u16_at(src, HEADER_SIZE_AT, big_endian)
                .ok_or(CsarError::Truncated { at: HEADER_SIZE_AT })?,
        );
        let version =
            u32_at(src, VERSION_AT, big_endian).ok_or(CsarError::Truncated { at: VERSION_AT })?;
        let file_size = u32_at(src, FILE_SIZE_AT, big_endian)
            .ok_or(CsarError::Truncated { at: FILE_SIZE_AT })? as usize;
        if file_size > src.len() {
            return Err(CsarError::BadHeader {
                at: FILE_SIZE_AT,
                detail: "file size past the end",
            });
        }
        let block_count = u32_at(src, BLOCK_COUNT_AT, big_endian)
            .ok_or(CsarError::Truncated { at: BLOCK_COUNT_AT })? as usize;
        let table_len = block_count
            .checked_mul(BLOCK_ENTRY_LEN)
            .ok_or(CsarError::BadHeader {
                at: BLOCK_COUNT_AT,
                detail: "block table overflows",
            })?;
        BLOCK_TABLE_AT
            .checked_add(table_len)
            .filter(|&end| end <= header_size && end <= src.len())
            .ok_or(CsarError::BadHeader {
                at: BLOCK_COUNT_AT,
                detail: "block table past the header",
            })?;
        let mut strg = None;
        let mut info = None;
        let mut file = None;
        for index in 0..block_count {
            let at = BLOCK_TABLE_AT + index * BLOCK_ENTRY_LEN;
            let id = u32_at(src, at, big_endian).ok_or(CsarError::Truncated { at })?;
            let offset = u32_at(src, at + 4, big_endian)
                .ok_or(CsarError::Truncated { at: at + 4 })? as usize;
            let size = u32_at(src, at + 8, big_endian).ok_or(CsarError::Truncated { at: at + 8 })?
                as usize;
            offset
                .checked_add(size)
                .filter(|&end| end <= file_size)
                .ok_or(CsarError::BadHeader {
                    at,
                    detail: "block past the end",
                })?;
            let block = Block { offset, size };
            match id {
                STRG_ID => strg = Some(block),
                INFO_ID => info = Some(block),
                FILE_ID => file = Some(block),
                _ => {}
            }
        }
        let info = info.ok_or(CsarError::BadHeader {
            at: BLOCK_TABLE_AT,
            detail: "no INFO block",
        })?;
        let file = file.ok_or(CsarError::BadHeader {
            at: BLOCK_TABLE_AT,
            detail: "no FILE block",
        })?;
        Ok(Self {
            big_endian,
            version,
            strg,
            info,
            file,
            src,
        })
    }

    fn word(&self, at: usize) -> Option<u32> {
        u32_at(self.src, at, self.big_endian)
    }

    /// The RefID of an INFO list entry and its absolute offset.
    pub fn info_list(&self, ref_id: u32) -> Option<(u32, usize)> {
        let count = self.info.size.saturating_sub(INFO_LISTS_AT) / INFO_LIST_LEN;
        for index in 0..count {
            let at = self.info.offset + INFO_LISTS_AT + index * INFO_LIST_LEN;
            let id = self.word(at)?;
            let offset = self.word(at + 4)? as usize;
            if id == ref_id {
                return Some((id, (self.info.offset + INFO_LISTS_AT).checked_add(offset)?));
            }
        }
        None
    }

    /// The entries of an INFO list by its RefID (0x2100 audio, 0x2101 bank,
    /// 0x2102 player, 0x2103 wave archive, 0x2104 set, 0x2105 group,
    /// 0x2106 file).
    pub fn list(&self, ref_id: u32) -> Result<Vec<ListEntry>, CsarError> {
        let Some((_, list)) = self.info_list(ref_id) else {
            return Ok(Vec::new());
        };
        let end = self
            .info
            .offset
            .checked_add(self.info.size)
            .ok_or(CsarError::Truncated {
                at: self.info.offset,
            })?;
        if list.checked_add(4).is_none_or(|at| at > end) {
            return Err(CsarError::BadHeader {
                at: list,
                detail: "list outside INFO",
            });
        }
        let count = self.word(list).ok_or(CsarError::Truncated { at: list })? as usize;
        let mut out = Vec::with_capacity(count.min(self.info.size / LIST_ENTRY_LEN));
        for index in 0..count {
            let at = list
                .checked_add(4)
                .and_then(|at| at.checked_add(index.checked_mul(LIST_ENTRY_LEN)?))
                .ok_or(CsarError::Truncated { at: list })?;
            if at
                .checked_add(LIST_ENTRY_LEN)
                .is_none_or(|entry_end| entry_end > end)
            {
                return Err(CsarError::BadHeader {
                    at,
                    detail: "list entry outside INFO",
                });
            }
            let offset = list
                .checked_add(
                    self.word(at + 4)
                        .ok_or(CsarError::Truncated { at: at + 4 })? as usize,
                )
                .ok_or(CsarError::Truncated { at: at + 4 })?;
            if offset >= end {
                return Err(CsarError::BadHeader {
                    at,
                    detail: "entry offset outside INFO",
                });
            }
            out.push(ListEntry {
                ref_id: self.word(at).ok_or(CsarError::Truncated { at })?,
                offset,
            });
        }
        Ok(out)
    }

    /// The Audio List entries: the file each sound uses, its player, volume
    /// and name index.
    pub fn audio_entries(&self) -> Result<Vec<AudioEntry>, CsarError> {
        let mut out = Vec::new();
        for entry in self.list(AUDIO_LIST_ID)? {
            check_entry(entry, ENTRY_AUDIO)?;
            let at = entry.offset;
            out.push(AudioEntry {
                file_index: self.word(at).ok_or(CsarError::Truncated { at })?,
                player_id: self
                    .word(at + 4)
                    .ok_or(CsarError::Truncated { at: at + 4 })?,
                volume: self
                    .word(at + 8)
                    .ok_or(CsarError::Truncated { at: at + 8 })?,
                name_index: self
                    .word(at + 0x18)
                    .ok_or(CsarError::Truncated { at: at + 0x18 })?,
            });
        }
        Ok(out)
    }

    /// The Bank List entries: the file each bank uses, its name index and the
    /// wave archives it references.
    pub fn bank_entries(&self) -> Result<Vec<BankEntry>, CsarError> {
        let mut out = Vec::new();
        for entry in self.list(BANK_LIST_ID)? {
            check_entry(entry, ENTRY_BANK)?;
            let at = entry.offset;
            let ext = at.checked_add(0x14).ok_or(CsarError::Truncated { at })?;
            let count = self.word(ext).ok_or(CsarError::Truncated { at: ext })? as usize;
            let mut wave_archives = Vec::with_capacity(count.min(self.src.len() / 4));
            for index in 0..count {
                let field = ext
                    .checked_add(4)
                    .and_then(|field| field.checked_add(index.checked_mul(4)?))
                    .ok_or(CsarError::Truncated { at: ext })?;
                wave_archives.push(self.word(field).ok_or(CsarError::Truncated { at: field })?);
            }
            out.push(BankEntry {
                file_index: self.word(at).ok_or(CsarError::Truncated { at })?,
                name_index: self
                    .word(at + 0x10)
                    .ok_or(CsarError::Truncated { at: at + 0x10 })?,
                wave_archives,
            });
        }
        Ok(out)
    }

    /// The Wave Archive List entries.
    pub fn wave_archive_entries(&self) -> Result<Vec<WaveArchiveEntry>, CsarError> {
        let mut out = Vec::new();
        for entry in self.list(WAVE_ARCHIVE_LIST_ID)? {
            check_entry(entry, ENTRY_WAVE_ARCHIVE)?;
            out.push(WaveArchiveEntry {
                file_index: self
                    .word(entry.offset)
                    .ok_or(CsarError::Truncated { at: entry.offset })?,
            });
        }
        Ok(out)
    }

    /// The Group List entries.
    pub fn group_entries(&self) -> Result<Vec<GroupEntry>, CsarError> {
        let mut out = Vec::new();
        for entry in self.list(GROUP_LIST_ID)? {
            check_entry(entry, ENTRY_GROUP)?;
            let at = entry.offset;
            out.push(GroupEntry {
                file_index: self.word(at).ok_or(CsarError::Truncated { at })?,
                name_index: self
                    .word(at + 8)
                    .ok_or(CsarError::Truncated { at: at + 8 })?,
            });
        }
        Ok(out)
    }

    /// The Player List entries.
    pub fn player_entries(&self) -> Result<Vec<PlayerEntry>, CsarError> {
        let mut out = Vec::new();
        for entry in self.list(PLAYER_LIST_ID)? {
            check_entry(entry, ENTRY_PLAYER)?;
            let at = entry.offset;
            out.push(PlayerEntry {
                index: self.word(at).ok_or(CsarError::Truncated { at })?,
                name_index: self
                    .word(at + 8)
                    .ok_or(CsarError::Truncated { at: at + 8 })?,
            });
        }
        Ok(out)
    }

    /// The Set List entries.
    pub fn set_entries(&self) -> Result<Vec<SetEntry>, CsarError> {
        let mut out = Vec::new();
        for entry in self.list(SET_LIST_ID)? {
            check_entry(entry, ENTRY_SET)?;
            let at = entry.offset;
            out.push(SetEntry {
                first_sound: self.word(at).ok_or(CsarError::Truncated { at })?,
                last_sound: self
                    .word(at + 4)
                    .ok_or(CsarError::Truncated { at: at + 4 })?,
                name_index: self
                    .word(at + 0x1C)
                    .ok_or(CsarError::Truncated { at: at + 0x1C })?,
            });
        }
        Ok(out)
    }

    /// The number of files in the File List.
    pub fn file_count(&self) -> Result<Option<u32>, CsarError> {
        let Some((_, list)) = self.info_list(FILE_LIST_ID) else {
            return Ok(None);
        };
        let end = self
            .info
            .offset
            .checked_add(self.info.size)
            .ok_or(CsarError::Truncated {
                at: self.info.offset,
            })?;
        if list.checked_add(4).is_none_or(|at| at > end) {
            return Err(CsarError::BadHeader {
                at: list,
                detail: "list outside INFO",
            });
        }
        self.word(list)
            .map(Some)
            .ok_or(CsarError::Truncated { at: list })
    }

    /// Where a file entry points, by index in the File List.
    pub fn file_location(&self, index: usize) -> Result<Option<FileLocation<'a>>, CsarError> {
        let entries = self.list(FILE_LIST_ID)?;
        let Some(list_entry) = entries.get(index) else {
            return Ok(None);
        };
        if list_entry.ref_id != 0x220A {
            return Err(CsarError::BadHeader {
                at: list_entry.offset,
                detail: "not a file entry",
            });
        }
        let entry = list_entry.offset;
        if self.word(entry).ok_or(CsarError::Truncated { at: entry })? == EXT_EXTERNAL_ID {
            let name_at = entry
                .checked_add(FILE_ENTRY_DATA_AT)
                .ok_or(CsarError::Truncated { at: entry })?;
            let name = bytes::c_str_at(self.src, name_at).ok_or(CsarError::BadHeader {
                at: name_at,
                detail: "unterminated name",
            })?;
            let name = std::str::from_utf8(name).map_err(|_| CsarError::BadName { at: name_at })?;
            return Ok(Some(FileLocation::External(name)));
        }
        let ref_id = self
            .word(entry + FILE_ENTRY_DATA_AT)
            .ok_or(CsarError::Truncated { at: entry })?;
        if ref_id != EXT_INTERNAL_ID && ref_id != EXT_GROUP_ID {
            return Err(CsarError::BadHeader {
                at: entry,
                detail: "unknown file reference",
            });
        }
        Ok(Some(FileLocation::Internal {
            offset: self
                .word(entry + DATA_OFFSET_AT)
                .ok_or(CsarError::Truncated { at: entry })?,
            size: self
                .word(entry + DATA_SIZE_AT)
                .ok_or(CsarError::Truncated { at: entry })?,
        }))
    }

    /// The bytes of an internal file entry.
    pub fn file(&self, index: usize) -> Result<Option<&'a [u8]>, CsarError> {
        match self.file_location(index)? {
            Some(FileLocation::Internal { offset, size }) => {
                let at = self
                    .file
                    .offset
                    .checked_add(8)
                    .and_then(|at| at.checked_add(offset as usize))
                    .ok_or(CsarError::Truncated {
                        at: self.file.offset,
                    })?;
                let end = at
                    .checked_add(size as usize)
                    .ok_or(CsarError::Truncated { at })?;
                let block_end =
                    self.file
                        .offset
                        .checked_add(self.file.size)
                        .ok_or(CsarError::Truncated {
                            at: self.file.offset,
                        })?;
                if end > block_end {
                    return Err(CsarError::BadHeader {
                        at,
                        detail: "file outside the FILE block",
                    });
                }
                self.src
                    .get(at..end)
                    .map(Some)
                    .ok_or(CsarError::Truncated { at })
            }
            Some(FileLocation::External(_)) | None => Ok(None),
        }
    }

    pub fn names(&self) -> Result<Vec<&'a str>, CsarError> {
        let strg = self.strg.ok_or(CsarError::BadHeader {
            at: 0,
            detail: "no STRG block",
        })?;
        let base = strg
            .offset
            .checked_add(STRG_LIST_AT)
            .ok_or(CsarError::Truncated { at: strg.offset })?;
        let id = self.word(base).ok_or(CsarError::Truncated { at: base })?;
        if id != STRG_STRING_LIST_ID {
            return Err(CsarError::BadHeader {
                at: base,
                detail: "no filename string list",
            });
        }
        let next = base
            .checked_add(4)
            .ok_or(CsarError::Truncated { at: base })?;
        let offset = self.word(next).ok_or(CsarError::Truncated { at: next })? as usize;
        let list = base
            .checked_add(offset)
            .ok_or(CsarError::Truncated { at: base })?;
        let count = self.word(list).ok_or(CsarError::Truncated { at: list })? as usize;
        let mut names = Vec::with_capacity(count.min(strg.size / STRG_ENTRY_LEN));
        for index in 0..count {
            let entry = list
                .checked_add(4)
                .and_then(|at| at.checked_add(index.checked_mul(STRG_ENTRY_LEN)?))
                .ok_or(CsarError::Truncated { at: list })?;
            let file_id = self.word(entry).ok_or(CsarError::Truncated { at: entry })?;
            if file_id != STRG_FILE_ID {
                continue;
            }
            let name_at = list
                .checked_add(
                    self.word(entry + 4)
                        .ok_or(CsarError::Truncated { at: entry + 4 })?
                        as usize,
                )
                .ok_or(CsarError::Truncated { at: entry })?;
            if name_at
                >= strg
                    .offset
                    .checked_add(strg.size)
                    .ok_or(CsarError::Truncated { at: strg.offset })?
            {
                return Err(CsarError::BadHeader {
                    at: name_at,
                    detail: "name outside the STRG block",
                });
            }
            let name = bytes::c_str_at(self.src, name_at).ok_or(CsarError::BadHeader {
                at: name_at,
                detail: "unterminated name",
            })?;
            names.push(std::str::from_utf8(name).map_err(|_| CsarError::BadName { at: name_at })?);
        }
        Ok(names)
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

impl Csar<'_> {
    /// The name entries of the STRG search tree, mapping string indices to
    /// INFO resource ids. Test entries are skipped.
    pub fn name_tree(&self) -> Result<Vec<NameEntry>, CsarError> {
        let strg = self.strg.ok_or(CsarError::BadHeader {
            at: 0,
            detail: "no STRG block",
        })?;
        let base = strg
            .offset
            .checked_add(STRG_LIST_AT)
            .ok_or(CsarError::Truncated { at: strg.offset })?;
        let mut tree = None;
        for index in 0..2 {
            let at = base
                .checked_add(index * INFO_LIST_LEN)
                .ok_or(CsarError::Truncated { at: base })?;
            let id = self.word(at).ok_or(CsarError::Truncated { at })?;
            if id == STRG_SEARCH_TREE_ID {
                let offset = self
                    .word(at + 4)
                    .ok_or(CsarError::Truncated { at: at + 4 })?;
                tree = Some(
                    base.checked_add(offset as usize)
                        .ok_or(CsarError::Truncated { at: base })?,
                );
            }
        }
        let tree = tree.ok_or(CsarError::BadHeader {
            at: base,
            detail: "no filename search tree",
        })?;
        let count_at = tree
            .checked_add(4)
            .ok_or(CsarError::Truncated { at: tree })?;
        let count = self
            .word(count_at)
            .ok_or(CsarError::Truncated { at: count_at })? as usize;
        let end = strg
            .offset
            .checked_add(strg.size)
            .ok_or(CsarError::Truncated { at: strg.offset })?;
        let mut out = Vec::new();
        for index in 0..count {
            let at = tree
                .checked_add(8)
                .and_then(|at| at.checked_add(index.checked_mul(TREE_ENTRY_LEN)?))
                .ok_or(CsarError::Truncated { at: tree })?;
            if at
                .checked_add(TREE_ENTRY_LEN)
                .is_none_or(|entry_end| entry_end > end)
            {
                return Err(CsarError::BadHeader {
                    at,
                    detail: "tree entry outside STRG",
                });
            }
            let kind = u16_at(self.src, at, self.big_endian).ok_or(CsarError::Truncated { at })?;
            if kind != 1 {
                continue;
            }
            out.push(NameEntry {
                name_index: self.word(at + TREE_NAME_AT).ok_or(CsarError::Truncated {
                    at: at + TREE_NAME_AT,
                })?,
                resource_id: self
                    .word(at + TREE_RESOURCE_AT)
                    .ok_or(CsarError::Truncated {
                        at: at + TREE_RESOURCE_AT,
                    })?,
            });
        }
        Ok(out)
    }
}

fn check_entry(entry: ListEntry, ref_id: u32) -> Result<(), CsarError> {
    if entry.ref_id != ref_id {
        return Err(CsarError::BadHeader {
            at: entry.offset,
            detail: "unexpected list entry",
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(out: &mut [u8], at: usize, value: u32) {
        out[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }

    fn fixture() -> Vec<u8> {
        let mut out = vec![0_u8; 0x280];
        out[..4].copy_from_slice(&MAGIC);
        out[4..6].copy_from_slice(&0xFEFF_u16.to_be_bytes());
        out[6..8].copy_from_slice(&0x40_u16.to_be_bytes());
        word(&mut out, 8, 0x0200_0000);
        word(&mut out, 0x0C, 0x280);
        word(&mut out, 0x10, 3);
        word(&mut out, 0x14, STRG_ID);
        word(&mut out, 0x18, 0x40);
        word(&mut out, 0x1C, 0x60);
        word(&mut out, 0x20, INFO_ID);
        word(&mut out, 0x24, 0xA0);
        word(&mut out, 0x28, 0x100);
        word(&mut out, 0x2C, FILE_ID);
        word(&mut out, 0x30, 0x1A0);
        word(&mut out, 0x34, 0xE0);

        let strg = 0x40;
        out[strg..strg + 4].copy_from_slice(b"STRG");
        word(&mut out, strg + 4, 0x60);
        word(&mut out, strg + 8, STRG_STRING_LIST_ID);
        word(&mut out, strg + 0xC, 0x10);
        let list = strg + 8 + 0x10;
        word(&mut out, list, 2);
        word(&mut out, list + 4, STRG_FILE_ID);
        word(&mut out, list + 8, 0x1C);
        word(&mut out, list + 0xC, 7);
        word(&mut out, list + 0x10, STRG_FILE_ID);
        word(&mut out, list + 0x14, 0x23);
        word(&mut out, list + 0x18, 5);
        out[list + 0x1C..list + 0x23].copy_from_slice(b"BGM_01\0");
        out[list + 0x23..list + 0x29].copy_from_slice(b"SE_01\0");

        let info = 0xA0;
        out[info..info + 4].copy_from_slice(b"INFO");
        word(&mut out, info + 4, 0x100);
        word(&mut out, info + 8, FILE_LIST_ID);
        word(&mut out, info + 0xC, 0x48);
        let list = info + 8 + 0x48;
        word(&mut out, list, 2);
        word(&mut out, list + 4, 0x220A);
        word(&mut out, list + 8, 0x14);
        word(&mut out, list + 0xC, 0x220A);
        word(&mut out, list + 0x10, 0x30);
        let first = list + 0x14;
        word(&mut out, first, 0x220C);
        word(&mut out, first + 4, 0x0C);
        word(&mut out, first + FILE_ENTRY_DATA_AT, EXT_INTERNAL_ID);
        word(&mut out, first + DATA_OFFSET_AT, 0x18);
        word(&mut out, first + DATA_SIZE_AT, 4);
        let second = list + 0x30;
        word(&mut out, second, 0x220D);
        word(&mut out, second + 4, 0x0C);
        out[second + 0x0C..second + 0x15].copy_from_slice(b"stream/a\0");

        let file = 0x1A0;
        out[file..file + 4].copy_from_slice(b"FILE");
        word(&mut out, file + 4, 0xE0);
        out[file + 8 + 0x18..file + 8 + 0x1C].copy_from_slice(&[0xAA; 4]);
        out
    }

    fn resource_fixture() -> Vec<u8> {
        let mut out = vec![0_u8; 0x2C0];
        out[..4].copy_from_slice(&MAGIC);
        out[4..6].copy_from_slice(&0xFEFF_u16.to_be_bytes());
        out[6..8].copy_from_slice(&0x40_u16.to_be_bytes());
        word(&mut out, 8, 0x0200_0000);
        word(&mut out, 0x0C, 0x2C0);
        word(&mut out, 0x10, 3);
        word(&mut out, 0x14, INFO_ID);
        word(&mut out, 0x18, 0x40);
        word(&mut out, 0x1C, 0x180);
        word(&mut out, 0x20, FILE_ID);
        word(&mut out, 0x24, 0x1C0);
        word(&mut out, 0x28, 0x80);
        out[0x40..0x44].copy_from_slice(b"INFO");
        word(&mut out, 0x44, 0x180);
        word(&mut out, 0x48, AUDIO_LIST_ID);
        word(&mut out, 0x4C, 0x48);
        word(&mut out, 0x50, BANK_LIST_ID);
        word(&mut out, 0x54, 0x90);
        word(&mut out, 0x90, 1);
        word(&mut out, 0x94, 0x2200);
        word(&mut out, 0x98, 0x0C);
        word(&mut out, 0x9C, 3);
        word(&mut out, 0xA0, 0x0400_0001);
        word(&mut out, 0xA4, 0x40);
        word(&mut out, 0xB4, 7);
        word(&mut out, 0xD8, 1);
        word(&mut out, 0xDC, 0x2206);
        word(&mut out, 0xE0, 0x0C);
        word(&mut out, 0xE4, 2);
        word(&mut out, 0xF4, 9);
        word(&mut out, 0xF8, 2);
        word(&mut out, 0xFC, 0x0500_0000);
        word(&mut out, 0x100, 0x0500_0001);
        word(&mut out, 0x58, WAVE_ARCHIVE_LIST_ID);
        word(&mut out, 0x5C, 0xC8);
        word(&mut out, 0x60, GROUP_LIST_ID);
        word(&mut out, 0x64, 0xD8);
        word(&mut out, 0x68, PLAYER_LIST_ID);
        word(&mut out, 0x6C, 0xF0);
        word(&mut out, 0x70, SET_LIST_ID);
        word(&mut out, 0x74, 0x108);
        word(&mut out, 0x110, 1);
        word(&mut out, 0x114, 0x2207);
        word(&mut out, 0x118, 0x0C);
        word(&mut out, 0x11C, 4);
        word(&mut out, 0x120, 1);
        word(&mut out, 0x124, 0x2208);
        word(&mut out, 0x128, 0x0C);
        word(&mut out, 0x12C, 5);
        word(&mut out, 0x134, 11);
        word(&mut out, 0x138, 1);
        word(&mut out, 0x13C, 0x2209);
        word(&mut out, 0x140, 0x0C);
        word(&mut out, 0x144, 6);
        word(&mut out, 0x14C, 12);
        word(&mut out, 0x150, 1);
        word(&mut out, 0x154, 0x2204);
        word(&mut out, 0x158, 0x0C);
        word(&mut out, 0x15C, 0x0100_0001);
        word(&mut out, 0x160, 0x0100_0009);
        word(&mut out, 0x178, 13);
        out[0x1C0..0x1C4].copy_from_slice(b"FILE");
        word(&mut out, 0x1C4, 0x80);
        word(&mut out, 0x2C, STRG_ID);
        word(&mut out, 0x30, 0x240);
        word(&mut out, 0x34, 0x80);
        out[0x240..0x244].copy_from_slice(b"STRG");
        word(&mut out, 0x244, 0x80);
        word(&mut out, 0x248, STRG_STRING_LIST_ID);
        word(&mut out, 0x24C, 0x10);
        word(&mut out, 0x250, STRG_SEARCH_TREE_ID);
        word(&mut out, 0x254, 0x40);
        word(&mut out, 0x258, 1);
        word(&mut out, 0x25C, STRG_FILE_ID);
        word(&mut out, 0x260, 0x10);
        word(&mut out, 0x264, 4);
        out[0x268..0x26C].copy_from_slice(b"BGM\0");
        word(&mut out, 0x288, 0);
        word(&mut out, 0x28C, 2);
        word(&mut out, 0x294, 1);
        word(&mut out, 0x298, 2);
        out[0x2A4..0x2A6].copy_from_slice(&1_u16.to_be_bytes());
        word(&mut out, 0x2A8, 0xFFFF);
        word(&mut out, 0x2AC, 0xFFFF);
        word(&mut out, 0x2B4, 0x0100_0001);
        out
    }

    #[test]
    fn reads_resource_lists() {
        let bytes = resource_fixture();
        let csar = Csar::parse(&bytes).unwrap();
        let audio = csar.audio_entries().unwrap();
        assert_eq!(audio.len(), 1);
        assert_eq!(audio[0].file_index, 3);
        assert_eq!(audio[0].player_id, 0x0400_0001);
        assert_eq!(audio[0].volume, 0x40);
        assert_eq!(audio[0].name_index, 7);
        let banks = csar.bank_entries().unwrap();
        assert_eq!(banks.len(), 1);
        assert_eq!(banks[0].file_index, 2);
        assert_eq!(banks[0].name_index, 9);
        assert_eq!(banks[0].wave_archives, [0x0500_0000, 0x0500_0001]);
        assert_eq!(
            csar.wave_archive_entries().unwrap(),
            [WaveArchiveEntry { file_index: 4 }]
        );
        assert_eq!(
            csar.group_entries().unwrap(),
            [GroupEntry {
                file_index: 5,
                name_index: 11
            }]
        );
        assert_eq!(
            csar.player_entries().unwrap(),
            [PlayerEntry {
                index: 6,
                name_index: 12
            }]
        );
        assert_eq!(
            csar.name_tree().unwrap(),
            [NameEntry {
                name_index: 0,
                resource_id: 0x0100_0001
            }]
        );
        assert_eq!(csar.names().unwrap(), ["BGM"]);
        assert_eq!(
            csar.set_entries().unwrap(),
            [SetEntry {
                first_sound: 0x0100_0001,
                last_sound: 0x0100_0009,
                name_index: 13
            }]
        );
    }

    #[test]
    fn reads_blocks_files_and_names() {
        let bytes = fixture();
        let csar = Csar::parse(&bytes).unwrap();
        assert!(csar.big_endian);
        assert_eq!(csar.version, 0x0200_0000);
        assert_eq!(
            csar.strg,
            Some(Block {
                offset: 0x40,
                size: 0x60
            })
        );
        assert_eq!(
            csar.info,
            Block {
                offset: 0xA0,
                size: 0x100
            }
        );
        assert_eq!(
            csar.file,
            Block {
                offset: 0x1A0,
                size: 0xE0
            }
        );
        let files = csar.list(FILE_LIST_ID).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].ref_id, 0x220A);
        assert_eq!(files[0].offset, 0x104);
        assert_eq!(files[1].offset, 0x120);
        let mut bad = fixture();
        word(&mut bad, 0xF4 + 4, 0xFFFF);
        let patched = Csar::parse(&bad).unwrap();
        assert!(matches!(
            patched.list(FILE_LIST_ID),
            Err(CsarError::BadHeader { .. })
        ));
        assert!(csar.list(0x9999).unwrap().is_empty());
        assert_eq!(csar.file_count().unwrap(), Some(2));
        assert_eq!(csar.file(0).unwrap(), Some(&[0xAA; 4][..]));
        assert_eq!(
            csar.file_location(0).unwrap(),
            Some(FileLocation::Internal {
                offset: 0x18,
                size: 4
            })
        );
        assert_eq!(
            csar.file_location(1).unwrap(),
            Some(FileLocation::External("stream/a"))
        );
        assert_eq!(csar.file(1).unwrap(), None);
        assert_eq!(csar.file(2).unwrap(), None);
        assert_eq!(csar.names().unwrap(), ["BGM_01", "SE_01"]);
    }

    #[test]
    fn malformed_archives_are_errors() {
        assert!(matches!(Csar::parse(&[]), Err(CsarError::Truncated { .. })));
        assert!(matches!(
            Csar::parse(b"NOPE"),
            Err(CsarError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        bytes[4..6].copy_from_slice(&0_u16.to_be_bytes());
        assert!(matches!(
            Csar::parse(&bytes),
            Err(CsarError::BadByteOrder { .. })
        ));
        let mut bytes = fixture();
        word(&mut bytes, 0x14 + 4, 0xFFFF_FFFF);
        assert!(matches!(
            Csar::parse(&bytes),
            Err(CsarError::BadHeader { .. })
        ));
    }
}
