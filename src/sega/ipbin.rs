//! Dreamcast bootstrap headers (IP.BIN): the text header of the data track.
//!
//! Layout from KallistiOS's `makeip` field table as documented by
//! reverseengineering.wiki: the 16-byte hardware id `SEGA SEGAKATANA `, the
//! maker id, device info (a CRC-16 in hex, a space, `CD-ROMx/y`), area symbols,
//! peripherals, the 10-byte product number, version, release date, boot
//! filename, software maker and the 128-byte game title, all within the first
//! 0x100 bytes of the 0x8000-byte IP.BIN.

pub const MAGIC: [u8; 16] = *b"SEGA SEGAKATANA ";
pub const HEADER_LEN: usize = 0x100;
pub const CRC_AT: usize = 0x20;
pub const CRC_LEN: usize = 4;
pub const CRC_START: usize = 0x40;
pub const CRC_END: usize = 0x50;

const MAKER_AT: usize = 0x10;
const DEVICE_AT: usize = 0x20;
const AREA_AT: usize = 0x30;
const PERIPHERALS_AT: usize = 0x38;
const PRODUCT_AT: usize = 0x40;
const PRODUCT_LEN: usize = 10;
const VERSION_AT: usize = 0x4A;
const VERSION_LEN: usize = 6;
const RELEASE_AT: usize = 0x50;
const RELEASE_LEN: usize = 16;
const BOOT_AT: usize = 0x60;
const BOOT_LEN: usize = 16;
const SOFTWARE_MAKER_AT: usize = 0x70;
const SOFTWARE_MAKER_LEN: usize = 16;
const TITLE_AT: usize = 0x80;
const TITLE_LEN: usize = 128;

#[derive(Debug)]
pub enum IpBinError {
    Truncated { at: usize },
    BadMagic { actual: [u8; 16] },
}

impl std::fmt::Display for IpBinError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the IP.BIN ends at {at:#x}"),
            Self::BadMagic { actual } => write!(
                f,
                "not a Dreamcast bootstrap: found {:?}",
                String::from_utf8_lossy(actual)
            ),
        }
    }
}

impl std::error::Error for IpBinError {}

/// The CRC-16/KERMIT-free CCITT used by the device field: polynomial 0x1021,
/// start 0xFFFF, no reflection.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0xFFFF_u16;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

#[derive(Debug, Clone, Copy)]
pub struct IpBin<'a> {
    pub hardware_id: &'a [u8],
    pub maker_id: &'a [u8],
    pub device_info: &'a [u8],
    pub area_symbols: &'a [u8],
    pub peripherals: &'a [u8],
    pub product_number: &'a [u8],
    pub version: &'a [u8],
    pub release_date: &'a [u8],
    pub boot_filename: &'a [u8],
    pub software_maker: &'a [u8],
    pub game_title: &'a [u8],
}

impl<'a> IpBin<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, IpBinError> {
        let header = src
            .get(..HEADER_LEN)
            .ok_or(IpBinError::Truncated { at: src.len() })?;
        let mut actual = [0_u8; 16];
        actual.copy_from_slice(&header[..16]);
        if actual != MAGIC {
            return Err(IpBinError::BadMagic { actual });
        }
        Ok(Self {
            hardware_id: &header[..16],
            maker_id: &header[MAKER_AT..MAKER_AT + 16],
            device_info: &header[DEVICE_AT..DEVICE_AT + 16],
            area_symbols: &header[AREA_AT..AREA_AT + 8],
            peripherals: &header[PERIPHERALS_AT..PERIPHERALS_AT + 8],
            product_number: &header[PRODUCT_AT..PRODUCT_AT + PRODUCT_LEN],
            version: &header[VERSION_AT..VERSION_AT + VERSION_LEN],
            release_date: &header[RELEASE_AT..RELEASE_AT + RELEASE_LEN],
            boot_filename: &header[BOOT_AT..BOOT_AT + BOOT_LEN],
            software_maker: &header[SOFTWARE_MAKER_AT..SOFTWARE_MAKER_AT + SOFTWARE_MAKER_LEN],
            game_title: &header[TITLE_AT..TITLE_AT + TITLE_LEN],
        })
    }

    /// The product number without its trailing spaces.
    pub fn product_number_str(&self) -> &'a str {
        trimmed(self.product_number)
    }

    /// The boot executable without its trailing spaces.
    pub fn boot_filename_str(&self) -> &'a str {
        trimmed(self.boot_filename)
    }

    /// The CRC stored as hex in the device info.
    pub fn device_crc(&self) -> Option<u16> {
        let text = std::str::from_utf8(self.device_info.get(..CRC_LEN)?).ok()?;
        u16::from_str_radix(text, 16).ok()
    }

    /// Whether the stored device info CRC matches the product data.
    pub fn device_crc_ok(&self) -> bool {
        let Some(stored) = self.device_crc() else {
            return false;
        };
        let mut product = Vec::with_capacity(CRC_END - CRC_START);
        product.extend_from_slice(self.product_number);
        product.extend_from_slice(self.version);
        product.len() == CRC_END - CRC_START && crc16(&product) == stored
    }
}

