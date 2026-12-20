//! Atari Jaguar cartridge images (.jag, .rom, .j64, .abs, .cof).
//!
//! Layout from reverseengineering.wiki (Atari Jaguar ROM image): the ROM is
//! mapped at 0x800000 and is normally a whole number of MiB. Commercial carts
//! carry a universal header at 0x400 whose marker is 0x04040404, with the
//! 68000 start address at 0x404. Some dumps have a 512-byte copier header in
//! front, and other loadable files are ABS/COFF, Jag Server or Atari ST DRI
//! executables, recognised by their first bytes.

use crate::common::bytes;

pub const ROM_MARKER: u32 = 0x0404_0404;
pub const MARKER_AT: usize = 0x400;
pub const START_ADDRESS_AT: usize = 0x404;
pub const COPIER_HEADER_LEN: usize = 0x200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A cartridge dump.
    Rom,
    /// ABS/COFF executable, type 1.
    AbsCoff1,
    /// ABS/COFF executable, type 2.
    AbsCoff2,
    /// Jag Server upload.
    JagServer,
    /// Atari ST DRI executable.
    Dri,
}

#[derive(Debug, Clone, Copy)]
pub struct Image<'a> {
    pub kind: Kind,
    /// The 512-byte copier header, when the dump has one.
    pub copier_header: Option<&'a [u8]>,
    /// The ROM or executable payload.
    pub data: &'a [u8],
    /// The 68000 start address from the universal header, when present.
    pub start_address: Option<u32>,
}

impl<'a> Image<'a> {
    pub fn parse(src: &'a [u8]) -> Self {
        let copier_header = match src.get(COPIER_HEADER_LEN..) {
            Some(rest)
                if bytes::be32_at(rest, MARKER_AT) == Some(ROM_MARKER)
                    && bytes::be32_at(src, MARKER_AT) != Some(ROM_MARKER) =>
            {
                Some(&src[..COPIER_HEADER_LEN])
            }
            _ => None,
        };
        let data = copier_header
            .map(|_| &src[COPIER_HEADER_LEN..])
            .unwrap_or(src);
        let start_address = bytes::be32_at(data, MARKER_AT)
            .filter(|&marker| marker == ROM_MARKER)
            .and_then(|_| bytes::be32_at(data, START_ADDRESS_AT));
        let kind = match data.get(..2) {
            Some([0x60, 0x1B]) => Kind::AbsCoff1,
            Some([0x01, 0x50]) => Kind::AbsCoff2,
            Some([0x60, 0x1A]) if data.get(0x1C..0x1F) == Some(b"JAG") => Kind::JagServer,
            Some([0x60, 0x1A]) => Kind::Dri,
            _ => Kind::Rom,
        };
        Self {
            kind,
            copier_header,
            data,
            start_address,
        }
    }

    pub fn rom_size(&self) -> usize {
        self.data.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rom(len: usize, start: u32) -> Vec<u8> {
        let mut out = vec![0_u8; len];
        out[MARKER_AT..MARKER_AT + 4].copy_from_slice(&ROM_MARKER.to_be_bytes());
        out[START_ADDRESS_AT..START_ADDRESS_AT + 4].copy_from_slice(&start.to_be_bytes());
        out
    }

    #[test]
    fn reads_a_plain_rom() {
        let bytes = rom(0x100000, 0x802000);
        let image = Image::parse(&bytes);
        assert_eq!(image.kind, Kind::Rom);
        assert!(image.copier_header.is_none());
        assert_eq!(image.start_address, Some(0x802000));
        assert_eq!(image.rom_size(), 0x100000);
    }

    #[test]
    fn strips_copier_headers() {
        let mut bytes = vec![0_u8; COPIER_HEADER_LEN];
        bytes.extend_from_slice(&rom(0x100000, 0x802000));
        let image = Image::parse(&bytes);
        assert_eq!(image.copier_header.unwrap().len(), COPIER_HEADER_LEN);
        assert_eq!(image.start_address, Some(0x802000));
        assert_eq!(image.rom_size(), 0x100000);
    }

    #[test]
    fn recognizes_executables() {
        let mut abs = vec![0_u8; 0x100];
        abs[..2].copy_from_slice(&[0x60, 0x1B]);
        assert_eq!(Image::parse(&abs).kind, Kind::AbsCoff1);
        let mut jag = vec![0_u8; 0x100];
        jag[..2].copy_from_slice(&[0x60, 0x1A]);
        jag[0x1C..0x1F].copy_from_slice(b"JAG");
        assert_eq!(Image::parse(&jag).kind, Kind::JagServer);
        assert_eq!(Image::parse(&[0x60, 0x1A]).kind, Kind::Dri);
    }

    #[test]
    fn erases_the_header_when_empty() {
        let image = Image::parse(&[0_u8; 0x1000]);
        assert_eq!(image.start_address, None);
    }
}
