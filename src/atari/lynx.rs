//! Atari Lynx cartridge headers: the 64-byte LNX header.
//!
//! Layout from reverseengineering.wiki (LNX header layout, verified against
//! mednafen's `cart.h`): magic `LYNX`, two little-endian u16 bank page sizes
//! (bank size = page size * 256), a version that must be 1, a 32-byte cart
//! name, a 16-byte manufacturer, a rotation byte and five spare bytes.

use crate::common::bytes;

pub const MAGIC: [u8; 4] = *b"LYNX";
pub const HEADER_LEN: usize = 0x40;
pub const VERSION: u16 = 1;

const PAGE_SIZE_BANK0_AT: usize = 0x04;
const PAGE_SIZE_BANK1_AT: usize = 0x06;
const VERSION_AT: usize = 0x08;
const CART_NAME_AT: usize = 0x0A;
const CART_NAME_LEN: usize = 0x20;
const MANUFACTURER_AT: usize = 0x2A;
const MANUFACTURER_LEN: usize = 0x10;
const ROTATION_AT: usize = 0x3A;

#[derive(Debug)]
pub enum LynxError {
    Truncated { at: usize },
    BadMagic { actual: [u8; 4] },
    BadVersion { actual: u16 },
}

impl std::fmt::Display for LynxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the Lynx header ends at {at:#x}"),
            Self::BadMagic { actual } => write!(
                f,
                "not a Lynx cartridge: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::BadVersion { actual } => write!(f, "Lynx header version {actual} is not 1"),
        }
    }
}

impl std::error::Error for LynxError {}

#[derive(Debug, Clone, Copy)]
pub struct Header<'a> {
    pub page_size_bank0: u16,
    pub page_size_bank1: u16,
    pub version: u16,
    pub cart_name: &'a [u8],
    pub manufacturer: &'a [u8],
    /// 0 none, 1 left, 2 right.
    pub rotation: u8,
}

impl<'a> Header<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, LynxError> {
        let magic = src.get(..4).ok_or(LynxError::Truncated { at: 0 })?;
        if magic != &MAGIC[..] {
            return Err(LynxError::BadMagic {
                actual: [magic[0], magic[1], magic[2], magic[3]],
            });
        }
        if src.len() < HEADER_LEN {
            return Err(LynxError::Truncated { at: src.len() });
        }
        let version = bytes::le16_at(src, VERSION_AT).unwrap_or(0);
        if version != VERSION {
            return Err(LynxError::BadVersion { actual: version });
        }
        Ok(Self {
            page_size_bank0: bytes::le16_at(src, PAGE_SIZE_BANK0_AT).unwrap_or(0),
            page_size_bank1: bytes::le16_at(src, PAGE_SIZE_BANK1_AT).unwrap_or(0),
            version,
            cart_name: &src[CART_NAME_AT..CART_NAME_AT + CART_NAME_LEN],
            manufacturer: &src[MANUFACTURER_AT..MANUFACTURER_AT + MANUFACTURER_LEN],
            rotation: src[ROTATION_AT],
        })
    }

    /// The size of bank 0 in bytes.
    pub fn bank0_size(&self) -> usize {
        usize::from(self.page_size_bank0) * 256
    }

    /// The size of bank 1 in bytes.
    pub fn bank1_size(&self) -> usize {
        usize::from(self.page_size_bank1) * 256
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut out = vec![0_u8; HEADER_LEN];
        out[..4].copy_from_slice(&MAGIC);
        out[PAGE_SIZE_BANK0_AT..PAGE_SIZE_BANK0_AT + 2].copy_from_slice(&0x200_u16.to_le_bytes());
        out[PAGE_SIZE_BANK1_AT..PAGE_SIZE_BANK1_AT + 2].copy_from_slice(&0x100_u16.to_le_bytes());
        out[VERSION_AT..VERSION_AT + 2].copy_from_slice(&VERSION.to_le_bytes());
        out[CART_NAME_AT..CART_NAME_AT + 4].copy_from_slice(b"Chip");
        out[MANUFACTURER_AT..MANUFACTURER_AT + 5].copy_from_slice(b"Atari");
        out[ROTATION_AT] = 1;
        out
    }

    #[test]
    fn reads_the_header() {
        let bytes = fixture();
        let header = Header::parse(&bytes).unwrap();
        assert_eq!(header.page_size_bank0, 0x200);
        assert_eq!(header.page_size_bank1, 0x100);
        assert_eq!(header.bank0_size(), 0x20000);
        assert_eq!(header.bank1_size(), 0x10000);
        assert_eq!(header.version, 1);
        assert_eq!(&header.cart_name[..4], b"Chip");
        assert_eq!(&header.manufacturer[..5], b"Atari");
        assert_eq!(header.rotation, 1);
    }

    #[test]
    fn malformed_headers_are_errors() {
        assert!(matches!(
            Header::parse(&[]),
            Err(LynxError::Truncated { .. })
        ));
        assert!(matches!(
            Header::parse(b"NOPE"),
            Err(LynxError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        bytes[VERSION_AT] = 2;
        assert!(matches!(
            Header::parse(&bytes),
            Err(LynxError::BadVersion { .. })
        ));
        let bytes = fixture();
        assert!(matches!(
            Header::parse(&bytes[..HEADER_LEN - 1]),
            Err(LynxError::Truncated { .. })
        ));
    }
}