fn trimmed(field: &[u8]) -> &str {
    let end = field
        .iter()
        .rposition(|&byte| byte != b' ')
        .map(|index| index + 1)
        .unwrap_or(0);
    std::str::from_utf8(&field[..end]).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut out = vec![0_u8; HEADER_LEN];
        out[..16].copy_from_slice(&MAGIC);
        out[MAKER_AT..MAKER_AT + 16].copy_from_slice(b"SEGA ENTERPRISES");
        out[DEVICE_AT..DEVICE_AT + 13].copy_from_slice(b"0000 CD-ROM1/1");
        out[AREA_AT..AREA_AT + 3].copy_from_slice(b"JUE");
        out[PERIPHERALS_AT..PERIPHERALS_AT + 8].copy_from_slice(b"E000F10 ");
        out[PRODUCT_AT..PRODUCT_AT + PRODUCT_LEN].copy_from_slice(b"T-00000   ");
        out[VERSION_AT..VERSION_AT + VERSION_LEN].copy_from_slice(b"V1.000");
        out[RELEASE_AT..RELEASE_AT + 8].copy_from_slice(b"20261220");
        out[BOOT_AT..BOOT_AT + 12].copy_from_slice(b"1ST_READ.BIN");
        out[SOFTWARE_MAKER_AT..SOFTWARE_MAKER_AT + 5].copy_from_slice(b"MLM  ");
        out[TITLE_AT..TITLE_AT + 5].copy_from_slice(b"Game ");
        let crc = crc16(&out[CRC_START..CRC_END]);
        out[CRC_AT..CRC_AT + CRC_LEN].copy_from_slice(format!("{crc:04X}").as_bytes());
        out
    }

    #[test]
    fn crc_matches_the_reference_check_value() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
    }

    #[test]
    fn reads_the_header() {
        let bytes = fixture();
        let ip = IpBin::parse(&bytes).unwrap();
        assert_eq!(&ip.hardware_id[..4], b"SEGA");
        assert_eq!(&ip.maker_id[..4], b"SEGA");
        assert_eq!(ip.product_number_str(), "T-00000");
        assert_eq!(ip.boot_filename_str(), "1ST_READ.BIN");
        assert_eq!(&ip.area_symbols[..3], b"JUE");
        assert!(ip.device_crc().is_some());
        assert!(ip.device_crc_ok());
        assert_eq!(&ip.game_title[..5], b"Game ");
    }

    #[test]
    fn wrong_crcs_are_detected() {
        let mut bytes = fixture();
        bytes[CRC_AT] = b'0';
        let ip = IpBin::parse(&bytes).unwrap();
        assert!(!ip.device_crc_ok());
    }

    #[test]
    fn malformed_headers_are_errors() {
        assert!(matches!(
            IpBin::parse(&[]),
            Err(IpBinError::Truncated { .. })
        ));
        assert!(matches!(
            IpBin::parse(&[0; HEADER_LEN]),
            Err(IpBinError::BadMagic { .. })
        ));
    }
}
