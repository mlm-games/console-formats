//! CD-i disc volume descriptors and directory records.
//!
//! Layout from Aaru's ISO 9660 CD-i extensions (`Structs/CDi.cs`,
//! `Consts/CDi.cs`): a CD-i disc uses an ISO 9660-shaped volume descriptor at
//! sector 16 whose identifier is `CD-I ` instead of `CD001`, with a volume
//! flags byte at 7, and directory records carrying a 12-byte CD-i system area
//! with group, owner, attributes and file number. All fields are big-endian.

use crate::common::bytes;

pub const SECTOR_SIZE: usize = 0x800;
pub const DESCRIPTOR_MAGIC: [u8; 5] = *b"CD-I ";
pub const DESCRIPTOR_LEN: usize = 0x800;

const FLAGS_AT: usize = 0x07;
const SYSTEM_ID_AT: usize = 0x08;
const SYSTEM_ID_LEN: usize = 32;
const VOLUME_ID_AT: usize = 0x28;
const VOLUME_ID_LEN: usize = 32;
const VOLUME_SPACE_SIZE_AT: usize = 0x54;
const VOLUME_SET_SIZE_AT: usize = 0x7A;
const VOLUME_SEQUENCE_AT: usize = 0x7E;
const LOGICAL_BLOCK_SIZE_AT: usize = 0x82;
const PATH_TABLE_SIZE_AT: usize = 0x88;
const PATH_TABLE_AT: usize = 0x94;
const VOLUME_SET_ID_AT: usize = 0xBE;
const PUBLISHER_AT: usize = 0x13E;
const PREPARER_AT: usize = 0x1BE;
const APPLICATION_AT: usize = 0x23E;
const ID_LEN: usize = 128;
const CREATION_AT: usize = 0x32D;
const MODIFICATION_AT: usize = 0x33E;
const DATE_LEN: usize = 16;

const RECORD_START_AT: usize = 0x06;
const RECORD_SIZE_AT: usize = 0x0E;
const RECORD_DATE_AT: usize = 0x12;
const RECORD_DATE_LEN: usize = 7;
const RECORD_FLAGS_AT: usize = 0x1A;
const RECORD_NAME_LEN_AT: usize = 0x21;
const RECORD_NAME_AT: usize = 0x22;
const SYSTEM_GROUP_AT: usize = 0;
const SYSTEM_OWNER_AT: usize = 2;
const SYSTEM_ATTRIBUTES_AT: usize = 4;
const SYSTEM_FILE_NO_AT: usize = 10;

pub const ATTRIBUTE_OWNER_READ: u16 = 1 << 0;
pub const ATTRIBUTE_OWNER_EXECUTE: u16 = 1 << 2;
pub const ATTRIBUTE_GROUP_READ: u16 = 1 << 4;
pub const ATTRIBUTE_GROUP_EXECUTE: u16 = 1 << 6;
pub const ATTRIBUTE_OTHER_READ: u16 = 1 << 8;
pub const ATTRIBUTE_OTHER_EXECUTE: u16 = 1 << 10;
pub const ATTRIBUTE_DIGITAL_AUDIO: u16 = 1 << 14;
pub const ATTRIBUTE_DIRECTORY: u16 = 1 << 15;
pub const FILE_FLAG_HIDDEN: u8 = 0x01;
pub const VOLUME_FLAG_NOT_ISO2375: u8 = 0x01;

#[derive(Debug)]
pub enum CdiError {
    Truncated { at: usize },
    BadMagic { actual: [u8; 5] },
    BadRecord { at: usize, detail: &'static str },
}

impl std::fmt::Display for CdiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the CD-i data ends at {at:#x}"),
            Self::BadMagic { actual } => write!(
                f,
                "not a CD-i volume descriptor: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::BadRecord { at, detail } => {
                write!(f, "bad CD-i directory record at {at:#x}: {detail}")
            }
        }
    }
}

impl std::error::Error for CdiError {}

#[derive(Debug, Clone, Copy)]
pub struct VolumeDescriptor<'a> {
    pub flags: u8,
    pub system_id: &'a [u8],
    pub volume_id: &'a [u8],
    pub volume_space_size: u32,
    pub volume_set_size: u16,
    pub volume_sequence_number: u16,
    pub logical_block_size: u16,
    pub path_table_size: u32,
    pub path_table_address: u32,
    pub volume_set_id: &'a [u8],
    pub publisher_id: &'a [u8],
    pub preparer_id: &'a [u8],
    pub application_id: &'a [u8],
    pub creation_date: &'a [u8],
    pub modification_date: &'a [u8],
}

