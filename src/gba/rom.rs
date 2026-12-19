//! GBA cartridge headers: the 192-byte header and its complement check.
//!
//! Layout from GBATEK (GBA Cartridge Header): the entry point at 0, the
//! Nintendo logo at 4 (0x9C bytes), the title at 0xA0 (12 bytes), the game code
//! at 0xAC, the maker code at 0xB0, the fixed 0x96 at 0xB2, the main unit and
//! device type, reserved bytes, the software version at 0xBC and the
//! complement check at 0xBD over 0xA0..=0xBC.

use crate::common::bytes;

pub const HEADER_LEN: usize = 0xC0;

const LOGO_AT: usize = 0x04;
const LOGO_LEN: usize = 0x9C;
const TITLE_AT: usize = 0xA0;
const TITLE_LEN: usize = 12;
const GAME_CODE_AT: usize = 0xAC;
const GAME_CODE_LEN: usize = 4;
const MAKER_CODE_AT: usize = 0xB0;
const MAKER_CODE_LEN: usize = 2;
const FIXED_AT: usize = 0xB2;
const FIXED_VALUE: u8 = 0x96;
const MAIN_UNIT_AT: usize = 0xB3;
const DEVICE_TYPE_AT: usize = 0xB4;
const VERSION_AT: usize = 0xBC;
const COMPLEMENT_AT: usize = 0xBD;
const COMPLEMENT_START: usize = TITLE_AT;
const COMPLEMENT_END: usize = VERSION_AT;
const COMPLEMENT_SEED: u8 = 0x19;

#[derive(Debug)]
pub enum GbaError {
    Truncated { at: usize },
    BadFixedValue { actual: u8 },
    BadComplement { stored: u8, computed: u8 },
}

impl std::fmt::Display for GbaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the GBA header ends at {at:#x}"),
            Self::BadFixedValue { actual } => {
                write!(f, "the GBA fixed byte is {actual:#04x}, not 0x96")
            }
            Self::BadComplement { stored, computed } => write!(
                f,
                "the GBA complement check is {stored:#04x}, not {computed:#04x}"
            ),
        }
    }
}

impl std::error::Error for GbaError {}

#[derive(Debug, Clone, Copy)]
pub struct Header<'a> {
    pub entry_point: u32,
    pub logo: &'a [u8],
    pub title: &'a [u8],
    pub game_code: &'a [u8],
    pub maker_code: &'a [u8],
    pub main_unit: u8,
    pub device_type: u8,
    pub version: u8,
    pub complement: u8,
}

impl<'a> Header<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, GbaError> {
        let fixed = *src
            .get(FIXED_AT)
            .ok_or(GbaError::Truncated { at: FIXED_AT })?;
        if fixed != FIXED_VALUE {
            return Err(GbaError::BadFixedValue { actual: fixed });
        }
        let stored = *src
            .get(COMPLEMENT_AT)
            .ok_or(GbaError::Truncated { at: COMPLEMENT_AT })?;
        let computed = complement(src).ok_or(GbaError::Truncated {
            at: COMPLEMENT_START,
        })?;
        if stored != computed {
            return Err(GbaError::BadComplement { stored, computed });
        }
        Ok(Self {
            entry_point: bytes::le32_at(src, 0).ok_or(GbaError::Truncated { at: 0 })?,
            logo: bytes::slice_at(src, LOGO_AT, LOGO_LEN)
                .ok_or(GbaError::Truncated { at: LOGO_AT })?,
            title: bytes::slice_at(src, TITLE_AT, TITLE_LEN)
                .ok_or(GbaError::Truncated { at: TITLE_AT })?,
            game_code: bytes::slice_at(src, GAME_CODE_AT, GAME_CODE_LEN)
                .ok_or(GbaError::Truncated { at: GAME_CODE_AT })?,
            maker_code: bytes::slice_at(src, MAKER_CODE_AT, MAKER_CODE_LEN)
                .ok_or(GbaError::Truncated { at: MAKER_CODE_AT })?,
            main_unit: src[MAIN_UNIT_AT],
            device_type: src[DEVICE_TYPE_AT],
            version: src[VERSION_AT],
            complement: stored,
        })
    }
}

/// The complement check over the title, codes and version bytes.
pub fn complement(src: &[u8]) -> Option<u8> {
    let field = src.get(COMPLEMENT_START..=COMPLEMENT_END)?;
    let sum = field.iter().fold(u32::from(COMPLEMENT_SEED), |sum, &byte| {
        sum.wrapping_add(u32::from(byte))
    });
    Some(0_u8.wrapping_sub(sum as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut out = vec![0_u8; HEADER_LEN];
        out[0..4].copy_from_slice(&0x0200_00C1_u32.to_le_bytes());
        out[LOGO_AT..LOGO_AT + LOGO_LEN].fill(0x51);
        out[TITLE_AT..TITLE_AT + TITLE_LEN].copy_from_slice(b"TEST GAME   ");
        out[GAME_CODE_AT..GAME_CODE_AT + GAME_CODE_LEN].copy_from_slice(b"TSTE");
        out[MAKER_CODE_AT..MAKER_CODE_AT + MAKER_CODE_LEN].copy_from_slice(b"01");
        out[FIXED_AT] = FIXED_VALUE;
        out[VERSION_AT] = 3;
        let check = complement(&out).unwrap();
        out[COMPLEMENT_AT] = check;
        out
    }

    #[test]
    fn reads_the_header() {
        let bytes = fixture();
        let header = Header::parse(&bytes).unwrap();
        assert_eq!(header.entry_point, 0x0200_00C1);
        assert_eq!(header.logo.len(), LOGO_LEN);
        assert_eq!(header.logo[0], 0x51);
        assert_eq!(header.title, b"TEST GAME   ");
        assert_eq!(header.game_code, b"TSTE");
        assert_eq!(header.maker_code, b"01");
        assert_eq!(header.main_unit, 0);
        assert_eq!(header.device_type, 0);
        assert_eq!(header.version, 3);
        assert_eq!(header.complement, complement(&bytes).unwrap());
    }

    #[test]
    fn malformed_headers_are_errors() {
        assert!(matches!(
            Header::parse(&[]),
            Err(GbaError::Truncated { .. })
        ));
        let mut bytes = fixture();
        bytes[FIXED_AT] = 0;
        assert!(matches!(
            Header::parse(&bytes),
            Err(GbaError::BadFixedValue { .. })
        ));
        let mut bytes = fixture();
        bytes[COMPLEMENT_AT] ^= 0xFF;
        assert!(matches!(
            Header::parse(&bytes),
            Err(GbaError::BadComplement { .. })
        ));
    }
}
