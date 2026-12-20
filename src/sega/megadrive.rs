//! Sega Mega Drive / Genesis cartridge headers, shared by the 32X.
//!
//! Layout from reverseengineering.wiki (Mega Drive ROM image, from SGDK's
//! `ROMHeader`): a 68000 vector table at 0, then a 256-byte header at 0x100
//! with the console name (starting `SEGA`, e.g. `SEGA 32X` on 32X carts), a
//! copyright, domestic and overseas titles, a serial, a checksum, I/O support,
//! ROM and RAM ranges, backup RAM info, modem support, notes and region codes.
//! All values are big-endian ASCII or integers.

use crate::common::bytes;

pub const HEADER_AT: usize = 0x100;
pub const HEADER_LEN: usize = 0x100;
pub const MAGIC: [u8; 4] = *b"SEGA";

const CONSOLE_AT: usize = 0x100;
const CONSOLE_LEN: usize = 16;
const COPYRIGHT_AT: usize = 0x110;
const COPYRIGHT_LEN: usize = 16;
const DOMESTIC_AT: usize = 0x120;
const OVERSEAS_AT: usize = 0x150;
const TITLE_LEN: usize = 48;
const SERIAL_AT: usize = 0x180;
const SERIAL_LEN: usize = 14;
const CHECKSUM_AT: usize = 0x18E;
const IO_SUPPORT_AT: usize = 0x190;
const IO_SUPPORT_LEN: usize = 16;
const ROM_START_AT: usize = 0x1A0;
const ROM_END_AT: usize = 0x1A4;
const RAM_START_AT: usize = 0x1A8;
const RAM_END_AT: usize = 0x1AC;
const SRAM_AT: usize = 0x1B0;
const SRAM_START_AT: usize = 0x1B4;
const SRAM_END_AT: usize = 0x1B8;
const NOTES_AT: usize = 0x1C8;
const NOTES_LEN: usize = 40;
const REGION_AT: usize = 0x1F0;
const REGION_LEN: usize = 16;
const CHECKSUM_START: usize = 0x200;

#[derive(Debug)]
pub enum MegaDriveError {
    Truncated { at: usize },
    BadMagic { actual: [u8; 4] },
}

impl std::fmt::Display for MegaDriveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the Mega Drive ROM ends at {at:#x}"),
            Self::BadMagic { actual } => write!(
                f,
                "no SEGA console field: found {:?}",
                String::from_utf8_lossy(actual)
            ),
        }
    }
}

impl std::error::Error for MegaDriveError {}

#[derive(Debug, Clone, Copy)]
pub struct BackupRam {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct Header<'a> {
    pub console: &'a [u8],
    pub copyright: &'a [u8],
    pub domestic_title: &'a [u8],
    pub overseas_title: &'a [u8],
    pub serial: &'a [u8],
    pub checksum: u16,
    pub io_support: &'a [u8],
    pub rom_start: u32,
    pub rom_end: u32,
    pub ram_start: u32,
    pub ram_end: u32,
    pub backup_ram: Option<BackupRam>,
    pub notes: &'a [u8],
    pub region: &'a [u8],
}

impl<'a> Header<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, MegaDriveError> {
        let console = bytes::slice_at(src, CONSOLE_AT, CONSOLE_LEN)
            .ok_or(MegaDriveError::Truncated { at: src.len() })?;
        if !console.starts_with(&MAGIC) {
            return Err(MegaDriveError::BadMagic {
                actual: [console[0], console[1], console[2], console[3]],
            });
        }
        if src.len() < HEADER_AT + HEADER_LEN {
            return Err(MegaDriveError::Truncated { at: src.len() });
        }
        let backup_ram = if &src[SRAM_AT..SRAM_AT + 2] == b"RA" {
            Some(BackupRam {
                start: bytes::be32_at(src, SRAM_START_AT).unwrap_or(0),
                end: bytes::be32_at(src, SRAM_END_AT).unwrap_or(0),
            })
        } else {
            None
        };
        Ok(Self {
            console,
            copyright: &src[COPYRIGHT_AT..COPYRIGHT_AT + COPYRIGHT_LEN],
            domestic_title: &src[DOMESTIC_AT..DOMESTIC_AT + TITLE_LEN],
            overseas_title: &src[OVERSEAS_AT..OVERSEAS_AT + TITLE_LEN],
            serial: &src[SERIAL_AT..SERIAL_AT + SERIAL_LEN],
            checksum: bytes::be16_at(src, CHECKSUM_AT).unwrap_or(0),
            io_support: &src[IO_SUPPORT_AT..IO_SUPPORT_AT + IO_SUPPORT_LEN],
            rom_start: bytes::be32_at(src, ROM_START_AT).unwrap_or(0),
            rom_end: bytes::be32_at(src, ROM_END_AT).unwrap_or(0),
            ram_start: bytes::be32_at(src, RAM_START_AT).unwrap_or(0),
            ram_end: bytes::be32_at(src, RAM_END_AT).unwrap_or(0),
            backup_ram,
            notes: &src[NOTES_AT..NOTES_AT + NOTES_LEN],
            region: &src[REGION_AT..REGION_AT + REGION_LEN],
        })
    }

    /// Whether the console field names a 32X.
    pub fn is_32x(&self) -> bool {
        self.console.starts_with(b"SEGA 32X")
    }

    /// The ROM size the header declares.
    pub fn rom_size(&self) -> usize {
        self.rom_end.wrapping_sub(self.rom_start).wrapping_add(1) as usize
    }
}

