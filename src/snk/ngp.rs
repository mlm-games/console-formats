//! Neo Geo Pocket / Pocket Color ROM headers (.ngp, .ngc).
//!
//! Layout from reverseengineering.wiki (Neo Geo Pocket ROM image, from Beetle
//! NGP's `RomHeader`): a 28-byte SNK licence string, the u32 start address,
//! the u16 catalogue and u8 sub-catalogue numbers, a mode byte (0x00
//! monochrome, 0x10 colour), a 12-byte game name and 16 reserved bytes. The
//! licence strings are the documented ones but are not enforced, since the
//! reference emulator never compares them.

use crate::common::bytes;

pub const HEADER_LEN: usize = 0x40;
pub const LICENCE_LEN: usize = 0x1C;
pub const MODE_MONOCHROME: u8 = 0x00;
pub const MODE_COLOUR: u8 = 0x10;

const START_ADDRESS_AT: usize = 0x1C;
const CATALOGUE_AT: usize = 0x20;
const NAME_AT: usize = 0x24;
const NAME_LEN: usize = 12;

const LICENCES: [&[u8]; 2] = [
    b"COPYRIGHT BY SNK CORPORATION",
    b" LICENSED BY SNK CORPORATION",
];

#[derive(Debug)]
pub enum NgpError {
    Truncated { at: usize },
}

impl std::fmt::Display for NgpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the Neo Geo Pocket header ends at {at:#x}"),
        }
    }
}

impl std::error::Error for NgpError {}

#[derive(Debug, Clone, Copy)]
pub struct Header<'a> {
    pub licence: &'a [u8],
    pub start_address: u32,
    pub catalogue: u16,
    pub sub_catalogue: u8,
    pub mode: u8,
    pub name: &'a [u8],
}

impl<'a> Header<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, NgpError> {
        let header = src
            .get(..HEADER_LEN)
            .ok_or(NgpError::Truncated { at: src.len() })?;
        Ok(Self {
            licence: &header[..LICENCE_LEN],
            start_address: bytes::le32_at(header, START_ADDRESS_AT).unwrap_or(0),
            catalogue: bytes::le16_at(header, CATALOGUE_AT).unwrap_or(0),
            sub_catalogue: header[CATALOGUE_AT + 2],
            mode: header[CATALOGUE_AT + 3],
            name: &header[NAME_AT..NAME_AT + NAME_LEN],
        })
    }

    pub fn is_colour(&self) -> bool {
        self.mode == MODE_COLOUR
    }

    /// Whether the licence field is one of the two documented SNK strings.
    pub fn is_licensed(&self) -> bool {
        LICENCES.contains(&self.licence)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut out = vec![0_u8; HEADER_LEN];
        out[..LICENCES[0].len()].copy_from_slice(LICENCES[0]);
        out[START_ADDRESS_AT..START_ADDRESS_AT + 4].copy_from_slice(&0x0020_0000_u32.to_le_bytes());
        out[CATALOGUE_AT..CATALOGUE_AT + 2].copy_from_slice(&51_u16.to_le_bytes());
        out[CATALOGUE_AT + 2] = 33;
        out[CATALOGUE_AT + 3] = MODE_COLOUR;
        out[NAME_AT..NAME_AT + 4].copy_from_slice(b"Game");
        out
    }

    #[test]
    fn reads_the_header() {
        let bytes = fixture();
        let header = Header::parse(&bytes).unwrap();
        assert!(header.is_licensed());
        assert_eq!(header.start_address, 0x0020_0000);
        assert_eq!(header.catalogue, 51);
        assert_eq!(header.sub_catalogue, 33);
        assert!(header.is_colour());
        assert_eq!(&header.name[..4], b"Game");
    }

    #[test]
    fn short_headers_are_errors() {
        assert!(matches!(
            Header::parse(&[]),
            Err(NgpError::Truncated { .. })
        ));
        let bytes = fixture();
        assert!(matches!(
            Header::parse(&bytes[..HEADER_LEN - 1]),
            Err(NgpError::Truncated { .. })
        ));
    }
}