impl<'a> VolumeDescriptor<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, CdiError> {
        let descriptor = src
            .get(..DESCRIPTOR_LEN)
            .ok_or(CdiError::Truncated { at: src.len() })?;
        let magic = descriptor.get(1..6).ok_or(CdiError::Truncated { at: 1 })?;
        if magic != &DESCRIPTOR_MAGIC[..] {
            return Err(CdiError::BadMagic {
                actual: [magic[0], magic[1], magic[2], magic[3], magic[4]],
            });
        }
        Ok(Self {
            flags: descriptor[FLAGS_AT],
            system_id: &descriptor[SYSTEM_ID_AT..SYSTEM_ID_AT + SYSTEM_ID_LEN],
            volume_id: &descriptor[VOLUME_ID_AT..VOLUME_ID_AT + VOLUME_ID_LEN],
            volume_space_size: bytes::be32_at(descriptor, VOLUME_SPACE_SIZE_AT).unwrap_or(0),
            volume_set_size: bytes::be16_at(descriptor, VOLUME_SET_SIZE_AT).unwrap_or(0),
            volume_sequence_number: bytes::be16_at(descriptor, VOLUME_SEQUENCE_AT).unwrap_or(0),
            logical_block_size: bytes::be16_at(descriptor, LOGICAL_BLOCK_SIZE_AT).unwrap_or(0),
            path_table_size: bytes::be32_at(descriptor, PATH_TABLE_SIZE_AT).unwrap_or(0),
            path_table_address: bytes::be32_at(descriptor, PATH_TABLE_AT).unwrap_or(0),
            volume_set_id: &descriptor[VOLUME_SET_ID_AT..VOLUME_SET_ID_AT + ID_LEN],
            publisher_id: &descriptor[PUBLISHER_AT..PUBLISHER_AT + ID_LEN],
            preparer_id: &descriptor[PREPARER_AT..PREPARER_AT + ID_LEN],
            application_id: &descriptor[APPLICATION_AT..APPLICATION_AT + ID_LEN],
            creation_date: &descriptor[CREATION_AT..CREATION_AT + DATE_LEN],
            modification_date: &descriptor[MODIFICATION_AT..MODIFICATION_AT + DATE_LEN],
        })
    }

    /// Whether escape sequences are ISO 2022 rather than ISO 2375.
    pub fn is_not_iso2375(&self) -> bool {
        self.flags & VOLUME_FLAG_NOT_ISO2375 != 0
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DirectoryRecord<'a> {
    /// The whole record, `length` bytes.
    pub record: &'a [u8],
    pub start_lbn: u32,
    pub size: u32,
    pub date: &'a [u8],
    pub flags: u8,
    pub name: &'a [u8],
    pub group: u16,
    pub owner: u16,
    pub attributes: u16,
    pub file_no: u8,
}

