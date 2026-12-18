//! The NCSD container (3DS CCI cartridge images and NAND): an RSA-2048 signature, then a header
//! with up to eight NCCH partitions.
//!
//! Layout from 3dbrew's NCSD page: magic at 0x100, image size in media units at 0x104 (one
//! media unit is 0x200 bytes), media id at 0x108, partition FS type at 0x110, crypt type at
//! 0x118, the 8-entry offset/length table at 0x120 and the partition id table at 0x190.

use crate::common::bytes;

pub const MEDIA_UNIT: usize = 0x200;

const MAGIC: [u8; 4] = *b"NCSD";
const HEADER_LEN: usize = 0x200;
const PARTITION_COUNT: usize = 8;
const PARTITION_TABLE_AT: usize = 0x120;
const PARTITION_ID_TABLE_AT: usize = 0x190;

#[derive(Debug)]
pub enum NcsdError {
    BadMagic { actual: [u8; 4] },
    Truncated { at: usize },
    BadHeader { at: usize, detail: &'static str },
    BadPartition { index: usize, detail: &'static str },
}

impl std::fmt::Display for NcsdError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(
                f,
                "not an NCSD image: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::Truncated { at } => write!(f, "the NCSD image ends at {at:#x}"),
            Self::BadHeader { at, detail } => write!(f, "bad NCSD header at {at:#x}: {detail}"),
            Self::BadPartition { index, detail } => {
                write!(f, "bad NCSD partition {index}: {detail}")
            }
        }
    }
}

impl std::error::Error for NcsdError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Partition {
    pub index: usize,
    /// In media units.
    pub offset: u32,
    /// In media units.
    pub size: u32,
}

impl Partition {
    pub fn byte_range(&self) -> Option<(usize, usize)> {
        let start = (self.offset as usize).checked_mul(MEDIA_UNIT)?;
        let len = (self.size as usize).checked_mul(MEDIA_UNIT)?;
        Some((start, start.checked_add(len)?))
    }
}

#[derive(Debug)]
pub struct Ncsd<'a> {
    pub media_size: u32,
    pub media_id: u64,
    pub fs_type: u64,
    pub crypt_type: u64,
    pub partitions: [Option<Partition>; PARTITION_COUNT],
    pub partition_ids: [u64; PARTITION_COUNT],
    src: &'a [u8],
}

impl<'a> Ncsd<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, NcsdError> {
        if src.len() < HEADER_LEN {
            return Err(NcsdError::Truncated { at: 0 });
        }
        let magic = [src[0x100], src[0x101], src[0x102], src[0x103]];
        if magic != MAGIC {
            return Err(NcsdError::BadMagic { actual: magic });
        }
        let media_size = bytes::be32_at(src, 0x104).ok_or(NcsdError::Truncated { at: 0x104 })?;
        let media_id = bytes::be64_at(src, 0x108).ok_or(NcsdError::Truncated { at: 0x108 })?;
        let fs_type = bytes::be64_at(src, 0x110).ok_or(NcsdError::Truncated { at: 0x110 })?;
        let crypt_type = bytes::be64_at(src, 0x118).ok_or(NcsdError::Truncated { at: 0x118 })?;
        let mut partitions = [None; PARTITION_COUNT];
        for index in 0..PARTITION_COUNT {
            let at = PARTITION_TABLE_AT + index * 8;
            let offset = bytes::be32_at(src, at).ok_or(NcsdError::Truncated { at })?;
            let size = bytes::be32_at(src, at + 4).ok_or(NcsdError::Truncated { at: at + 4 })?;
            if size == 0 {
                continue;
            }
            offset
                .checked_add(size)
                .filter(|&end| end <= media_size)
                .ok_or(NcsdError::BadPartition {
                    index,
                    detail: "partition past the image size",
                })?;
            partitions[index] = Some(Partition {
                index,
                offset,
                size,
            });
        }
        let mut partition_ids = [0_u64; PARTITION_COUNT];
        for (index, slot) in partition_ids.iter_mut().enumerate() {
            let at = PARTITION_ID_TABLE_AT + index * 8;
            *slot = bytes::be64_at(src, at).ok_or(NcsdError::Truncated { at })?;
        }
        Ok(Self {
            media_size,
            media_id,
            fs_type,
            crypt_type,
            partitions,
            partition_ids,
            src,
        })
    }

    pub fn src(&self) -> &'a [u8] {
        self.src
    }

    pub fn partition(&self, index: usize) -> Option<&'a [u8]> {
        let partition = self.partitions.get(index).copied().flatten()?;
        let (start, end) = partition.byte_range()?;
        self.src.get(start..end)
    }

    pub fn partitions(&self) -> impl Iterator<Item = Partition> + '_ {
        self.partitions.iter().flatten().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn fixture() -> Vec<u8> {
        let partition_at = 1_u32;
        let partition_size = 4_u32;
        let total = ((partition_at + partition_size) as usize) * MEDIA_UNIT;
        let mut out = vec![0_u8; total];
        out[0x100..0x104].copy_from_slice(&MAGIC);
        out[0x104..0x108].copy_from_slice(&(total as u32 / MEDIA_UNIT as u32).to_be_bytes());
        out[0x108..0x110].copy_from_slice(&0x0004_0000_1234_5678_u64.to_be_bytes());
        out[0x110..0x118].copy_from_slice(&1_u64.to_be_bytes());
        out[0x118..0x120].copy_from_slice(&0x0101_0101_0101_0101_u64.to_be_bytes());
        out[0x120..0x124].copy_from_slice(&partition_at.to_be_bytes());
        out[0x124..0x128].copy_from_slice(&partition_size.to_be_bytes());
        out[0x190..0x198].copy_from_slice(&0x0004_0000_0000_0102_u64.to_be_bytes());
        out[0x200] = 0xAB;
        out
    }

    #[test]
    fn reads_partitions() {
        let bytes = fixture();
        let ncsd = Ncsd::parse(&bytes).unwrap();
        assert_eq!(ncsd.media_id, 0x0004_0000_1234_5678);
        assert_eq!(ncsd.fs_type, 1);
        assert_eq!(ncsd.partitions().count(), 1);
        let partition = ncsd.partition(0).unwrap();
        assert_eq!(partition.len(), 4 * MEDIA_UNIT);
        assert_eq!(partition[0], 0xAB);
        assert_eq!(ncsd.partition_ids[0], 0x0004_0000_0000_0102);
        assert!(ncsd.partition(1).is_none());
    }

    #[test]
    fn malformed_images_are_errors() {
        assert!(matches!(
            Ncsd::parse(&[0; 8]),
            Err(NcsdError::Truncated { .. })
        ));
        let mut bytes = fixture();
        bytes[0x100] = 0;
        assert!(matches!(
            Ncsd::parse(&bytes),
            Err(NcsdError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        bytes[0x124..0x128].copy_from_slice(&0xFF_u32.to_be_bytes());
        assert!(matches!(
            Ncsd::parse(&bytes),
            Err(NcsdError::BadPartition { .. })
        ));
    }
}
