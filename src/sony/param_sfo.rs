//! PARAM.SFO metadata (PS3, PSP, Vita, PS4, PS5): the key/value table every
//! Sony package and save carries.
//!
//! Layout from psdevwiki (PARAM.SFO): the magic bytes `00 50 53 46`, a version
//! at 4, the key table offset at 8, the data table offset at 0xC and the entry
//! count at 0x10, all little-endian. Each 16-byte entry from 0x14 holds the key
//! offset, a format, the used and maximum lengths and the data offset. Formats
//! are 0x0004 (raw UTF-8), 0x0204 (NUL-terminated UTF-8) and 0x0404 (32-bit
//! integer). Keys are sorted alphabetically.

use crate::common::bytes;

pub const MAGIC: [u8; 4] = [0x00, 0x50, 0x53, 0x46];
pub const HEADER_LEN: usize = 0x14;
pub const ENTRY_LEN: usize = 0x10;
pub const FORMAT_BINARY: u16 = 0x0004;
pub const FORMAT_TEXT: u16 = 0x0204;
pub const FORMAT_INTEGER: u16 = 0x0404;

const VERSION_AT: usize = 0x04;
const KEY_TABLE_AT: usize = 0x08;
const DATA_TABLE_AT: usize = 0x0C;
const ENTRY_COUNT_AT: usize = 0x10;
const KEY_OFFSET_AT: usize = 0x00;
const FORMAT_AT: usize = 0x02;
const LEN_AT: usize = 0x04;
const MAX_LEN_AT: usize = 0x08;
const DATA_OFFSET_AT: usize = 0x0C;

#[derive(Debug)]
pub enum SfoError {
    Truncated { at: usize },
    BadMagic { actual: [u8; 4] },
    BadHeader { at: usize, detail: &'static str },
    BadKey { at: usize },
    BadText { at: usize },
}

impl std::fmt::Display for SfoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the PARAM.SFO file ends at {at:#x}"),
            Self::BadMagic { actual } => write!(f, "not a PARAM.SFO file: found {actual:02X?}"),
            Self::BadHeader { at, detail } => {
                write!(f, "bad PARAM.SFO header at {at:#x}: {detail}")
            }
            Self::BadKey { at } => write!(f, "the PARAM.SFO key at {at:#x} is not UTF-8"),
            Self::BadText { at } => write!(f, "the PARAM.SFO text at {at:#x} is not UTF-8"),
        }
    }
}

impl std::error::Error for SfoError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value<'a> {
    /// Format 0x0004: raw bytes.
    Binary(&'a [u8]),
    /// Format 0x0204: UTF-8 up to the terminator.
    Text(&'a str),
    /// Format 0x0404: a 32-bit integer.
    Integer(i32),
    /// Any other format, kept raw.
    Unknown { format: u16, data: &'a [u8] },
}

#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    pub key: &'a str,
    pub value: Value<'a>,
    pub len: u32,
    pub max_len: u32,
}

#[derive(Debug)]
pub struct ParamSfo<'a> {
    pub version: u32,
    entries: Vec<Entry<'a>>,
}

