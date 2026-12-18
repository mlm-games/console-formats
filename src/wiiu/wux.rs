//! The WUX container for Wii U disc images: a header, a sector table and the
//! distinct disc sectors.
//!
//! Layout from the Go `wud` package (`wux/wux.go`, `wux/reader.go`): a 32-byte
//! little-endian header (two magic words, the sector size, padding, the
//! uncompressed size, flags and padding), one `u32` per disc sector naming the
//! stored sector that holds its bytes, then the stored sectors, aligned to a
//! sector, each distinct sector once in the order the disc first uses it.

use crate::common::bytes;

const MAGIC: u32 = 0x3058_5557;
const MAGIC_AUX: u32 = 0x1099_D02E;
const HEADER_LEN: usize = 0x20;
const SECTOR_SIZE_AT: usize = 0x08;
const UNCOMPRESSED_SIZE_AT: usize = 0x10;
const FLAGS_AT: usize = 0x18;
const MIN_SECTOR_SIZE: u32 = 0x100;
const MAX_SECTOR_SIZE: u32 = 0x1000_0000;

#[derive(Debug)]
pub enum WuxError {
    Truncated { at: usize },
    BadMagic { found: u32 },
    BadSectorSize { size: u32 },
}

impl std::fmt::Display for WuxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the WUX image ends at {at:#x}"),
            Self::BadMagic { found } => {
                write!(f, "the WUX magic word {found:#010x} is wrong")
            }
            Self::BadSectorSize { size } => {
                write!(
                    f,
                    "the WUX sector size {size:#x} is not a usable power of two"
                )
            }
        }
    }
}

impl std::error::Error for WuxError {}

pub struct Wux<'a> {
    pub sector_size: u32,
    pub uncompressed_size: u64,
    pub flags: u32,
    table: &'a [u8],
    data: &'a [u8],
}

