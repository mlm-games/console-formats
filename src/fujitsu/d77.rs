//! FM Towns floppy images (D77): the disk header, track offsets and sectors.
//!
//! Layout from Geartowns (`src/drive/floppy_image.cpp`, documented in its
//! `floppy.md`): a 0x2B0-byte header with a 17-byte name, the write-protect
//! byte at 0x1A (0x10 protected), the media type at 0x1B (0x00 2D, 0x10 2DD,
//! 0x20 2HD, 0x30 1D, 0x40 1DD), the disk size at 0x1C and 164 4-byte track
//! offsets at 0x20, all little-endian. Each track holds sectors with a 16-byte
//! header (C, H, R, N, sectors in track, density, deleted mark, status, five
//! reserved bytes, data size) followed by the data. Several disks can be
//! concatenated in one file.

use crate::common::bytes;

pub const HEADER_LEN: usize = 0x2B0;
pub const TRACKS: usize = 164;
pub const NAME_LEN: usize = 17;
pub const WRITE_PROTECT_AT: usize = 0x1A;
pub const MEDIA_AT: usize = 0x1B;
pub const SIZE_AT: usize = 0x1C;
pub const TRACK_OFFSETS_AT: usize = 0x20;
pub const WRITE_PROTECTED: u8 = 0x10;
pub const SECTOR_HEADER_LEN: usize = 0x10;
pub const MEDIA_TYPES: [u8; 5] = [0x00, 0x10, 0x20, 0x30, 0x40];
pub const DENSITY_MFM: u8 = 0x00;
pub const DENSITY_FM: u8 = 0x40;
pub const DELETED_MARK: u8 = 0x10;

const SECTOR_CYLINDER_AT: usize = 0x00;
const SECTOR_HEAD_AT: usize = 0x01;
const SECTOR_NUMBER_AT: usize = 0x02;
const SECTOR_SIZE_CODE_AT: usize = 0x03;
const SECTOR_COUNT_AT: usize = 0x04;
const SECTOR_DENSITY_AT: usize = 0x06;
const SECTOR_DELETED_AT: usize = 0x07;
const SECTOR_STATUS_AT: usize = 0x08;
const SECTOR_DATA_SIZE_AT: usize = 0x0E;

#[derive(Debug)]
pub enum D77Error {
    Truncated { at: usize },
    BadHeader { at: usize, detail: &'static str },
}

impl std::fmt::Display for D77Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the D77 image ends at {at:#x}"),
            Self::BadHeader { at, detail } => write!(f, "bad D77 header at {at:#x}: {detail}"),
        }
    }
}

impl std::error::Error for D77Error {}

#[derive(Debug, Clone, Copy)]
pub struct Sector<'a> {
    pub cylinder: u8,
    pub head: u8,
    pub number: u8,
    pub size_code: u8,
    pub sector_count: u16,
    pub density: u8,
    pub deleted: bool,
    pub status: u8,
    pub data: &'a [u8],
}

impl<'a> Sector<'a> {
    fn parse(src: &'a [u8], at: usize) -> Result<(Self, usize), D77Error> {
        let header = bytes::slice_at(src, at, SECTOR_HEADER_LEN).ok_or(D77Error::Truncated {
            at: at + SECTOR_HEADER_LEN,
        })?;
        let data_size = usize::from(bytes::le16_at(header, SECTOR_DATA_SIZE_AT).unwrap_or(0));
        let data_at = at + SECTOR_HEADER_LEN;
        let data = bytes::slice_at(src, data_at, data_size).ok_or(D77Error::Truncated {
            at: data_at + data_size,
        })?;
        Ok((
            Self {
                cylinder: header[SECTOR_CYLINDER_AT],
                head: header[SECTOR_HEAD_AT],
                number: header[SECTOR_NUMBER_AT],
                size_code: header[SECTOR_SIZE_CODE_AT],
                sector_count: bytes::le16_at(header, SECTOR_COUNT_AT).unwrap_or(0),
                density: header[SECTOR_DENSITY_AT],
                deleted: header[SECTOR_DELETED_AT] & DELETED_MARK != 0,
                status: header[SECTOR_STATUS_AT],
                data,
            },
            SECTOR_HEADER_LEN + data_size,
        ))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Disk<'a> {
    pub name: &'a [u8],
    pub write_protected: bool,
    pub media: u8,
    pub size: u32,
    src: &'a [u8],
}

impl<'a> Disk<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, D77Error> {
        let header = src
            .get(..HEADER_LEN)
            .ok_or(D77Error::Truncated { at: src.len() })?;
        let write_protect = header[WRITE_PROTECT_AT];
        if write_protect & !WRITE_PROTECTED != 0 {
            return Err(D77Error::BadHeader {
                at: WRITE_PROTECT_AT,
                detail: "unknown write-protect bits",
            });
        }
        let media = header[MEDIA_AT];
        if !MEDIA_TYPES.contains(&media) {
            return Err(D77Error::BadHeader {
                at: MEDIA_AT,
                detail: "unknown media type",
            });
        }
        let size = bytes::le32_at(header, SIZE_AT).ok_or(D77Error::Truncated { at: SIZE_AT })?;
        if size < HEADER_LEN as u32 || size as usize > src.len() {
            return Err(D77Error::BadHeader {
                at: SIZE_AT,
                detail: "disk size out of range",
            });
        }
        Ok(Self {
            name: &header[..NAME_LEN],
            write_protected: write_protect & WRITE_PROTECTED != 0,
            media,
            size,
            src: &src[..size as usize],
        })
    }

    /// The offset of a track in the image, if it is present.
    pub fn track_offset(&self, track: usize) -> Option<u32> {
        if track >= TRACKS {
            return None;
        }
        bytes::le32_at(self.src, TRACK_OFFSETS_AT + track * 4)
    }

    /// The sectors of a track, from its offset to the next present track.
    pub fn sectors(&self, track: usize) -> Result<Vec<Sector<'a>>, D77Error> {
        let start = self.track_offset(track).unwrap_or(0) as usize;
        if start == 0 {
            return Ok(Vec::new());
        }
        if start < HEADER_LEN || start >= self.src.len() {
            return Err(D77Error::BadHeader {
                at: TRACK_OFFSETS_AT + track * 4,
                detail: "track offset out of range",
            });
        }
        let end = ((track + 1)..TRACKS)
            .filter_map(|next| self.track_offset(next))
            .find(|&offset| offset != 0)
            .map(|offset| offset as usize)
            .unwrap_or(self.src.len());
        if end <= start || end > self.src.len() {
            return Err(D77Error::BadHeader {
                at: TRACK_OFFSETS_AT + track * 4,
                detail: "track run out of range",
            });
        }
        let mut out = Vec::new();
        let mut at = start;
        while at < end {
            let (sector, len) = Sector::parse(self.src, at)?;
            if at + len > end {
                return Err(D77Error::BadHeader {
                    at,
                    detail: "sector past its track",
                });
            }
            out.push(sector);
            at += len;
        }
        Ok(out)
    }
}

