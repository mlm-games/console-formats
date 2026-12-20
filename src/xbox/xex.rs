//! Xbox 360 executables (XEX2): the header, optional header table, security
//! info and page descriptors.
//!
//! Layout from the Free60 wiki (XEX): a 24-byte big-endian header with the
//! `XEX2` magic, module flags, PE data offset, reserved word, security info
//! offset and optional header count; then 8-byte optional header entries (ID
//! and value or data offset); then, at the security info offset, the header and
//! image sizes, RSA signature, load address, media ID, AES key, region, image
//! data count and 24-byte page descriptors.

use crate::common::bytes;

pub const MAGIC: [u8; 4] = *b"XEX2";
pub const HEADER_LEN: usize = 0x18;
pub const OPTIONAL_HEADER_LEN: usize = 0x08;

pub const FLAG_TITLE_MODULE: u32 = 1 << 0;
pub const FLAG_EXPORTS_TO_TITLE: u32 = 1 << 1;
pub const FLAG_SYSTEM_DEBUGGER: u32 = 1 << 2;
pub const FLAG_DLL_MODULE: u32 = 1 << 3;
pub const FLAG_MODULE_PATCH: u32 = 1 << 4;
pub const FLAG_PATCH_FULL: u32 = 1 << 5;
pub const FLAG_PATCH_DELTA: u32 = 1 << 6;
pub const FLAG_USER_MODE: u32 = 1 << 7;

pub const HEADER_RESOURCE_INFO: u32 = 0x0002_FF;
pub const HEADER_BASE_FILE_FORMAT: u32 = 0x0003_FF;
pub const HEADER_BASE_REFERENCE: u32 = 0x0004_05;
pub const HEADER_DELTA_PATCH_DESCRIPTOR: u32 = 0x0005_FF;
pub const HEADER_BOUNDING_PATH: u32 = 0x0080_FF;
pub const HEADER_DEVICE_ID: u32 = 0x0081_05;
pub const HEADER_ORIGINAL_BASE_ADDRESS: u32 = 0x0100_01;
pub const HEADER_ENTRY_POINT: u32 = 0x0101_00;
pub const HEADER_IMAGE_BASE_ADDRESS: u32 = 0x0102_01;
pub const HEADER_IMPORT_LIBRARIES: u32 = 0x0103_FF;
pub const HEADER_CHECKSUM_TIMESTAMP: u32 = 0x0180_02;
pub const HEADER_ORIGINAL_PE_NAME: u32 = 0x0183_FF;
pub const HEADER_STATIC_LIBRARIES: u32 = 0x0200_FF;
pub const HEADER_TLS_INFO: u32 = 0x0201_04;
pub const HEADER_DEFAULT_STACK_SIZE: u32 = 0x0202_00;
pub const HEADER_FILESYSTEM_CACHE_SIZE: u32 = 0x0203_01;
pub const HEADER_DEFAULT_HEAP_SIZE: u32 = 0x0204_01;
pub const HEADER_PAGE_HEAP_SIZE_FLAGS: u32 = 0x0280_02;
pub const HEADER_SYSTEM_FLAGS: u32 = 0x0300_00;
pub const HEADER_EXECUTION_ID: u32 = 0x0400_06;
pub const HEADER_SERVICE_ID_LIST: u32 = 0x0401_FF;
pub const HEADER_TITLE_WORKSPACE_SIZE: u32 = 0x0402_01;
pub const HEADER_GAME_RATINGS: u32 = 0x0403_10;
pub const HEADER_LAN_KEY: u32 = 0x0404_04;
pub const HEADER_XBOX360_LOGO: u32 = 0x0405_FF;
pub const HEADER_MULTIDISC_MEDIA_IDS: u32 = 0x0406_FF;
pub const HEADER_ALTERNATE_TITLE_IDS: u32 = 0x0407_FF;
pub const HEADER_ADDITIONAL_TITLE_MEMORY: u32 = 0x0408_01;
pub const HEADER_EXPORTS_BY_NAME: u32 = 0xE104_02;

const SECURITY_LOAD_ADDRESS_AT: usize = 0x110;
const SECURITY_REGION_AT: usize = 0x178;
const SECURITY_IMAGE_DATA_COUNT_AT: usize = 0x180;
const SECURITY_IMAGE_DATA_AT: usize = 0x184;
const PAGE_DESCRIPTOR_LEN: usize = 0x18;