/// The 16-bit wrap-around sum of the big-endian words from 0x200 to the end.
pub fn checksum(src: &[u8]) -> Option<u16> {
    let data = src.get(CHECKSUM_START..)?;
    let mut sum = 0_u16;
    for pair in data.chunks_exact(2) {
        sum = sum.wrapping_add(u16::from_be_bytes([pair[0], pair[1]]));
    }
    Some(sum)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(console: &[u8; 16]) -> Vec<u8> {
        let mut out = vec![0_u8; 0x300];
        out[CONSOLE_AT..CONSOLE_AT + CONSOLE_LEN].copy_from_slice(console);
        out[COPYRIGHT_AT..COPYRIGHT_AT + 8].copy_from_slice(b"(C)2026 ");
        out[DOMESTIC_AT..DOMESTIC_AT + 8].copy_from_slice(b"DOMESTIC");
        out[OVERSEAS_AT..OVERSEAS_AT + 8].copy_from_slice(b"OVERSEAS");
        out[SERIAL_AT..SERIAL_AT + 14].copy_from_slice(b"GM 00000000-00");
        out[ROM_START_AT..ROM_START_AT + 4].copy_from_slice(&0_u32.to_be_bytes());
        out[ROM_END_AT..ROM_END_AT + 4].copy_from_slice(&0x2FF_u32.to_be_bytes());
        out[REGION_AT..REGION_AT + 3].copy_from_slice(b"JUE");
        out[0x200..0x202].copy_from_slice(&[0x12, 0x34]);
        let sum = checksum(&out).unwrap();
        out[CHECKSUM_AT..CHECKSUM_AT + 2].copy_from_slice(&sum.to_be_bytes());
        out
    }

    #[test]
    fn reads_the_header() {
        let bytes = fixture(b"SEGA MEGA DRIVE ");
        let header = Header::parse(&bytes).unwrap();
        assert!(!header.is_32x());
        assert_eq!(&header.copyright[..8], b"(C)2026 ");
        assert_eq!(&header.domestic_title[..8], b"DOMESTIC");
        assert_eq!(&header.overseas_title[..8], b"OVERSEAS");
        assert_eq!(&header.serial[..4], b"GM 0");
        assert_eq!(header.rom_size(), 0x300);
        assert_eq!(&header.region[..3], b"JUE");
        assert!(header.backup_ram.is_none());
        assert_eq!(header.checksum, 0x1234);
    }

    #[test]
    fn recognizes_the_32x() {
        let bytes = fixture(b"SEGA 32X        ");
        assert!(Header::parse(&bytes).unwrap().is_32x());
    }

    #[test]
    fn reads_backup_ram() {
        let mut bytes = fixture(b"SEGA GENESIS    ");
        bytes[SRAM_AT..SRAM_AT + 2].copy_from_slice(b"RA");
        bytes[SRAM_START_AT..SRAM_START_AT + 4].copy_from_slice(&0x0020_0001_u32.to_be_bytes());
        bytes[SRAM_END_AT..SRAM_END_AT + 4].copy_from_slice(&0x0020_FFFF_u32.to_be_bytes());
        let sram = Header::parse(&bytes).unwrap().backup_ram.unwrap();
        assert_eq!((sram.start, sram.end), (0x0020_0001, 0x0020_FFFF));
    }

    #[test]
    fn malformed_roms_are_errors() {
        assert!(matches!(
            Header::parse(&[]),
            Err(MegaDriveError::Truncated { .. })
        ));
        let mut bad = fixture(b"SEGA MEGA DRIVE ");
        bad[CONSOLE_AT..CONSOLE_AT + 4].copy_from_slice(b"NOPE");
        assert!(matches!(
            Header::parse(&bad),
            Err(MegaDriveError::BadMagic { .. })
        ));
        let bytes = fixture(b"SEGA MEGA DRIVE ");
        assert!(matches!(
            Header::parse(&bytes[..0x150]),
            Err(MegaDriveError::Truncated { .. })
        ));
    }
}
