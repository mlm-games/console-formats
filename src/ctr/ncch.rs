//! The NCCH content container (3DS CXI/CFA): an RSA-2048 signature, then a 0x200-byte header
//! with the content regions.
//!
//! Layout from 3dbrew's NCCH page: magic at 0x100, content size in media units at 0x104,
//! partition id 0x108, maker code 0x110, version 0x112, program id 0x118, product code 0x150,
//! extended header size 0x180, flags 0x188, then the plain/logo/ExeFS/RomFS region offsets and
//! sizes from 0x190. One media unit is 0x200 bytes. The regions are AES-CTR encrypted unless
//! the NoCrypto flag is set; this reader exposes them as stored.

use crate::common::bytes;

pub const MEDIA_UNIT: usize = 0x200;

const MAGIC: [u8; 4] = *b"NCCH";
const HEADER_LEN: usize = 0x200;
const PRODUCT_CODE_AT: usize = 0x150;
const PRODUCT_CODE_LEN: usize = 0x10;

#[derive(Debug)]
pub enum NcchError {
    BadMagic { actual: [u8; 4] },
    Truncated { at: usize },
    BadHeader { at: usize, detail: &'static str },
    BadProductCode,
}

impl std::fmt::Display for NcchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(
                f,
                "not an NCCH container: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::Truncated { at } => write!(f, "the NCCH container ends at {at:#x}"),
            Self::BadHeader { at, detail } => write!(f, "bad NCCH header at {at:#x}: {detail}"),
            Self::BadProductCode => write!(f, "the NCCH product code is not utf-8"),
        }
    }
}

impl std::error::Error for NcchError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    /// In media units.
    pub offset: u32,
    /// In media units.
    pub size: u32,
}

impl Region {
    pub const EMPTY: Region = Region { offset: 0, size: 0 };

    pub fn byte_range(&self) -> Option<(usize, usize)> {
        let start = (self.offset as usize).checked_mul(MEDIA_UNIT)?;
        let len = (self.size as usize).checked_mul(MEDIA_UNIT)?;
        Some((start, start.checked_add(len)?))
    }
}

#[derive(Debug)]
pub struct Ncch<'a> {
    pub content_size: u32,
    pub partition_id: u64,
    pub maker_code: u16,
    pub version: u16,
    pub program_id: u64,
    pub product_code: &'a str,
    pub exheader_size: u32,
    pub flags: [u8; 8],
    pub plain: Region,
    pub logo: Region,
    pub exefs: Region,
    pub exefs_hash_size: u32,
    pub romfs: Region,
    pub romfs_hash_size: u32,
    src: &'a [u8],
}