#[derive(Debug)]
pub enum XexError {
    Truncated { at: usize },
    BadMagic { actual: [u8; 4] },
    BadHeader { at: usize, detail: &'static str },
}

impl std::fmt::Display for XexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the XEX file ends at {at:#x}"),
            Self::BadMagic { actual } => write!(
                f,
                "not an XEX2 file: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::BadHeader { at, detail } => write!(f, "bad XEX header at {at:#x}: {detail}"),
        }
    }
}

impl std::error::Error for XexError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionalHeader {
    pub id: u32,
    pub value: u32,
}

impl OptionalHeader {
    /// The low byte that encodes how `value` is used.
    pub fn format(&self) -> u8 {
        (self.id & 0xFF) as u8
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecurityInfo {
    pub header_size: u32,
    pub image_size: u32,
    pub load_address: u32,
    pub region: u32,
    pub image_data_count: u32,
}

/// One 24-byte image data descriptor: info, page count and SHA-256 digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageDescriptor {
    pub info: u32,
    pub page_count: u32,
    pub digest: [u8; 0x14],
}

#[derive(Debug)]
pub struct Xex<'a> {
    pub module_flags: u32,
    pub pe_offset: u32,
    pub security_offset: u32,
    headers: Vec<OptionalHeader>,
    src: &'a [u8],
}

impl<'a> Xex<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, XexError> {
        let magic = src.get(..4).ok_or(XexError::Truncated { at: 0 })?;
        if magic != &MAGIC[..] {
            return Err(XexError::BadMagic {
                actual: [magic[0], magic[1], magic[2], magic[3]],
            });
        }
        let module_flags = bytes::be32_at(src, 0x04).ok_or(XexError::Truncated { at: 0x04 })?;
        let pe_offset = bytes::be32_at(src, 0x08).ok_or(XexError::Truncated { at: 0x08 })?;
        let security_offset = bytes::be32_at(src, 0x10).ok_or(XexError::Truncated { at: 0x10 })?;
        let count = bytes::be32_at(src, 0x14).ok_or(XexError::Truncated { at: 0x14 })? as usize;
        let table_len = count
            .checked_mul(OPTIONAL_HEADER_LEN)
            .ok_or(XexError::BadHeader {
                at: 0x14,
                detail: "optional header count overflows",
            })?;
        bytes::slice_at(src, HEADER_LEN, table_len)
            .ok_or(XexError::Truncated { at: HEADER_LEN })?;
        let mut headers = Vec::with_capacity(count);
        for index in 0..count {
            let at = HEADER_LEN + index * OPTIONAL_HEADER_LEN;
            headers.push(OptionalHeader {
                id: bytes::be32_at(src, at).ok_or(XexError::Truncated { at })?,
                value: bytes::be32_at(src, at + 4).ok_or(XexError::Truncated { at: at + 4 })?,
            });
        }
        Ok(Self {
            module_flags,
            pe_offset,
            security_offset,
            headers,
            src,
        })
    }

    pub fn headers(&self) -> &[OptionalHeader] {
        &self.headers
    }

    pub fn header(&self, id: u32) -> Option<OptionalHeader> {
        self.headers.iter().copied().find(|header| header.id == id)
    }

    /// The raw value field of an optional header.
    pub fn value(&self, id: u32) -> Option<u32> {
        Some(self.header(id)?.value)
    }

    /// The data of a header whose format byte is 0xFF: the value is an offset
    /// to a u32 size followed by the data.
    pub fn data(&self, id: u32) -> Option<&'a [u8]> {
        let header = self.header(id)?;
        if header.format() != 0xFF {
            return None;
        }
        let at = header.value as usize;
        let size = bytes::be32_at(self.src, at)? as usize;
        bytes::slice_at(self.src, at.checked_add(4)?, size)
    }

    pub fn security_info(&self) -> Option<SecurityInfo> {
        let at = self.security_offset as usize;
        Some(SecurityInfo {
            header_size: bytes::be32_at(self.src, at)?,
            image_size: bytes::be32_at(self.src, at.checked_add(4)?)?,
            load_address: bytes::be32_at(self.src, at.checked_add(SECURITY_LOAD_ADDRESS_AT)?)?,
            region: bytes::be32_at(self.src, at.checked_add(SECURITY_REGION_AT)?)?,
            image_data_count: bytes::be32_at(
                self.src,
                at.checked_add(SECURITY_IMAGE_DATA_COUNT_AT)?,
            )?,
        })
    }

    pub fn page_descriptors(&self) -> Option<Vec<PageDescriptor>> {
        let security = self.security_info()?;
        let base = (self.security_offset as usize).checked_add(SECURITY_IMAGE_DATA_AT)?;
        let count = security.image_data_count as usize;
        let mut out = Vec::with_capacity(count.min(self.src.len() / PAGE_DESCRIPTOR_LEN));
        for index in 0..count {
            let at = base.checked_add(index.checked_mul(PAGE_DESCRIPTOR_LEN)?)?;
            let digest = bytes::slice_at(self.src, at.checked_add(8)?, 0x14)?;
            let mut digest_bytes = [0_u8; 0x14];
            digest_bytes.copy_from_slice(digest);
            out.push(PageDescriptor {
                info: bytes::be32_at(self.src, at)?,
                page_count: bytes::be32_at(self.src, at.checked_add(4)?)?,
                digest: digest_bytes,
            });
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut out = vec![0_u8; 0x2C0];
        out[..4].copy_from_slice(&MAGIC);
        out[4..8].copy_from_slice(&(FLAG_TITLE_MODULE | FLAG_USER_MODE).to_be_bytes());
        out[8..12].copy_from_slice(&0x1000_u32.to_be_bytes());
        out[0x10..0x14].copy_from_slice(&0x100_u32.to_be_bytes());
        out[0x14..0x18].copy_from_slice(&2_u32.to_be_bytes());
        out[0x18..0x1C].copy_from_slice(&HEADER_ENTRY_POINT.to_be_bytes());
        out[0x1C..0x20].copy_from_slice(&0x8200_0000_u32.to_be_bytes());
        out[0x20..0x24].copy_from_slice(&HEADER_ORIGINAL_PE_NAME.to_be_bytes());
        out[0x24..0x28].copy_from_slice(&0x80_u32.to_be_bytes());
        out[0x80..0x84].copy_from_slice(&4_u32.to_be_bytes());
        out[0x84..0x88].copy_from_slice(b"XEX!");

        let security = 0x100;
        out[security..security + 4].copy_from_slice(&0x180_u32.to_be_bytes());
        out[security + 4..security + 8].copy_from_slice(&0x2000_u32.to_be_bytes());
        out[security + SECURITY_LOAD_ADDRESS_AT..security + SECURITY_LOAD_ADDRESS_AT + 4]
            .copy_from_slice(&0x8200_0000_u32.to_be_bytes());
        out[security + SECURITY_REGION_AT..security + SECURITY_REGION_AT + 4]
            .copy_from_slice(&0x0000_0001_u32.to_be_bytes());
        out[security + SECURITY_IMAGE_DATA_COUNT_AT..security + SECURITY_IMAGE_DATA_COUNT_AT + 4]
            .copy_from_slice(&1_u32.to_be_bytes());
        let page = security + SECURITY_IMAGE_DATA_AT;
        out[page..page + 4].copy_from_slice(&0x0000_0001_u32.to_be_bytes());
        out[page + 4..page + 8].copy_from_slice(&2_u32.to_be_bytes());
        out[page + 8..page + 0x1C].fill(0xAA);
        out
    }

    #[test]
    fn reads_the_header() {
        let bytes = fixture();
        let xex = Xex::parse(&bytes).unwrap();
        assert_eq!(xex.module_flags, FLAG_TITLE_MODULE | FLAG_USER_MODE);
        assert_eq!(xex.pe_offset, 0x1000);
        assert_eq!(xex.security_offset, 0x100);
        assert_eq!(xex.headers().len(), 2);
        assert_eq!(xex.value(HEADER_ENTRY_POINT), Some(0x8200_0000));
        assert_eq!(xex.header(HEADER_ORIGINAL_PE_NAME).unwrap().format(), 0xFF);
        assert_eq!(xex.data(HEADER_ORIGINAL_PE_NAME), Some(&b"XEX!"[..]));
        assert_eq!(xex.data(HEADER_ENTRY_POINT), None);
        assert!(xex.header(HEADER_LAN_KEY).is_none());
    }

    #[test]
    fn reads_the_security_info() {
        let bytes = fixture();
        let xex = Xex::parse(&bytes).unwrap();
        let security = xex.security_info().unwrap();
        assert_eq!(security.header_size, 0x180);
        assert_eq!(security.image_size, 0x2000);
        assert_eq!(security.load_address, 0x8200_0000);
        assert_eq!(security.region, 1);
        assert_eq!(security.image_data_count, 1);
        let pages = xex.page_descriptors().unwrap();
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].page_count, 2);
        assert_eq!(pages[0].digest, [0xAA; 0x14]);
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(Xex::parse(&[]), Err(XexError::Truncated { .. })));
        assert!(matches!(
            Xex::parse(b"NOPE"),
            Err(XexError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        bytes[0x14..0x18].copy_from_slice(&0xFFFF_u32.to_be_bytes());
        assert!(matches!(
            Xex::parse(&bytes),
            Err(XexError::Truncated { .. })
        ));
    }
}
