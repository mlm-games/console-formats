//! PC Engine / TurboGrafx-16 HuCard images (.pce, .sgx).
//!
//! Layout from reverseengineering.wiki (PC Engine HuCard ROM image): there is
//! no header or magic. The file is the ROM in 8 KiB banks, optionally behind
//! a 512-byte copier header (present when the size modulo 0x2000 is 0x200,
//! which Mesen2 and ares both discard). ROMs above 1 MiB use the Street
//! Fighter II board mapper.

pub const BANK_LEN: usize = 0x2000;
pub const COPIER_HEADER_LEN: usize = 0x200;
pub const SF2_MAPPER_THRESHOLD: usize = 0x100000;

#[derive(Debug, Clone, Copy)]
pub struct Rom<'a> {
    /// The 512-byte copier header, when the dump has one.
    pub copier_header: Option<&'a [u8]>,
    /// The ROM in 8 KiB banks.
    pub data: &'a [u8],
}

impl<'a> Rom<'a> {
    pub fn parse(src: &'a [u8]) -> Self {
        if src.len() % BANK_LEN == COPIER_HEADER_LEN {
            let (header, data) = src.split_at(COPIER_HEADER_LEN);
            Self {
                copier_header: Some(header),
                data,
            }
        } else {
            Self {
                copier_header: None,
                data: src,
            }
        }
    }

    pub fn bank_count(&self) -> usize {
        self.data.len() / BANK_LEN
    }

    /// Whether the image is large enough to need the Street Fighter II mapper.
    pub fn uses_sf2_mapper(&self) -> bool {
        self.data.len() > SF2_MAPPER_THRESHOLD
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_images_are_the_rom() {
        let bytes = vec![0xAA_u8; BANK_LEN * 32];
        let rom = Rom::parse(&bytes);
        assert!(rom.copier_header.is_none());
        assert_eq!(rom.bank_count(), 32);
        assert!(!rom.uses_sf2_mapper());
    }

    #[test]
    fn copier_headers_are_stripped() {
        let bytes = vec![0xAA_u8; COPIER_HEADER_LEN + BANK_LEN * 32];
        let rom = Rom::parse(&bytes);
        assert_eq!(rom.copier_header.unwrap().len(), COPIER_HEADER_LEN);
        assert_eq!(rom.bank_count(), 32);
    }

    #[test]
    fn large_images_use_the_sf2_mapper() {
        let bytes = vec![0_u8; SF2_MAPPER_THRESHOLD + BANK_LEN];
        assert!(Rom::parse(&bytes).uses_sf2_mapper());
    }
}