impl<'a> Ncch<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, NcchError> {
        if src.len() < HEADER_LEN {
            return Err(NcchError::Truncated { at: 0 });
        }
        let magic = [src[0x100], src[0x101], src[0x102], src[0x103]];
        if magic != MAGIC {
            return Err(NcchError::BadMagic { actual: magic });
        }
        let content_size = bytes::be32_at(src, 0x104).ok_or(NcchError::Truncated { at: 0x104 })?;
        let partition_id = bytes::be64_at(src, 0x108).ok_or(NcchError::Truncated { at: 0x108 })?;
        let maker_code = bytes::be16_at(src, 0x110).ok_or(NcchError::Truncated { at: 0x110 })?;
        let version = bytes::be16_at(src, 0x112).ok_or(NcchError::Truncated { at: 0x112 })?;
        let program_id = bytes::be64_at(src, 0x118).ok_or(NcchError::Truncated { at: 0x118 })?;
        let product_bytes = bytes::slice_at(src, PRODUCT_CODE_AT, PRODUCT_CODE_LEN).ok_or(
            NcchError::Truncated {
                at: PRODUCT_CODE_AT,
            },
        )?;
        let end = product_bytes
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(product_bytes.len());
        let product_code =
            std::str::from_utf8(&product_bytes[..end]).map_err(|_| NcchError::BadProductCode)?;
        let exheader_size = bytes::be32_at(src, 0x180).ok_or(NcchError::Truncated { at: 0x180 })?;
        let mut flags = [0_u8; 8];
        flags.copy_from_slice(
            bytes::slice_at(src, 0x188, 8).ok_or(NcchError::Truncated { at: 0x188 })?,
        );
        let region = |at: usize| -> Result<Region, NcchError> {
            Ok(Region {
                offset: bytes::be32_at(src, at).ok_or(NcchError::Truncated { at })?,
                size: bytes::be32_at(src, at + 4).ok_or(NcchError::Truncated { at: at + 4 })?,
            })
        };
        let plain = region(0x190)?;
        let logo = region(0x198)?;
        let exefs = region(0x1A0)?;
        let exefs_hash_size =
            bytes::be32_at(src, 0x1A8).ok_or(NcchError::Truncated { at: 0x1A8 })?;
        let romfs = region(0x1B0)?;
        let romfs_hash_size =
            bytes::be32_at(src, 0x1B8).ok_or(NcchError::Truncated { at: 0x1B8 })?;
        Ok(Self {
            content_size,
            partition_id,
            maker_code,
            version,
            program_id,
            product_code,
            exheader_size,
            flags,
            plain,
            logo,
            exefs,
            exefs_hash_size,
            romfs,
            romfs_hash_size,
            src,
        })
    }

    pub fn src(&self) -> &'a [u8] {
        self.src
    }

    /// Extended header bytes, right after the 0x200-byte header.
    pub fn exheader(&self) -> Option<&'a [u8]> {
        self.src
            .get(HEADER_LEN..HEADER_LEN + self.exheader_size as usize)
    }

    pub fn region(&self, region: Region) -> Option<&'a [u8]> {
        let (start, end) = region.byte_range()?;
        self.src.get(start..end)
    }

    pub fn plain_region(&self) -> Option<&'a [u8]> {
        self.region(self.plain)
    }

    pub fn exefs_data(&self) -> Option<&'a [u8]> {
        self.region(self.exefs)
    }

    pub fn romfs_data(&self) -> Option<&'a [u8]> {
        self.region(self.romfs)
    }

    /// NoCrypto, ncchflag\[7\] bit 2.
    pub fn no_crypto(&self) -> bool {
        self.flags[7] & 0x04 != 0
    }

    /// Content type, ncchflag\[5\] bits 2-7.
    pub fn content_type(&self) -> u8 {
        self.flags[5] >> 2
    }

    /// Content form type, ncchflag\[5\] bits 0-1.
    pub fn form_type(&self) -> u8 {
        self.flags[5] & 0x3
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn fixture() -> Vec<u8> {
        let exheader_size = 0x400_usize;
        let exefs = Region { offset: 3, size: 2 };
        let romfs = Region { offset: 5, size: 2 };
        let total = 7 * MEDIA_UNIT;
        let mut out = vec![0_u8; total];
        out[0x100..0x104].copy_from_slice(&MAGIC);
        out[0x104..0x108].copy_from_slice(&(total as u32 / MEDIA_UNIT as u32).to_be_bytes());
        out[0x108..0x110].copy_from_slice(&0x0004_0000_0000_0102_u64.to_be_bytes());
        out[0x110..0x112].copy_from_slice(&0x3436_u16.to_be_bytes());
        out[0x112..0x114].copy_from_slice(&2_u16.to_be_bytes());
        out[0x118..0x120].copy_from_slice(&0x0004_0000_0000_0102_u64.to_be_bytes());
        out[0x150..0x15A].copy_from_slice(b"CTR-P-TEST");
        out[0x180..0x184].copy_from_slice(&(exheader_size as u32).to_be_bytes());
        out[0x188 + 5] = 0b0000_1101;
        out[0x188 + 7] = 0x04;
        out[0x1A0..0x1A4].copy_from_slice(&exefs.offset.to_be_bytes());
        out[0x1A4..0x1A8].copy_from_slice(&exefs.size.to_be_bytes());
        out[0x1B0..0x1B4].copy_from_slice(&romfs.offset.to_be_bytes());
        out[0x1B4..0x1B8].copy_from_slice(&romfs.size.to_be_bytes());
        out[0x200..0x204].copy_from_slice(b"EXHD");
        out[exefs.byte_range().unwrap().0] = 0xEE;
        out[romfs.byte_range().unwrap().0] = 0xF0;
        out
    }

    #[test]
    fn reads_the_header() {
        let bytes = fixture();
        let ncch = Ncch::parse(&bytes).unwrap();
        assert_eq!(ncch.partition_id, 0x0004_0000_0000_0102);
        assert_eq!(ncch.maker_code, 0x3436);
        assert_eq!(ncch.version, 2);
        assert_eq!(ncch.product_code, "CTR-P-TEST");
        assert_eq!(ncch.exheader_size, 0x400);
        assert_eq!(&ncch.exheader().unwrap()[..4], b"EXHD");
        assert!(ncch.no_crypto());
        assert_eq!(ncch.form_type(), 1);
        assert_eq!(ncch.content_type(), 3);
        assert_eq!(ncch.exefs_data().unwrap()[0], 0xEE);
        assert_eq!(ncch.romfs_data().unwrap().len(), 2 * MEDIA_UNIT);
    }

    #[test]
    fn malformed_containers_are_errors() {
        assert!(matches!(
            Ncch::parse(&[0; 8]),
            Err(NcchError::Truncated { .. })
        ));
        let mut bytes = fixture();
        bytes[0x100] = 0;
        assert!(matches!(
            Ncch::parse(&bytes),
            Err(NcchError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        bytes[0x150] = 0xFF;
        assert!(matches!(
            Ncch::parse(&bytes),
            Err(NcchError::BadProductCode)
        ));
    }
}
