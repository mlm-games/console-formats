//! Intellivision Intellicart ROM images (.rom, .itv).
//!
//! Layout from jzIntv's `icartrom.c` as documented by fileformats.org: a
//! 3-byte header (0xA8 for the Intellicart, or 0x41/0x61 for the Cuttle Cart
//! 3, the segment count and its complement), then segments of whole 256-word
//! pages (first page, last page, the big-endian words, and a CRC-16), then a
//! 16-byte attribute table, a 32-byte fine-address table, the table CRC-16 and
//! optional metadata tags.
//!
//! The flat .int/.bin images have no header: each 10-bit ROM word is stored
//! as a big-endian 16-bit value, with the memory map in a side .cfg.

use crate::common::bytes;

pub const ICART_MAGIC: u8 = 0xA8;
pub const CUTTLE_CART3_MAGIC: u8 = 0x41;
pub const ADVANCED_CUTTLE_CART3_MAGIC: u8 = 0x61;
pub const PAGE_LEN: usize = 512;
pub const ATTRIBUTE_TABLE_LEN: usize = 16;
pub const FINE_ADDRESS_TABLE_LEN: usize = 32;
pub const TABLES_LEN: usize = ATTRIBUTE_TABLE_LEN + FINE_ADDRESS_TABLE_LEN;

const HEADER_LEN: usize = 3;
const SEGMENT_HEADER_LEN: usize = 2;
const CRC_LEN: usize = 2;
const CRC_POLYNOMIAL: u16 = 0x1021;
const CRC_START: u16 = 0xFFFF;

#[derive(Debug)]
pub enum IcartError {
    Truncated {
        at: usize,
    },
    BadMagic {
        actual: u8,
    },
    BadSegmentCount {
        actual: u8,
        complement: u8,
    },
    BadSegmentRange {
        first: u8,
        last: u8,
    },
    BadChecksum {
        at: usize,
        stored: u16,
        computed: u16,
    },
}

impl std::fmt::Display for IcartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the Intellicart image ends at {at:#x}"),
            Self::BadMagic { actual } => write!(f, "not an Intellicart image: found {actual:#04x}"),
            Self::BadSegmentCount { actual, complement } => write!(
                f,
                "the segment count {actual} does not complement {complement}"
            ),
            Self::BadSegmentRange { first, last } => {
                write!(f, "the segment pages {first}..{last} are reversed")
            }
            Self::BadChecksum {
                at,
                stored,
                computed,
            } => write!(
                f,
                "the checksum at {at:#x} is {stored:#06x}, not {computed:#06x}"
            ),
        }
    }
}

impl std::error::Error for IcartError {}

/// The Intellicart CRC-16: polynomial 0x1021, start 0xFFFF, no reflection.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc = CRC_START;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ CRC_POLYNOMIAL
            } else {
                crc << 1
            };
        }
    }
    crc
}

#[derive(Debug, Clone, Copy)]
pub struct Segment<'a> {
    pub first_page: u8,
    pub last_page: u8,
    /// The words, big-endian, a decle in the low ten bits of each.
    pub data: &'a [u8],
    pub crc: u16,
}

#[derive(Debug)]
pub struct Image<'a> {
    pub header: u8,
    pub segments: Vec<Segment<'a>>,
    pub attributes: [u8; ATTRIBUTE_TABLE_LEN],
    pub fine_addresses: [u8; FINE_ADDRESS_TABLE_LEN],
    pub table_crc: u16,
    pub tags: &'a [u8],
}