impl<'a> ParamSfo<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, SfoError> {
        let magic = src.get(..4).ok_or(SfoError::Truncated { at: 0 })?;
        if magic != &MAGIC[..] {
            return Err(SfoError::BadMagic {
                actual: [magic[0], magic[1], magic[2], magic[3]],
            });
        }
        let version =
            bytes::le32_at(src, VERSION_AT).ok_or(SfoError::Truncated { at: VERSION_AT })?;
        let key_table = bytes::le32_at(src, KEY_TABLE_AT)
            .ok_or(SfoError::Truncated { at: KEY_TABLE_AT })? as usize;
        let data_table = bytes::le32_at(src, DATA_TABLE_AT)
            .ok_or(SfoError::Truncated { at: DATA_TABLE_AT })? as usize;
        let count = bytes::le32_at(src, ENTRY_COUNT_AT)
            .ok_or(SfoError::Truncated { at: ENTRY_COUNT_AT })? as usize;
        let table_len = count.checked_mul(ENTRY_LEN).ok_or(SfoError::BadHeader {
            at: ENTRY_COUNT_AT,
            detail: "entry count overflows",
        })?;
        bytes::slice_at(src, HEADER_LEN, table_len)
            .ok_or(SfoError::Truncated { at: HEADER_LEN })?;
        let mut entries = Vec::with_capacity(count);
        for index in 0..count {
            let at = HEADER_LEN + index * ENTRY_LEN;
            let key_offset =
                usize::from(bytes::le16_at(src, at).ok_or(SfoError::Truncated { at })?);
            let format = bytes::le16_at(src, at + FORMAT_AT)
                .ok_or(SfoError::Truncated { at: at + FORMAT_AT })?;
            let len =
                bytes::le32_at(src, at + LEN_AT).ok_or(SfoError::Truncated { at: at + LEN_AT })?;
            let max_len = bytes::le32_at(src, at + MAX_LEN_AT).ok_or(SfoError::Truncated {
                at: at + MAX_LEN_AT,
            })?;
            let data_offset =
                bytes::le32_at(src, at + DATA_OFFSET_AT).ok_or(SfoError::Truncated {
                    at: at + DATA_OFFSET_AT,
                })? as usize;
            let key_at = key_table
                .checked_add(key_offset)
                .ok_or(SfoError::BadHeader {
                    at: at + KEY_OFFSET_AT,
                    detail: "key offset overflows",
                })?;
            let key = bytes::c_str_at(src, key_at).ok_or(SfoError::Truncated { at: key_at })?;
            let key = std::str::from_utf8(key).map_err(|_| SfoError::BadKey { at: key_at })?;
            let data_at = data_table
                .checked_add(data_offset)
                .ok_or(SfoError::BadHeader {
                    at: at + DATA_OFFSET_AT,
                    detail: "data offset overflows",
                })?;
            let data = bytes::slice_at(src, data_at, len as usize)
                .ok_or(SfoError::Truncated { at: data_at })?;
            let value = match format {
                FORMAT_BINARY => Value::Binary(data),
                FORMAT_TEXT => {
                    let end = data
                        .iter()
                        .position(|&byte| byte == 0)
                        .unwrap_or(data.len());
                    Value::Text(
                        std::str::from_utf8(&data[..end])
                            .map_err(|_| SfoError::BadText { at: data_at })?,
                    )
                }
                FORMAT_INTEGER => Value::Integer(i32::from_le_bytes([
                    *data.first().unwrap_or(&0),
                    *data.get(1).unwrap_or(&0),
                    *data.get(2).unwrap_or(&0),
                    *data.get(3).unwrap_or(&0),
                ])),
                _ => Value::Unknown { format, data },
            };
            entries.push(Entry {
                key,
                value,
                len,
                max_len,
            });
        }
        Ok(Self { version, entries })
    }

    pub fn entries(&self) -> &[Entry<'a>] {
        &self.entries
    }

    pub fn get(&self, key: &str) -> Option<&Entry<'a>> {
        self.entries.iter().find(|entry| entry.key == key)
    }

    pub fn text(&self, key: &str) -> Option<&'a str> {
        match self.get(key)?.value {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn integer(&self, key: &str) -> Option<i32> {
        match self.get(key)?.value {
            Value::Integer(value) => Some(value),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY_TABLE: usize = 0x34;
    const DATA_TABLE: usize = 0x4C;

    fn fixture() -> Vec<u8> {
        let mut out = vec![0_u8; 0x60];
        out[..4].copy_from_slice(&MAGIC);
        out[VERSION_AT..VERSION_AT + 4].copy_from_slice(&0x0101_u32.to_le_bytes());
        out[KEY_TABLE_AT..KEY_TABLE_AT + 4].copy_from_slice(&(KEY_TABLE as u32).to_le_bytes());
        out[DATA_TABLE_AT..DATA_TABLE_AT + 4].copy_from_slice(&(DATA_TABLE as u32).to_le_bytes());
        out[ENTRY_COUNT_AT..ENTRY_COUNT_AT + 4].copy_from_slice(&2_u32.to_le_bytes());
        let parental = "PARENTAL_LEVEL\\0";
        let title = "TITLE\\0";
        out[KEY_TABLE..KEY_TABLE + parental.len()].copy_from_slice(parental.as_bytes());
        out[KEY_TABLE + parental.len()..KEY_TABLE + parental.len() + title.len()]
            .copy_from_slice(title.as_bytes());
        out[DATA_TABLE..DATA_TABLE + 4].copy_from_slice(&3_u32.to_le_bytes());
        out[DATA_TABLE + 4..DATA_TABLE + 9].copy_from_slice(b"Test\\0");

        let first = HEADER_LEN;
        out[first..first + 2].copy_from_slice(&0_u16.to_le_bytes());
        out[first + FORMAT_AT..first + FORMAT_AT + 2]
            .copy_from_slice(&FORMAT_INTEGER.to_le_bytes());
        out[first + LEN_AT..first + LEN_AT + 4].copy_from_slice(&4_u32.to_le_bytes());
        out[first + MAX_LEN_AT..first + MAX_LEN_AT + 4].copy_from_slice(&4_u32.to_le_bytes());
        out[first + DATA_OFFSET_AT..first + DATA_OFFSET_AT + 4]
            .copy_from_slice(&0_u32.to_le_bytes());

        let second = HEADER_LEN + ENTRY_LEN;
        out[second..second + 2].copy_from_slice(&(parental.len() as u16).to_le_bytes());
        out[second + FORMAT_AT..second + FORMAT_AT + 2].copy_from_slice(&FORMAT_TEXT.to_le_bytes());
        out[second + LEN_AT..second + LEN_AT + 4].copy_from_slice(&5_u32.to_le_bytes());
        out[second + MAX_LEN_AT..second + MAX_LEN_AT + 4].copy_from_slice(&8_u32.to_le_bytes());
        out[second + DATA_OFFSET_AT..second + DATA_OFFSET_AT + 4]
            .copy_from_slice(&4_u32.to_le_bytes());
        out
    }

    #[test]
    fn reads_entries() {
        let bytes = fixture();
        let sfo = ParamSfo::parse(&bytes).unwrap();
        assert_eq!(sfo.version, 0x0101);
        assert_eq!(sfo.entries().len(), 2);
        assert_eq!(sfo.get("PARENTAL_LEVEL").unwrap().value, Value::Integer(3));
        assert_eq!(sfo.integer("PARENTAL_LEVEL"), Some(3));
        let title = sfo.get("TITLE").unwrap();
        assert_eq!(title.value, Value::Text("Test"));
        assert_eq!(title.len, 5);
        assert_eq!(title.max_len, 8);
        assert_eq!(sfo.text("TITLE"), Some("Test"));
        assert_eq!(sfo.text("PARENTAL_LEVEL"), None);
        assert!(sfo.get("MISSING").is_none());
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(
            ParamSfo::parse(&[]),
            Err(SfoError::Truncated { .. })
        ));
        assert!(matches!(
            ParamSfo::parse(b"PSF\\0"),
            Err(SfoError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        bytes[ENTRY_COUNT_AT..ENTRY_COUNT_AT + 4].copy_from_slice(&0xFFFF_u32.to_le_bytes());
        assert!(matches!(
            ParamSfo::parse(&bytes),
            Err(SfoError::Truncated { .. })
        ));
        let mut bytes = fixture();
        bytes[KEY_TABLE + 1] = 0xFF;
        assert!(matches!(
            ParamSfo::parse(&bytes),
            Err(SfoError::BadKey { .. })
        ));
    }
}
