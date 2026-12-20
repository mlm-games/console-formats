//! MSX cartridge ROM headers.
//!
//! Layout from the MSX Technical Data Book as documented by sedoc (MSX ROM):
//! a header at the start of a slot page, 0x4000 or 0x8000, beginning with the
//! `AB` signature, then little-endian words for the INIT, STATEMENT, DEVICE
//! and TEXT routines (0 means absent), and six reserved bytes.

use crate::common::bytes;

pub const MAGIC: [u8; 2] = *b"AB";
pub const HEADER_AT: [usize; 2] = [0x4000, 0x8000];
pub const HEADER_LEN: usize = 0x10;

const INIT_AT: usize = 0x02;
const STATEMENT_AT: usize = 0x04;
const DEVICE_AT: usize = 0x06;
const TEXT_AT: usize = 0x08;

#[derive(Debug)]
pub enum MsxError {
    Truncated { at: usize },
    NoHeader,
}

impl std::fmt::Display for MsxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the MSX ROM ends at {at:#x}"),
            Self::NoHeader => write!(f, "the MSX ROM has no AB header at 0x4000 or 0x8000"),
        }
    }
}

impl std::error::Error for MsxError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Where the header was found, 0x4000 or 0x8000.
    pub at: usize,
    pub init: u16,
    pub statement: u16,
    pub device: u16,
    pub text: u16,
}

impl Header {
    pub fn parse(src: &[u8]) -> Result<Self, MsxError> {
        for at in HEADER_AT {
            if src.get(at..at + MAGIC.len()) != Some(&MAGIC[..]) {
                continue;
            }
            let header = src
                .get(at..at + HEADER_LEN)
                .ok_or(MsxError::Truncated { at })?;
            return Ok(Self {
                at,
                init: bytes::le16_at(header, INIT_AT).unwrap_or(0),
                statement: bytes::le16_at(header, STATEMENT_AT).unwrap_or(0),
                device: bytes::le16_at(header, DEVICE_AT).unwrap_or(0),
                text: bytes::le16_at(header, TEXT_AT).unwrap_or(0),
            });
        }
        Err(MsxError::NoHeader)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rom(header_at: usize) -> Vec<u8> {
        let mut out = vec![0_u8; 0x10000];
        out[header_at..header_at + 2].copy_from_slice(&MAGIC);
        out[header_at + INIT_AT..header_at + INIT_AT + 2]
            .copy_from_slice(&0x4010_u16.to_le_bytes());
        out[header_at + STATEMENT_AT..header_at + STATEMENT_AT + 2]
            .copy_from_slice(&0x4020_u16.to_le_bytes());
        out[header_at + DEVICE_AT..header_at + DEVICE_AT + 2]
            .copy_from_slice(&0x4030_u16.to_le_bytes());
        out[header_at + TEXT_AT..header_at + TEXT_AT + 2]
            .copy_from_slice(&0x8000_u16.to_le_bytes());
        out
    }

    #[test]
    fn reads_both_header_pages() {
        let header = Header::parse(&rom(0x4000)).unwrap();
        assert_eq!(header.at, 0x4000);
        assert_eq!(header.init, 0x4010);
        assert_eq!(header.statement, 0x4020);
        assert_eq!(header.device, 0x4030);
        assert_eq!(header.text, 0x8000);
        assert_eq!(Header::parse(&rom(0x8000)).unwrap().at, 0x8000);
    }

    #[test]
    fn prefers_the_first_page() {
        let mut bytes = rom(0x8000);
        bytes[0x4000..0x4002].copy_from_slice(&MAGIC);
        assert_eq!(Header::parse(&bytes).unwrap().at, 0x4000);
    }

    #[test]
    fn malformed_roms_are_errors() {
        assert!(matches!(Header::parse(&[]), Err(MsxError::NoHeader)));
        assert!(matches!(
            Header::parse(&[0; 0x100]),
            Err(MsxError::NoHeader)
        ));
        let mut short = vec![0_u8; 0x4002];
        short[0x4000..0x4002].copy_from_slice(&MAGIC);
        assert!(matches!(
            Header::parse(&short),
            Err(MsxError::Truncated { .. })
        ));
    }
}
