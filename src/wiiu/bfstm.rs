//! BFSTM streamed audio (Wii U and Switch NW4F): an `FSTM` header with a section table,
//! an `INFO` section carrying the stream parameters, and a `DATA` section with the samples.
//!
//! Field offsets follow vgmstream's BFSTM reader (`src/meta/bfstm.c`): BOM at 0x04,
//! header size at 0x06, version at 0x08, file size at 0x0C, section count at 0x10 and
//! 0x0C-byte section entries from 0x14 (id, offset, size). The INFO section carries the codec
//! at 0x20, loop flag 0x21, channels 0x22, region count 0x23, sample rate 0x24, loop start 0x28,
//! sample count 0x2C, interleave block size 0x34 and last block size 0x44; the channel table
//! offset is at 0x1C relative to INFO + 8, and DSP-ADPCM channels point at their coefficient
//! tables through it. Sample data starts 0x20 bytes into DATA.

use crate::common::bytes;

const MAGIC: [u8; 4] = *b"FSTM";
const INFO_MAGIC: [u8; 4] = *b"INFO";
const DATA_MAGIC: [u8; 4] = *b"DATA";
const HEADER_LEN: usize = 0x40;
const SECTION_ENTRY_LEN: usize = 0xC;
const SECTION_TABLE_AT: usize = 0x14;
const INFO_ID: u16 = 0x4000;
const DATA_ID: u16 = 0x4002;
const INFO_STREAM_AT: usize = 0x20;
const INFO_CHANNEL_TABLE_AT: usize = 0x1C;
const DATA_HEADER_LEN: usize = 0x20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Pcm8,
    Pcm16,
    DspAdpcm,
    Other(u8),
}

#[derive(Debug)]
pub struct Info<'a> {
    pub codec: Codec,
    pub looped: bool,
    pub channels: u8,
    pub regions: u8,
    pub sample_rate: u32,
    pub loop_start: u32,
    pub samples: u32,
    pub block_size: u32,
    pub last_block_size: u32,
    /// Sixteen DSP-ADPCM coefficients per channel, empty for other codecs.
    pub coefs: Vec<[i16; 16]>,
    info: &'a [u8],
}

#[derive(Debug)]
pub enum BfstmError {
    BadMagic {
        actual: [u8; 4],
    },
    Truncated {
        at: usize,
    },
    BadByteOrder {
        actual: [u8; 2],
    },
    BadHeader {
        at: usize,
        detail: &'static str,
    },
    BadSection {
        id: u16,
        at: usize,
        detail: &'static str,
    },
}

impl std::fmt::Display for BfstmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(
                f,
                "not a BFSTM file: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::Truncated { at } => write!(f, "the BFSTM file ends at {at:#x}"),
            Self::BadByteOrder { actual } => write!(f, "unknown byte order mark {actual:02X?}"),
            Self::BadHeader { at, detail } => write!(f, "bad BFSTM header at {at:#x}: {detail}"),
            Self::BadSection { id, at, detail } => {
                write!(f, "bad BFSTM section {id:#06x} at {at:#x}: {detail}")
            }
        }
    }
}

impl std::error::Error for BfstmError {}

pub struct Bfstm<'a> {
    pub info: Info<'a>,
    pub data: &'a [u8],
}