impl<'a> Wux<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, WuxError> {
        let magic = bytes::le32_at(src, 0).ok_or(WuxError::Truncated { at: 0 })?;
        if magic != MAGIC {
            return Err(WuxError::BadMagic { found: magic });
        }
        let aux = bytes::le32_at(src, 4).ok_or(WuxError::Truncated { at: 4 })?;
        if aux != MAGIC_AUX {
            return Err(WuxError::BadMagic { found: aux });
        }
        let sector_size = bytes::le32_at(src, SECTOR_SIZE_AT)
            .ok_or(WuxError::Truncated { at: SECTOR_SIZE_AT })?;
        if !(MIN_SECTOR_SIZE..MAX_SECTOR_SIZE).contains(&sector_size)
            || !sector_size.is_power_of_two()
        {
            return Err(WuxError::BadSectorSize { size: sector_size });
        }
        let uncompressed_size =
            bytes::le64_at(src, UNCOMPRESSED_SIZE_AT).ok_or(WuxError::Truncated {
                at: UNCOMPRESSED_SIZE_AT,
            })?;
        let flags = bytes::le32_at(src, FLAGS_AT).ok_or(WuxError::Truncated { at: FLAGS_AT })?;
        let sector_count = uncompressed_size.div_ceil(u64::from(sector_size));
        let table_len = usize::try_from(sector_count)
            .ok()
            .and_then(|count| count.checked_mul(4))
            .ok_or(WuxError::Truncated { at: HEADER_LEN })?;
        let table = bytes::slice_at(src, HEADER_LEN, table_len)
            .ok_or(WuxError::Truncated { at: HEADER_LEN })?;
        let size = sector_size as usize;
        let end = HEADER_LEN
            .checked_add(table_len)
            .ok_or(WuxError::Truncated { at: HEADER_LEN })?;
        let data_at = end
            .checked_add(size - 1)
            .ok_or(WuxError::Truncated { at: end })?
            & !(size - 1);
        let data = src
            .get(data_at..)
            .ok_or(WuxError::Truncated { at: data_at })?;
        Ok(Self {
            sector_size,
            uncompressed_size,
            flags,
            table,
            data,
        })
    }

    pub fn sector_count(&self) -> u64 {
        self.uncompressed_size.div_ceil(u64::from(self.sector_size))
    }

    /// The stored sector holding the bytes of a disc sector.
    pub fn stored_index(&self, sector: u64) -> Option<u32> {
        if sector >= self.sector_count() {
            return None;
        }
        let at = usize::try_from(sector).ok()?.checked_mul(4)?;
        bytes::le32_at(self.table, at)
    }

    /// A stored sector. Stored sectors are full sectors; the last disc sector
    /// may use only part of one.
    pub fn stored_sector(&self, index: u32) -> Option<&'a [u8]> {
        let size = self.sector_size as usize;
        let at = (index as usize).checked_mul(size)?;
        bytes::slice_at(self.data, at, size)
    }

    /// The disc bytes at a range, read across stored sectors. `None` when the
    /// range runs past the end of the image.
    pub fn read(&self, offset: u64, len: usize) -> Option<Vec<u8>> {
        let size = u64::from(self.sector_size);
        let mut out = Vec::with_capacity(len);
        let mut at = offset;
        while out.len() < len {
            let sector = self.sector(at / size)?;
            let within = (at % size) as usize;
            let take = (sector.len() - within).min(len - out.len());
            if take == 0 {
                return None;
            }
            out.extend_from_slice(sector.get(within..within + take)?);
            at += take as u64;
        }
        Some(out)
    }

    /// The bytes of a disc sector, cut short for the last one.
    pub fn sector(&self, sector: u64) -> Option<&'a [u8]> {
        let stored = self.stored_sector(self.stored_index(sector)?)?;
        let offset = sector.checked_mul(u64::from(self.sector_size))?;
        let len = self.uncompressed_size.checked_sub(offset)?;
        let len = usize::try_from(len.min(u64::from(self.sector_size))).ok()?;
        stored.get(..len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let sector_size = 0x100_u32;
        let uncompressed_size = 0x280_u64;
        let table = [0_u32, 1, 0];
        let mut out = vec![0_u8; sector_size as usize];
        out[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        out[4..8].copy_from_slice(&MAGIC_AUX.to_le_bytes());
        out[SECTOR_SIZE_AT..SECTOR_SIZE_AT + 4].copy_from_slice(&sector_size.to_le_bytes());
        out[UNCOMPRESSED_SIZE_AT..UNCOMPRESSED_SIZE_AT + 8]
            .copy_from_slice(&uncompressed_size.to_le_bytes());
        for (i, index) in table.iter().enumerate() {
            out[HEADER_LEN + i * 4..HEADER_LEN + i * 4 + 4].copy_from_slice(&index.to_le_bytes());
        }
        out.extend_from_slice(&[0xAA; 0x100]);
        out.extend_from_slice(&[0xBB; 0x100]);
        out
    }

    #[test]
    fn maps_sectors_to_stored_sectors() {
        let bytes = fixture();
        let wux = Wux::parse(&bytes).unwrap();
        assert_eq!(wux.sector_size, 0x100);
        assert_eq!(wux.uncompressed_size, 0x280);
        assert_eq!(wux.sector_count(), 3);
        assert_eq!(wux.stored_index(2), Some(0));
        assert_eq!(wux.sector(0), Some(&[0xAA_u8; 0x100][..]));
        assert_eq!(wux.sector(1), Some(&[0xBB_u8; 0x100][..]));
        assert_eq!(wux.sector(2), Some(&[0xAA_u8; 0x80][..]));
        assert_eq!(wux.sector(3), None);
        assert_eq!(wux.stored_sector(2), None);
        let read = wux.read(0x80, 0x100).unwrap();
        assert_eq!(&read[..0x80], &[0xAA; 0x80][..]);
        assert_eq!(&read[0x80..], &[0xBB; 0x80][..]);
        assert_eq!(wux.read(0x270, 0x10), Some(vec![0xAA; 0x10]));
        assert_eq!(wux.read(0x270, 0x11), None);
    }

    #[test]
    fn malformed_images_are_errors() {
        assert!(matches!(Wux::parse(b""), Err(WuxError::Truncated { .. })));
        let mut bytes = fixture();
        bytes[0] ^= 0xFF;
        assert!(matches!(Wux::parse(&bytes), Err(WuxError::BadMagic { .. })));
        let mut bytes = fixture();
        bytes[SECTOR_SIZE_AT..SECTOR_SIZE_AT + 4].copy_from_slice(&0x80_u32.to_le_bytes());
        assert!(matches!(
            Wux::parse(&bytes),
            Err(WuxError::BadSectorSize { .. })
        ));
        let bytes = fixture();
        assert!(matches!(
            Wux::parse(&bytes[..0x40]),
            Err(WuxError::Truncated { .. })
        ));
    }
}