impl<'a> Image<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, IcartError> {
        let header = *src.first().ok_or(IcartError::Truncated { at: 0 })?;
        if header != ICART_MAGIC && (header & !0x20) != CUTTLE_CART3_MAGIC {
            return Err(IcartError::BadMagic { actual: header });
        }
        let count = *src.get(1).ok_or(IcartError::Truncated { at: 1 })?;
        let complement = *src.get(2).ok_or(IcartError::Truncated { at: 2 })?;
        if count ^ 0xFF != complement {
            return Err(IcartError::BadSegmentCount {
                actual: count,
                complement,
            });
        }
        let mut at = HEADER_LEN;
        let mut segments = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let first_page = *src.get(at).ok_or(IcartError::Truncated { at })?;
            let last_page = *src
                .get(at + 1)
                .ok_or(IcartError::Truncated { at: at + 1 })?;
            if last_page < first_page {
                return Err(IcartError::BadSegmentRange {
                    first: first_page,
                    last: last_page,
                });
            }
            let pages = usize::from(last_page - first_page) + 1;
            let data_at = at + SEGMENT_HEADER_LEN;
            let data = bytes::slice_at(src, data_at, pages * PAGE_LEN)
                .ok_or(IcartError::Truncated { at: data_at })?;
            let crc_at = data_at + data.len();
            let stored = bytes::be16_at(src, crc_at).ok_or(IcartError::Truncated { at: crc_at })?;
            let computed = crc16(&src[at..crc_at]);
            if stored != computed {
                return Err(IcartError::BadChecksum {
                    at: crc_at,
                    stored,
                    computed,
                });
            }
            segments.push(Segment {
                first_page,
                last_page,
                data,
                crc: stored,
            });
            at = crc_at + CRC_LEN;
        }
        let tables = bytes::slice_at(src, at, TABLES_LEN).ok_or(IcartError::Truncated { at })?;
        let mut attributes = [0_u8; ATTRIBUTE_TABLE_LEN];
        attributes.copy_from_slice(&tables[..ATTRIBUTE_TABLE_LEN]);
        let mut fine_addresses = [0_u8; FINE_ADDRESS_TABLE_LEN];
        fine_addresses.copy_from_slice(&tables[ATTRIBUTE_TABLE_LEN..]);
        let table_crc_at = at + TABLES_LEN;
        let table_crc =
            bytes::be16_at(src, table_crc_at).ok_or(IcartError::Truncated { at: table_crc_at })?;
        let computed = crc16(tables);
        if table_crc != computed {
            return Err(IcartError::BadChecksum {
                at: table_crc_at,
                stored: table_crc,
                computed,
            });
        }
        let tags = src
            .get(table_crc_at + CRC_LEN..)
            .ok_or(IcartError::Truncated {
                at: table_crc_at + CRC_LEN,
            })?;
        Ok(Self {
            header,
            segments,
            attributes,
            fine_addresses,
            table_crc,
            tags,
        })
    }

    pub fn is_cuttle_cart3(&self) -> bool {
        (self.header & !0x20) == CUTTLE_CART3_MAGIC
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut out = vec![ICART_MAGIC, 1, 0xFE];
        let mut segment = vec![0x50, 0x50];
        segment.extend((0..PAGE_LEN).map(|index| (index % 251) as u8));
        let crc = crc16(&segment);
        out.extend(segment);
        out.extend(crc.to_be_bytes());
        let tables = [0x11_u8; TABLES_LEN];
        out.extend(tables);
        out.extend(crc16(&tables).to_be_bytes());
        out.extend(b"TAG");
        out
    }

    #[test]
    fn crc_matches_the_reference_check_value() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
        assert_eq!(crc16(&[]), 0xFFFF);
    }

    #[test]
    fn reads_the_image() {
        let bytes = fixture();
        let image = Image::parse(&bytes).unwrap();
        assert_eq!(image.header, ICART_MAGIC);
        assert!(!image.is_cuttle_cart3());
        assert_eq!(image.segments.len(), 1);
        assert_eq!(
            (image.segments[0].first_page, image.segments[0].last_page),
            (0x50, 0x50)
        );
        assert_eq!(image.segments[0].data.len(), PAGE_LEN);
        assert_eq!(image.segments[0].crc, crc16(&bytes[3..3 + 2 + PAGE_LEN]));
        assert_eq!(image.attributes, [0x11; ATTRIBUTE_TABLE_LEN]);
        assert_eq!(image.fine_addresses, [0x11; FINE_ADDRESS_TABLE_LEN]);
        assert_eq!(image.table_crc, crc16(&[0x11; TABLES_LEN]));
        assert_eq!(image.tags, b"TAG");
    }

    #[test]
    fn recognizes_cuttle_carts() {
        let mut bytes = fixture();
        bytes[0] = ADVANCED_CUTTLE_CART3_MAGIC;
        assert!(Image::parse(&bytes).unwrap().is_cuttle_cart3());
    }

    #[test]
    fn malformed_images_are_errors() {
        assert!(matches!(
            Image::parse(&[]),
            Err(IcartError::Truncated { .. })
        ));
        assert!(matches!(
            Image::parse(b"NOPE"),
            Err(IcartError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        bytes[2] = 0;
        assert!(matches!(
            Image::parse(&bytes),
            Err(IcartError::BadSegmentCount { .. })
        ));
        let mut bytes = fixture();
        bytes[3] = 0x60;
        assert!(matches!(
            Image::parse(&bytes),
            Err(IcartError::BadSegmentRange { .. })
        ));
        let mut bytes = fixture();
        bytes[4] ^= 0xFF;
        assert!(matches!(
            Image::parse(&bytes),
            Err(IcartError::BadChecksum { .. })
        ));
        let bytes = fixture();
        assert!(matches!(
            Image::parse(&bytes[..bytes.len() - 10]),
            Err(IcartError::Truncated { .. })
        ));
    }
}