impl<'a> Bfstm<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, BfstmError> {
        let magic = src.get(..4).ok_or(BfstmError::Truncated { at: 0 })?;
        if magic != &MAGIC[..] {
            return Err(BfstmError::BadMagic {
                actual: [magic[0], magic[1], magic[2], magic[3]],
            });
        }
        if src.len() < HEADER_LEN {
            return Err(BfstmError::Truncated { at: 4 });
        }
        let order = [src[4], src[5]];
        let big = match order {
            [0xFE, 0xFF] => true,
            [0xFF, 0xFE] => false,
            actual => return Err(BfstmError::BadByteOrder { actual }),
        };
        let u16_at = |at: usize| {
            if big {
                bytes::be16_at(src, at)
            } else {
                bytes::le16_at(src, at)
            }
        };
        let u32_at = |at: usize| {
            if big {
                bytes::be32_at(src, at)
            } else {
                bytes::le32_at(src, at)
            }
        };
        let header_size = usize::from(u16_at(6).ok_or(BfstmError::Truncated { at: 6 })?);
        if header_size < SECTION_TABLE_AT || header_size > src.len() {
            return Err(BfstmError::BadHeader {
                at: 6,
                detail: "header size out of range",
            });
        }
        let file_size = u32_at(0xC).ok_or(BfstmError::Truncated { at: 0xC })? as usize;
        if file_size > src.len() {
            return Err(BfstmError::BadHeader {
                at: 0xC,
                detail: "file size past the end",
            });
        }
        let section_count = usize::from(u16_at(0x10).ok_or(BfstmError::Truncated { at: 0x10 })?);
        let table_end = SECTION_TABLE_AT
            .checked_add(section_count.checked_mul(SECTION_ENTRY_LEN).ok_or(
                BfstmError::BadHeader {
                    at: 0x10,
                    detail: "section table overflow",
                },
            )?)
            .filter(|&end| end <= header_size)
            .ok_or(BfstmError::BadHeader {
                at: 0x10,
                detail: "section table past the header",
            })?;
        let mut info_at = None;
        let mut data_at = None;
        for index in 0..section_count {
            let entry = SECTION_TABLE_AT + index * SECTION_ENTRY_LEN;
            let id = u16_at(entry).ok_or(BfstmError::Truncated { at: entry })?;
            let offset = u32_at(entry + 4).ok_or(BfstmError::Truncated { at: entry + 4 })? as usize;
            let size = u32_at(entry + 8).ok_or(BfstmError::Truncated { at: entry + 8 })? as usize;
            let range = offset
                .checked_add(size)
                .filter(|&end| end <= file_size)
                .ok_or(BfstmError::BadSection {
                    id,
                    at: entry,
                    detail: "section past the end",
                })?;
            match id {
                INFO_ID => info_at = Some((offset, size)),
                DATA_ID => data_at = Some((offset, size)),
                _ => {}
            }
        }
        let (info_offset, info_size) = info_at.ok_or(BfstmError::BadHeader {
            at: SECTION_TABLE_AT,
            detail: "no INFO section",
        })?;
        let (data_offset, data_size) = data_at.ok_or(BfstmError::BadHeader {
            at: SECTION_TABLE_AT,
            detail: "no DATA section",
        })?;
        let info = bytes::slice_at(src, info_offset, info_size).ok_or(BfstmError::BadSection {
            id: INFO_ID,
            at: info_offset,
            detail: "INFO section out of range",
        })?;
        if info.get(..4) != Some(&INFO_MAGIC[..]) {
            return Err(BfstmError::BadSection {
                id: INFO_ID,
                at: info_offset,
                detail: "missing INFO magic",
            });
        }
        if info_size < INFO_STREAM_AT + 0x28 {
            return Err(BfstmError::BadSection {
                id: INFO_ID,
                at: info_offset,
                detail: "stream info truncated",
            });
        }
        let codec_byte = info[INFO_STREAM_AT];
        let codec = match codec_byte {
            0 => Codec::Pcm8,
            1 => Codec::Pcm16,
            2 => Codec::DspAdpcm,
            other => Codec::Other(other),
        };
        let looped = info[INFO_STREAM_AT + 1] != 0;
        let channels = info[INFO_STREAM_AT + 2];
        let regions = info[INFO_STREAM_AT + 3];
        let read_u32 = |at: usize| {
            if big {
                bytes::be32_at(info, at)
            } else {
                bytes::le32_at(info, at)
            }
        };
        let sample_rate = read_u32(INFO_STREAM_AT + 4).ok_or(BfstmError::BadSection {
            id: INFO_ID,
            at: info_offset,
            detail: "sample rate truncated",
        })?;
        let loop_start = read_u32(INFO_STREAM_AT + 8).unwrap_or(0);
        let samples = read_u32(INFO_STREAM_AT + 0xC).unwrap_or(0);
        let block_size = read_u32(INFO_STREAM_AT + 0x14).unwrap_or(0);
        let last_block_size = read_u32(INFO_STREAM_AT + 0x24).unwrap_or(0);
        let mut coefs = Vec::new();
        if codec == Codec::DspAdpcm {
            let channel_table = read_u32(INFO_CHANNEL_TABLE_AT)
                .and_then(|offset| 8_usize.checked_add(offset as usize))
                .and_then(|at| info.get(at..))
                .ok_or(BfstmError::BadSection {
                    id: INFO_ID,
                    at: info_offset,
                    detail: "channel table out of range",
                })?;
            for channel in 0..usize::from(channels) {
                let field_at = 8 + channel * 8;
                let channel_at = read_32_at(channel_table, field_at, big)
                    .and_then(|offset| channel_table.get(offset as usize..))
                    .ok_or(BfstmError::BadSection {
                        id: INFO_ID,
                        at: info_offset,
                        detail: "channel info out of range",
                    })?;
                let coefs_at = read_32_at(channel_at, 4, big)
                    .and_then(|offset| 4_usize.checked_add(offset as usize))
                    .and_then(|at| channel_at.get(at..))
                    .ok_or(BfstmError::BadSection {
                        id: INFO_ID,
                        at: info_offset,
                        detail: "channel coefficients out of range",
                    })?;
                let mut table = [0_i16; 16];
                for (index, slot) in table.iter_mut().enumerate() {
                    *slot = read_16_at(coefs_at, index * 2, big).ok_or(BfstmError::BadSection {
                        id: INFO_ID,
                        at: info_offset,
                        detail: "channel coefficients truncated",
                    })?;
                }
                coefs.push(table);
            }
        }
        let data_section =
            bytes::slice_at(src, data_offset, data_size).ok_or(BfstmError::BadSection {
                id: DATA_ID,
                at: data_offset,
                detail: "DATA section out of range",
            })?;
        if data_section.get(..4) != Some(&DATA_MAGIC[..]) {
            return Err(BfstmError::BadSection {
                id: DATA_ID,
                at: data_offset,
                detail: "missing DATA magic",
            });
        }
        let data = data_section
            .get(DATA_HEADER_LEN..)
            .ok_or(BfstmError::BadSection {
                id: DATA_ID,
                at: data_offset,
                detail: "DATA header truncated",
            })?;
        Ok(Self {
            info: Info {
                codec,
                looped,
                channels,
                regions,
                sample_rate,
                loop_start,
                samples,
                block_size,
                last_block_size,
                coefs,
                info,
            },
            data,
        })
    }
}

