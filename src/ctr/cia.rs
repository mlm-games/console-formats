//! The CIA importable archive (3DS): a 0x2020-byte header and the certificate chain, ticket,
//! TMD, content and meta sections, each aligned to 64 bytes.
//!
//! Layout from 3dbrew's CIA page (the file is little-endian): header size at 0, type at 4,
//! version at 6, then the certificate chain, ticket, TMD, meta and content sizes (content is a
//! u64 at 0x18), and the 0x2000-byte content index at 0x20. The sections follow the header in
//! that order.

use crate::common::bytes;

const HEADER_LEN: usize = 0x2020;
const SECTION_ALIGN: usize = 64;

#[derive(Debug)]
pub enum CiaError {
    Truncated { at: usize },
    BadHeader { at: usize, detail: &'static str },
}

impl std::fmt::Display for CiaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the CIA file ends at {at:#x}"),
            Self::BadHeader { at, detail } => write!(f, "bad CIA header at {at:#x}: {detail}"),
        }
    }
}

impl std::error::Error for CiaError {}

#[derive(Debug)]
pub struct Cia<'a> {
    pub kind: u16,
    pub version: u16,
    pub cert_chain: &'a [u8],
    pub ticket: &'a [u8],
    pub tmd: &'a [u8],
    pub content: &'a [u8],
    pub meta: &'a [u8],
    content_index: &'a [u8],
}

fn align(value: usize, to: usize) -> Option<usize> {
    value.checked_add(to - 1).map(|value| value / to * to)
}