/// A D77 file, which may hold several disks back to back.
#[derive(Debug)]
pub struct Image<'a> {
    pub disks: Vec<Disk<'a>>,
}

impl<'a> Image<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, D77Error> {
        let mut disks = Vec::new();
        let mut at = 0;
        while at + HEADER_LEN <= src.len() {
            let disk = Disk::parse(&src[at..])?;
            let size = disk.size as usize;
            if size == 0 {
                break;
            }
            disks.push(disk);
            at += size;
        }
        Ok(Self { disks })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA_LEN: usize = 0x400;

    fn image() -> Vec<u8> {
        let sector_at = HEADER_LEN;
        let total = sector_at + SECTOR_HEADER_LEN + DATA_LEN;
        let mut out = vec![0_u8; total];
        out[..4].copy_from_slice(b"DISK");
        out[WRITE_PROTECT_AT] = WRITE_PROTECTED;
        out[MEDIA_AT] = 0x20;
        out[SIZE_AT..SIZE_AT + 4].copy_from_slice(&(total as u32).to_le_bytes());
        out[TRACK_OFFSETS_AT..TRACK_OFFSETS_AT + 4]
            .copy_from_slice(&(sector_at as u32).to_le_bytes());
        let header = sector_at;
        out[header] = 0;
        out[header + 1] = 0;
        out[header + 2] = 1;
        out[header + 3] = 3;
        out[header + SECTOR_COUNT_AT..header + SECTOR_COUNT_AT + 2]
            .copy_from_slice(&1_u16.to_le_bytes());
        out[header + SECTOR_DELETED_AT] = DELETED_MARK;
        out[header + SECTOR_DATA_SIZE_AT..header + SECTOR_DATA_SIZE_AT + 2]
            .copy_from_slice(&(DATA_LEN as u16).to_le_bytes());
        out[header + SECTOR_HEADER_LEN..header + SECTOR_HEADER_LEN + 4].copy_from_slice(b"DATA");
        out
    }

    #[test]
    fn reads_a_disk() {
        let bytes = image();
        let image = Image::parse(&bytes).unwrap();
        assert_eq!(image.disks.len(), 1);
        let disk = image.disks[0];
        assert_eq!(&disk.name[..4], b"DISK");
        assert!(disk.write_protected);
        assert_eq!(disk.media, 0x20);
        assert_eq!(disk.track_offset(0), Some(HEADER_LEN as u32));
        assert_eq!(disk.track_offset(1), Some(0));
        let sectors = disk.sectors(0).unwrap();
        assert_eq!(sectors.len(), 1);
        assert_eq!(sectors[0].number, 1);
        assert_eq!(sectors[0].size_code, 3);
        assert_eq!(sectors[0].sector_count, 1);
        assert!(sectors[0].deleted);
        assert_eq!(sectors[0].data.len(), DATA_LEN);
        assert_eq!(&sectors[0].data[..4], b"DATA");
        assert!(disk.sectors(1).unwrap().is_empty());
    }

    #[test]
    fn reads_concatenated_disks() {
        let one = image();
        let mut bytes = one.clone();
        bytes.extend_from_slice(&one);
        assert_eq!(Image::parse(&bytes).unwrap().disks.len(), 2);
    }

    #[test]
    fn malformed_images_are_errors() {
        assert!(matches!(Disk::parse(&[]), Err(D77Error::Truncated { .. })));
        let mut bytes = image();
        bytes[MEDIA_AT] = 0xFF;
        assert!(matches!(
            Disk::parse(&bytes),
            Err(D77Error::BadHeader { .. })
        ));
        let mut bytes = image();
        bytes[SIZE_AT..SIZE_AT + 4].copy_from_slice(&0xFFFF_u32.to_le_bytes());
        assert!(matches!(
            Disk::parse(&bytes),
            Err(D77Error::BadHeader { .. })
        ));
        let mut bytes = image();
        bytes[TRACK_OFFSETS_AT..TRACK_OFFSETS_AT + 4].copy_from_slice(&0x10_u32.to_le_bytes());
        let disk = Disk::parse(&bytes).unwrap();
        assert!(matches!(disk.sectors(0), Err(D77Error::BadHeader { .. })));
    }
}