impl<'a> Info<'a> {
    pub fn raw(&self) -> &'a [u8] {
        self.info
    }
}

fn read_32_at(src: &[u8], at: usize, big: bool) -> Option<u32> {
    if big {
        bytes::be32_at(src, at)
    } else {
        bytes::le32_at(src, at)
    }
}

fn read_16_at(src: &[u8], at: usize, big: bool) -> Option<i16> {
    let word = if big {
        bytes::be16_at(src, at)
    } else {
        bytes::le16_at(src, at)
    };
    word.map(|value| value as i16)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO_AT: usize = 0x40;
    const INFO_SIZE: usize = 0x100;
    const DATA_AT: usize = INFO_AT + INFO_SIZE;
    const DATA_SIZE: usize = 0x30;
    const CHANNEL_TABLE_OFFSET: usize = 0x80;

    fn fixture(codec: u8) -> Vec<u8> {
        let file_size = DATA_AT + DATA_SIZE;
        let mut out = vec![0_u8; file_size];
        out[0..4].copy_from_slice(&MAGIC);
        out[4..6].copy_from_slice(&[0xFE, 0xFF]);
        out[6..8].copy_from_slice(&(HEADER_LEN as u16).to_be_bytes());
        out[8..12].copy_from_slice(&0x0000_0400_u32.to_be_bytes());
        out[0xC..0x10].copy_from_slice(&(file_size as u32).to_be_bytes());
        out[0x10..0x12].copy_from_slice(&2_u16.to_be_bytes());
        let entry = SECTION_TABLE_AT;
        out[entry..entry + 2].copy_from_slice(&INFO_ID.to_be_bytes());
        out[entry + 4..entry + 8].copy_from_slice(&(INFO_AT as u32).to_be_bytes());
        out[entry + 8..entry + 12].copy_from_slice(&(INFO_SIZE as u32).to_be_bytes());
        let entry = SECTION_TABLE_AT + SECTION_ENTRY_LEN;
        out[entry..entry + 2].copy_from_slice(&DATA_ID.to_be_bytes());
        out[entry + 4..entry + 8].copy_from_slice(&(DATA_AT as u32).to_be_bytes());
        out[entry + 8..entry + 12].copy_from_slice(&(DATA_SIZE as u32).to_be_bytes());
        out[INFO_AT..INFO_AT + 4].copy_from_slice(&INFO_MAGIC);
        out[INFO_AT + 4..INFO_AT + 8].copy_from_slice(&(INFO_SIZE as u32).to_be_bytes());
        let stream = INFO_AT + INFO_STREAM_AT;
        out[stream] = codec;
        out[stream + 2] = 1;
        out[stream + 4..stream + 8].copy_from_slice(&32000_u32.to_be_bytes());
        out[stream + 0xC..stream + 0x10].copy_from_slice(&4_u32.to_be_bytes());
        out[stream + 0x14..stream + 0x18].copy_from_slice(&8_u32.to_be_bytes());
        if codec == 2 {
            let table = INFO_AT + 8 + CHANNEL_TABLE_OFFSET;
            out[INFO_AT + INFO_CHANNEL_TABLE_AT..INFO_AT + INFO_CHANNEL_TABLE_AT + 4]
                .copy_from_slice(&(CHANNEL_TABLE_OFFSET as u32).to_be_bytes());
            out[table + 8..table + 12].copy_from_slice(&0x10_u32.to_be_bytes());
            let record = table + 0x10;
            out[record + 4..record + 8].copy_from_slice(&8_u32.to_be_bytes());
            let coefs = record + 8;
            for index in 0..16 {
                let value = (index as i16) * 10;
                out[coefs + index * 2..coefs + index * 2 + 2].copy_from_slice(&value.to_be_bytes());
            }
        }
        out[DATA_AT..DATA_AT + 4].copy_from_slice(&DATA_MAGIC);
        out[DATA_AT + 4..DATA_AT + 8].copy_from_slice(&(DATA_SIZE as u32).to_be_bytes());
        for (index, byte) in out[DATA_AT + DATA_HEADER_LEN..].iter_mut().enumerate() {
            *byte = index as u8;
        }
        out
    }

    #[test]
    fn reads_stream_info() {
        let bytes = fixture(1);
        let bfstm = Bfstm::parse(&bytes).unwrap();
        assert_eq!(bfstm.info.codec, Codec::Pcm16);
        assert!(!bfstm.info.looped);
        assert_eq!(bfstm.info.channels, 1);
        assert_eq!(bfstm.info.sample_rate, 32000);
        assert_eq!(bfstm.info.samples, 4);
        assert_eq!(bfstm.info.block_size, 8);
        assert!(bfstm.info.coefs.is_empty());
        assert_eq!(bfstm.data.len(), DATA_SIZE - DATA_HEADER_LEN);
        assert_eq!(bfstm.data[0], 0);
    }

    #[test]
    fn reads_dsp_channel_coefficients() {
        let bytes = fixture(2);
        let bfstm = Bfstm::parse(&bytes).unwrap();
        assert_eq!(bfstm.info.codec, Codec::DspAdpcm);
        assert_eq!(bfstm.info.coefs.len(), 1);
        assert_eq!(bfstm.info.coefs[0][1], 10);
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(
            Bfstm::parse(b"FSTM"),
            Err(BfstmError::Truncated { .. })
        ));
        let mut bytes = fixture(1);
        bytes[0] = 0;
        assert!(matches!(
            Bfstm::parse(&bytes),
            Err(BfstmError::BadMagic { .. })
        ));
        let mut bytes = fixture(1);
        bytes[4..6].copy_from_slice(&[0, 0]);
        assert!(matches!(
            Bfstm::parse(&bytes),
            Err(BfstmError::BadByteOrder { .. })
        ));
        let mut bytes = fixture(1);
        let entry = SECTION_TABLE_AT;
        bytes[entry + 4..entry + 8].copy_from_slice(&0xFFFF_u32.to_be_bytes());
        assert!(matches!(
            Bfstm::parse(&bytes),
            Err(BfstmError::BadSection { .. })
        ));
    }
}