impl<'a> Cia<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, CiaError> {
        if src.len() < HEADER_LEN {
            return Err(CiaError::Truncated { at: 0 });
        }
        let header_size = bytes::le32_at(src, 0).ok_or(CiaError::Truncated { at: 0 })? as usize;
        if header_size < HEADER_LEN || header_size > src.len() {
            return Err(CiaError::BadHeader {
                at: 0,
                detail: "header size out of range",
            });
        }
        let kind = bytes::le16_at(src, 4).ok_or(CiaError::Truncated { at: 4 })?;
        let version = bytes::le16_at(src, 6).ok_or(CiaError::Truncated { at: 6 })?;
        let cert_size = bytes::le32_at(src, 8).ok_or(CiaError::Truncated { at: 8 })? as usize;
        let ticket_size = bytes::le32_at(src, 0xC).ok_or(CiaError::Truncated { at: 0xC })? as usize;
        let tmd_size = bytes::le32_at(src, 0x10).ok_or(CiaError::Truncated { at: 0x10 })? as usize;
        let meta_size = bytes::le32_at(src, 0x14).ok_or(CiaError::Truncated { at: 0x14 })? as usize;
        let content_size = bytes::le64_at(src, 0x18).ok_or(CiaError::Truncated { at: 0x18 })?;
        let content_size = usize::try_from(content_size).map_err(|_| CiaError::BadHeader {
            at: 0x18,
            detail: "content size too large",
        })?;
        let content_index = bytes::slice_at(src, 0x20, HEADER_LEN - 0x20)
            .ok_or(CiaError::Truncated { at: 0x20 })?;
        let mut at = header_size;
        let section = |at: usize, size: usize| -> Result<&'a [u8], CiaError> {
            bytes::slice_at(src, at, size).ok_or(CiaError::BadHeader {
                at,
                detail: "section past the end",
            })
        };
        let cert_chain = section(at, cert_size)?;
        at = align(at + cert_size, SECTION_ALIGN).ok_or(CiaError::BadHeader {
            at,
            detail: "section offset overflow",
        })?;
        let ticket = section(at, ticket_size)?;
        at = align(at + ticket_size, SECTION_ALIGN).ok_or(CiaError::BadHeader {
            at,
            detail: "section offset overflow",
        })?;
        let tmd = section(at, tmd_size)?;
        at = align(at + tmd_size, SECTION_ALIGN).ok_or(CiaError::BadHeader {
            at,
            detail: "section offset overflow",
        })?;
        let content = section(at, content_size)?;
        at = align(at + content_size, SECTION_ALIGN).ok_or(CiaError::BadHeader {
            at,
            detail: "section offset overflow",
        })?;
        let meta = section(at, meta_size)?;
        Ok(Self {
            kind,
            version,
            cert_chain,
            ticket,
            tmd,
            content,
            meta,
            content_index,
        })
    }

    /// The 0x2000-byte content index table, one little-endian u16 per content index.
    pub fn content_index(&self) -> &'a [u8] {
        self.content_index
    }

    pub fn content_indices(&self) -> impl Iterator<Item = (usize, u16)> + '_ {
        self.content_index
            .chunks_exact(2)
            .enumerate()
            .map(|(index, entry)| (index, u16::from_le_bytes([entry[0], entry[1]])))
            .filter(|(_, value)| *value != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let cert = [0x11_u8; 0x40];
        let ticket = [0x22_u8; 0x40];
        let tmd = [0x33_u8; 0x40];
        let content = [0x44_u8; 0x200];
        let header = HEADER_LEN;
        let cert_at = header;
        let ticket_at = align(cert_at + cert.len(), SECTION_ALIGN).unwrap();
        let tmd_at = align(ticket_at + ticket.len(), SECTION_ALIGN).unwrap();
        let content_at = align(tmd_at + tmd.len(), SECTION_ALIGN).unwrap();
        let mut out = vec![0_u8; content_at + content.len()];
        out[0..4].copy_from_slice(&(HEADER_LEN as u32).to_le_bytes());
        out[4..6].copy_from_slice(&1_u16.to_le_bytes());
        out[6..8].copy_from_slice(&0_u16.to_le_bytes());
        out[8..12].copy_from_slice(&(cert.len() as u32).to_le_bytes());
        out[0xC..0x10].copy_from_slice(&(ticket.len() as u32).to_le_bytes());
        out[0x10..0x14].copy_from_slice(&(tmd.len() as u32).to_le_bytes());
        out[0x14..0x18].copy_from_slice(&0_u32.to_le_bytes());
        out[0x18..0x20].copy_from_slice(&(content.len() as u64).to_le_bytes());
        out[0x20..0x22].copy_from_slice(&1_u16.to_le_bytes());
        out[cert_at..cert_at + cert.len()].copy_from_slice(&cert);
        out[ticket_at..ticket_at + ticket.len()].copy_from_slice(&ticket);
        out[tmd_at..tmd_at + tmd.len()].copy_from_slice(&tmd);
        out[content_at..content_at + content.len()].copy_from_slice(&content);
        out
    }

    #[test]
    fn reads_sections() {
        let bytes = fixture();
        let cia = Cia::parse(&bytes).unwrap();
        assert_eq!(cia.kind, 1);
        assert_eq!(cia.cert_chain, [0x11; 0x40]);
        assert_eq!(cia.ticket, [0x22; 0x40]);
        assert_eq!(cia.tmd, [0x33; 0x40]);
        assert_eq!(cia.content, [0x44; 0x200]);
        assert!(cia.meta.is_empty());
        assert_eq!(cia.content_indices().collect::<Vec<_>>(), vec![(0, 1)]);
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(
            Cia::parse(&[0; 8]),
            Err(CiaError::Truncated { .. })
        ));
        let mut bytes = fixture();
        bytes[0..4].copy_from_slice(&0_u32.to_le_bytes());
        assert!(matches!(
            Cia::parse(&bytes),
            Err(CiaError::BadHeader { .. })
        ));
        let mut bytes = fixture();
        bytes[0x18..0x20].copy_from_slice(&0xFFFF_u64.to_le_bytes());
        assert!(matches!(
            Cia::parse(&bytes),
            Err(CiaError::BadHeader { .. })
        ));
    }
}
