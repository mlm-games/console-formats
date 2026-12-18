//! The ExeFS executable filesystem (3DS CXI): a 0x200-byte header of up to ten file records
//! and their hashes, then the file data.
//!
//! Layout from 3dbrew's ExeFS page: ten 16-byte records at 0 (name, offset, size), 0x20
//! reserved, then ten SHA-256 hashes at 0xC0 stored in reverse order. Offsets are relative to
//! the end of the header, and unused records are all zero.

use crate::common::bytes;

const HEADER_LEN: usize = 0x200;
const ENTRY_COUNT: usize = 10;
const ENTRY_LEN: usize = 0x10;
const HASHES_AT: usize = 0xC0;
const HASH_LEN: usize = 0x20;
const NAME_LEN: usize = 8;

#[derive(Debug)]
pub enum ExefsError {
    Truncated { at: usize },
    BadEntry { index: usize, detail: &'static str },
    BadName { index: usize },
}

impl std::fmt::Display for ExefsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the ExeFS ends at {at:#x}"),
            Self::BadEntry { index, detail } => write!(f, "bad ExeFS entry {index}: {detail}"),
            Self::BadName { index } => write!(f, "ExeFS entry {index} has a non utf-8 name"),
        }
    }
}

impl std::error::Error for ExefsError {}

#[derive(Debug)]
pub struct ExefsEntry<'a> {
    pub name: &'a str,
    pub offset: u32,
    pub size: u32,
    pub hash: [u8; HASH_LEN],
    data: &'a [u8],
}

impl<'a> ExefsEntry<'a> {
    pub fn data(&self) -> &'a [u8] {
        self.data
    }
}

#[derive(Debug)]
pub struct Exefs<'a> {
    entries: Vec<ExefsEntry<'a>>,
    src: &'a [u8],
}

impl<'a> Exefs<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, ExefsError> {
        if src.len() < HEADER_LEN {
            return Err(ExefsError::Truncated { at: 0 });
        }
        let mut entries = Vec::new();
        for index in 0..ENTRY_COUNT {
            let at = index * ENTRY_LEN;
            let name_bytes =
                bytes::slice_at(src, at, NAME_LEN).ok_or(ExefsError::Truncated { at })?;
            if name_bytes.iter().all(|&byte| byte == 0) {
                continue;
            }
            let end = name_bytes
                .iter()
                .position(|&byte| byte == 0)
                .unwrap_or(NAME_LEN);
            let name = std::str::from_utf8(&name_bytes[..end])
                .map_err(|_| ExefsError::BadName { index })?;
            let offset = bytes::be32_at(src, at + 8).ok_or(ExefsError::Truncated { at: at + 8 })?;
            let size = bytes::be32_at(src, at + 12).ok_or(ExefsError::Truncated { at: at + 12 })?;
            let start = HEADER_LEN
                .checked_add(offset as usize)
                .ok_or(ExefsError::BadEntry {
                    index,
                    detail: "file offset overflow",
                })?;
            let data = bytes::slice_at(src, start, size as usize).ok_or(ExefsError::BadEntry {
                index,
                detail: "file data past the end",
            })?;
            let hash_at = HASHES_AT + (ENTRY_COUNT - 1 - index) * HASH_LEN;
            let mut hash = [0_u8; HASH_LEN];
            hash.copy_from_slice(
                bytes::slice_at(src, hash_at, HASH_LEN)
                    .ok_or(ExefsError::Truncated { at: hash_at })?,
            );
            entries.push(ExefsEntry {
                name,
                offset,
                size,
                hash,
                data,
            });
        }
        Ok(Self { entries, src })
    }

    pub fn src(&self) -> &'a [u8] {
        self.src
    }

    pub fn entries(&self) -> impl Iterator<Item = &ExefsEntry<'a>> + '_ {
        self.entries.iter()
    }

    pub fn file(&self, name: &str) -> Option<&'a [u8]> {
        self.entries
            .iter()
            .find(|entry| entry.name == name)
            .map(|entry| entry.data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let data = b"code bytes";
        let mut out = vec![0_u8; HEADER_LEN];
        out[0..8].copy_from_slice(b".code\0\0\0");
        out[8..12].copy_from_slice(&0_u32.to_be_bytes());
        out[12..16].copy_from_slice(&(data.len() as u32).to_be_bytes());
        let hash_at = HASHES_AT + (ENTRY_COUNT - 1) * HASH_LEN;
        out[hash_at] = 0xAB;
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn reads_files() {
        let bytes = fixture();
        let exefs = Exefs::parse(&bytes).unwrap();
        assert_eq!(exefs.entries().count(), 1);
        let entry = exefs.entries().next().unwrap();
        assert_eq!(entry.name, ".code");
        assert_eq!(entry.data(), b"code bytes");
        assert_eq!(entry.hash[0], 0xAB);
        assert_eq!(exefs.file(".code"), Some(&b"code bytes"[..]));
        assert_eq!(exefs.file("icon"), None);
    }

    #[test]
    fn malformed_exefs_are_errors() {
        assert!(matches!(
            Exefs::parse(&[0; 8]),
            Err(ExefsError::Truncated { .. })
        ));
        let mut bytes = fixture();
        bytes[12..16].copy_from_slice(&0xFFFF_u32.to_be_bytes());
        assert!(matches!(
            Exefs::parse(&bytes),
            Err(ExefsError::BadEntry { .. })
        ));
        let mut bytes = fixture();
        bytes[0] = 0xFF;
        assert!(matches!(
            Exefs::parse(&bytes),
            Err(ExefsError::BadName { .. })
        ));
    }
}