impl<'a> DirectoryRecord<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, CdiError> {
        let length = usize::from(*src.first().ok_or(CdiError::Truncated { at: 0 })?);
        if length == 0 {
            return Err(CdiError::BadRecord {
                at: 0,
                detail: "zero record length",
            });
        }
        let record = src
            .get(..length)
            .ok_or(CdiError::Truncated { at: src.len() })?;
        if length < RECORD_NAME_AT {
            return Err(CdiError::BadRecord {
                at: 0,
                detail: "record shorter than its fixed part",
            });
        }
        let name_len = usize::from(record[RECORD_NAME_LEN_AT]);
        let name = record
            .get(RECORD_NAME_AT..RECORD_NAME_AT + name_len)
            .ok_or(CdiError::BadRecord {
                at: RECORD_NAME_AT,
                detail: "name past the record",
            })?;
        let system = record.get(RECORD_NAME_AT + name_len..).unwrap_or(&[]);
        Ok(Self {
            record,
            start_lbn: bytes::be32_at(record, RECORD_START_AT).unwrap_or(0),
            size: bytes::be32_at(record, RECORD_SIZE_AT).unwrap_or(0),
            date: record
                .get(RECORD_DATE_AT..RECORD_DATE_AT + RECORD_DATE_LEN)
                .unwrap_or(&[]),
            flags: record[RECORD_FLAGS_AT],
            name,
            group: bytes::be16_at(system, SYSTEM_GROUP_AT).unwrap_or(0),
            owner: bytes::be16_at(system, SYSTEM_OWNER_AT).unwrap_or(0),
            attributes: bytes::be16_at(system, SYSTEM_ATTRIBUTES_AT).unwrap_or(0),
            file_no: system.get(SYSTEM_FILE_NO_AT).copied().unwrap_or(0),
        })
    }

    pub fn is_directory(&self) -> bool {
        self.attributes & ATTRIBUTE_DIRECTORY != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor() -> Vec<u8> {
        let mut out = vec![0_u8; DESCRIPTOR_LEN];
        out[0] = 1;
        out[1..6].copy_from_slice(&DESCRIPTOR_MAGIC);
        out[6] = 1;
        out[FLAGS_AT] = VOLUME_FLAG_NOT_ISO2375;
        out[8..15].copy_from_slice(b"CD-RTOS");
        out[VOLUME_ID_AT..VOLUME_ID_AT + 8].copy_from_slice(b"ACCESSPD");
        out[VOLUME_SPACE_SIZE_AT..VOLUME_SPACE_SIZE_AT + 4]
            .copy_from_slice(&0x1234_u32.to_be_bytes());
        out[VOLUME_SET_SIZE_AT..VOLUME_SET_SIZE_AT + 2].copy_from_slice(&1_u16.to_be_bytes());
        out[LOGICAL_BLOCK_SIZE_AT..LOGICAL_BLOCK_SIZE_AT + 2]
            .copy_from_slice(&(SECTOR_SIZE as u16).to_be_bytes());
        out[PATH_TABLE_SIZE_AT..PATH_TABLE_SIZE_AT + 4].copy_from_slice(&0x20_u32.to_be_bytes());
        out[PATH_TABLE_AT..PATH_TABLE_AT + 4].copy_from_slice(&0x18_u32.to_be_bytes());
        out
    }

    fn record() -> Vec<u8> {
        let mut out = vec![0_u8; 0x40];
        out[0] = 0x30;
        out[RECORD_START_AT..RECORD_START_AT + 4].copy_from_slice(&21_u32.to_be_bytes());
        out[RECORD_SIZE_AT..RECORD_SIZE_AT + 4].copy_from_slice(&0x800_u32.to_be_bytes());
        out[RECORD_DATE_AT] = 126;
        out[RECORD_FLAGS_AT] = FILE_FLAG_HIDDEN;
        out[RECORD_NAME_LEN_AT] = 3;
        out[RECORD_NAME_AT..RECORD_NAME_AT + 3].copy_from_slice(b"ABC");
        let system = RECORD_NAME_AT + 3;
        out[system + SYSTEM_GROUP_AT..system + SYSTEM_GROUP_AT + 2]
            .copy_from_slice(&1_u16.to_be_bytes());
        out[system + SYSTEM_OWNER_AT..system + SYSTEM_OWNER_AT + 2]
            .copy_from_slice(&2_u16.to_be_bytes());
        out[system + SYSTEM_ATTRIBUTES_AT..system + SYSTEM_ATTRIBUTES_AT + 2]
            .copy_from_slice(&(ATTRIBUTE_DIRECTORY | ATTRIBUTE_OWNER_READ).to_be_bytes());
        out[system + SYSTEM_FILE_NO_AT] = 7;
        out
    }

    #[test]
    fn reads_the_volume_descriptor() {
        let bytes = descriptor();
        let pvd = VolumeDescriptor::parse(&bytes).unwrap();
        assert_eq!(&pvd.system_id[..7], b"CD-RTOS");
        assert_eq!(&pvd.volume_id[..8], b"ACCESSPD");
        assert_eq!(pvd.volume_space_size, 0x1234);
        assert_eq!(pvd.volume_set_size, 1);
        assert_eq!(pvd.logical_block_size, SECTOR_SIZE as u16);
        assert_eq!(pvd.path_table_size, 0x20);
        assert_eq!(pvd.path_table_address, 0x18);
        assert!(pvd.is_not_iso2375());
    }

    #[test]
    fn reads_directory_records() {
        let bytes = record();
        let record = DirectoryRecord::parse(&bytes).unwrap();
        assert_eq!(record.record.len(), 0x30);
        assert_eq!(record.start_lbn, 21);
        assert_eq!(record.size, 0x800);
        assert_eq!(record.date[0], 126);
        assert_eq!(record.flags, FILE_FLAG_HIDDEN);
        assert_eq!(record.name, b"ABC");
        assert_eq!(record.group, 1);
        assert_eq!(record.owner, 2);
        assert_eq!(record.file_no, 7);
        assert!(record.is_directory());
        assert!(record.attributes & ATTRIBUTE_OWNER_READ != 0);
    }

    #[test]
    fn malformed_data_is_an_error() {
        assert!(matches!(
            VolumeDescriptor::parse(&[]),
            Err(CdiError::Truncated { .. })
        ));
        assert!(matches!(
            VolumeDescriptor::parse(&[0; DESCRIPTOR_LEN]),
            Err(CdiError::BadMagic { .. })
        ));
        assert!(matches!(
            DirectoryRecord::parse(&[0; 8]),
            Err(CdiError::BadRecord { .. })
        ));
        let mut short = record();
        short[0] = 0xFF;
        assert!(matches!(
            DirectoryRecord::parse(&short),
            Err(CdiError::Truncated { .. })
        ));
    }
}
