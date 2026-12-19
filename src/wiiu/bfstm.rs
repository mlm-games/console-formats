//! BFSTM streamed audio (Wii U and Switch NW4F): an `FSTM` header with a section table,
//! an `INFO` section carrying the stream parameters, and a `DATA` section with the samples.
//!
//! Field offsets follow vgmstream's BFSTM reader (`src/meta/bfstm.c`): BOM at 0x04,
//! header size at 0x06, version at 0x08, file size at 0x0C, section count at 0x10 and
//! 0x0C-byte section entries from 0x14 (id, offset, size). The INFO section carries the codec
//! at 0x20, loop flag 0x21, channels 0x22, region count 0x23, sample rate 0x24, loop start 0x28,
//! sample count 0x2C, interleave block size 0x34 and last block size 0x44; the channel table
//! offset is at 0x1C relative to INFO + 8, and DSP-ADPCM channels point at their coefficient
//! tables through it. Sample data starts 0x20 bytes into DATA. The region count is at INFO +
//! 0x23 and the REGN section (id 0x4003) holds 0x100-byte region entries from 0x20: the sample
//! range and, per channel, a 6-byte ADPCM history record.

use crate::common::audio;
use crate::common::bytes;

const MAGIC: [u8; 4] = *b"FSTM";
const INFO_MAGIC: [u8; 4] = *b"INFO";
const DATA_MAGIC: [u8; 4] = *b"DATA";
const HEADER_LEN: usize = 0x40;
const SECTION_ENTRY_LEN: usize = 0xC;
const SECTION_TABLE_AT: usize = 0x14;
const INFO_ID: u16 = 0x4000;
const DATA_ID: u16 = 0x4002;
const REGN_ID: u16 = 0x4003;
const REGN_MAGIC: [u8; 4] = *b"REGN";
const INFO_STREAM_AT: usize = 0x20;
const INFO_CHANNEL_TABLE_AT: usize = 0x1C;
const INFO_REGION_COUNT_AT: usize = INFO_STREAM_AT + 3;
const DATA_HEADER_LEN: usize = 0x20;
const REGION_HEADER_LEN: usize = 0x20;
const REGION_LEN: usize = 0x100;
const REGION_ADPCM_AT: usize = 0x08;
const REGION_CHANNEL_LEN: usize = 0x06;

pub use crate::common::audio::Codec;

#[derive(Debug)]
pub struct Info<'a> {
    pub codec: Codec,
    pub looped: bool,
    pub channels: u8,
    pub region_count: u8,
    pub sample_rate: u32,
    pub loop_start: u32,
    pub samples: u32,
    pub block_size: u32,
    pub last_block_size: u32,
    /// Sixteen DSP-ADPCM coefficients per channel, empty for other codecs.
    pub coefs: Vec<[i16; 16]>,
    /// The REGN regions, if the file has any.
    pub regions: Vec<Region>,
    info: &'a [u8],
}

#[derive(Debug, Clone, Copy)]
pub struct ChannelState {
    pub predictor: i16,
    pub history1: i16,
    pub history2: i16,
}

#[derive(Debug)]
pub struct Region {
    pub sample_start: i32,
    pub sample_end: i32,
    pub channels: Vec<ChannelState>,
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
    UnsupportedCodec {
        codec: Codec,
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
            Self::UnsupportedCodec { codec } => {
                write!(f, "the BFSTM codec {codec:?} is not decoded yet")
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
        SECTION_TABLE_AT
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
        let mut regn_at = None;
        for index in 0..section_count {
            let entry = SECTION_TABLE_AT + index * SECTION_ENTRY_LEN;
            let id = u16_at(entry).ok_or(BfstmError::Truncated { at: entry })?;
            let offset = u32_at(entry + 4).ok_or(BfstmError::Truncated { at: entry + 4 })? as usize;
            let size = u32_at(entry + 8).ok_or(BfstmError::Truncated { at: entry + 8 })? as usize;
            offset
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
                REGN_ID => regn_at = Some((offset, size)),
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
        let codec = Codec::from_id(info[INFO_STREAM_AT]);
        let looped = info[INFO_STREAM_AT + 1] != 0;
        let channels = info[INFO_STREAM_AT + 2];
        let region_count = info[INFO_REGION_COUNT_AT];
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
                    .and_then(|offset| channel_at.get(offset as usize..))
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
        let mut regions = Vec::new();
        if let Some((offset, size)) = regn_at {
            let section = bytes::slice_at(src, offset, size).ok_or(BfstmError::BadSection {
                id: REGN_ID,
                at: offset,
                detail: "REGN section out of range",
            })?;
            if section.get(..4) != Some(&REGN_MAGIC[..]) {
                return Err(BfstmError::BadSection {
                    id: REGN_ID,
                    at: offset,
                    detail: "missing REGN magic",
                });
            }
            let entries_len = usize::from(region_count).checked_mul(REGION_LEN).ok_or(
                BfstmError::BadSection {
                    id: REGN_ID,
                    at: offset,
                    detail: "region count overflows",
                },
            )?;
            let entries = bytes::slice_at(section, REGION_HEADER_LEN, entries_len).ok_or(
                BfstmError::BadSection {
                    id: REGN_ID,
                    at: offset,
                    detail: "region entries truncated",
                },
            )?;
            for entry in entries.chunks_exact(REGION_LEN) {
                let mut states = Vec::with_capacity(usize::from(channels));
                for channel in 0..usize::from(channels) {
                    let at = REGION_ADPCM_AT + channel * REGION_CHANNEL_LEN;
                    states.push(ChannelState {
                        predictor: read_16_at(entry, at, big).unwrap_or(0),
                        history1: read_16_at(entry, at + 2, big).unwrap_or(0),
                        history2: read_16_at(entry, at + 4, big).unwrap_or(0),
                    });
                }
                regions.push(Region {
                    sample_start: read_32_at(entry, 0, big).unwrap_or(0) as i32,
                    sample_end: read_32_at(entry, 4, big).unwrap_or(0) as i32,
                    channels: states,
                });
            }
        }
        Ok(Self {
            info: Info {
                codec,
                looped,
                channels,
                region_count,
                sample_rate,
                loop_start,
                samples,
                block_size,
                last_block_size,
                coefs,
                regions,
                info,
            },
            data,
        })
    }

    /// Every channel's DSP-ADPCM frames decoded to s16 samples, trimmed to the
    /// sample count.
    pub fn decode(&self) -> Result<Vec<Vec<i16>>, BfstmError> {
        if self.info.codec != Codec::DspAdpcm {
            return Err(BfstmError::UnsupportedCodec {
                codec: self.info.codec,
            });
        }
        let byte_count =
            audio::dsp_samples_to_bytes(self.info.samples).ok_or(BfstmError::BadHeader {
                at: 0,
                detail: "sample count overflows",
            })?;
        let channels = usize::from(self.info.channels);
        let stored = byte_count.checked_add(7).ok_or(BrstmError::BadHeader {
            at: 0,
            detail: "sample count overflows",
        })? & !7;
        let length = stored.checked_mul(channels).ok_or(BrstmError::BadHeader {
            at: 0,
            detail: "channel data overflows",
        })?;
        let split = audio::deinterleave(
            self.data,
            length,
            self.info.block_size as usize,
            channels,
            byte_count,
        )
        .ok_or(BfstmError::BadHeader {
            at: 0,
            detail: "channel data truncated",
        })?;
        Ok(split
            .iter()
            .enumerate()
            .map(|(index, data)| {
                let coefficients = self.info.coefs.get(index).copied().unwrap_or([0; 16]);
                let mut pcm = audio::dsp_adpcm_decode(data, &coefficients);
                pcm.resize(self.info.samples as usize, 0);
                pcm
            })
            .collect())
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
    const REGN_AT: usize = DATA_AT + DATA_SIZE;
    const REGN_SIZE: usize = 0x20 + 0x100;
    const CHANNEL_TABLE_OFFSET: usize = 0x80;

    fn fixture(codec: u8) -> Vec<u8> {
        let file_size = REGN_AT + REGN_SIZE;
        let mut out = vec![0_u8; file_size];
        out[0..4].copy_from_slice(&MAGIC);
        out[4..6].copy_from_slice(&[0xFE, 0xFF]);
        out[6..8].copy_from_slice(&(HEADER_LEN as u16).to_be_bytes());
        out[8..12].copy_from_slice(&0x0000_0400_u32.to_be_bytes());
        out[0xC..0x10].copy_from_slice(&(file_size as u32).to_be_bytes());
        out[0x10..0x12].copy_from_slice(&3_u16.to_be_bytes());
        let entry = SECTION_TABLE_AT;
        out[entry..entry + 2].copy_from_slice(&INFO_ID.to_be_bytes());
        out[entry + 4..entry + 8].copy_from_slice(&(INFO_AT as u32).to_be_bytes());
        out[entry + 8..entry + 12].copy_from_slice(&(INFO_SIZE as u32).to_be_bytes());
        let entry = SECTION_TABLE_AT + SECTION_ENTRY_LEN;
        out[entry..entry + 2].copy_from_slice(&DATA_ID.to_be_bytes());
        out[entry + 4..entry + 8].copy_from_slice(&(DATA_AT as u32).to_be_bytes());
        out[entry + 8..entry + 12].copy_from_slice(&(DATA_SIZE as u32).to_be_bytes());
        let entry = SECTION_TABLE_AT + 2 * SECTION_ENTRY_LEN;
        out[entry..entry + 2].copy_from_slice(&REGN_ID.to_be_bytes());
        out[entry + 4..entry + 8].copy_from_slice(&(REGN_AT as u32).to_be_bytes());
        out[entry + 8..entry + 12].copy_from_slice(&(REGN_SIZE as u32).to_be_bytes());
        out[INFO_AT..INFO_AT + 4].copy_from_slice(&INFO_MAGIC);
        out[INFO_AT + 4..INFO_AT + 8].copy_from_slice(&(INFO_SIZE as u32).to_be_bytes());
        let stream = INFO_AT + INFO_STREAM_AT;
        out[stream] = codec;
        out[stream + 2] = 1;
        out[stream + 3] = 1;
        out[stream + 4..stream + 8].copy_from_slice(&32000_u32.to_be_bytes());
        out[stream + 0xC..stream + 0x10].copy_from_slice(&14_u32.to_be_bytes());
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
        for (index, byte) in out[DATA_AT + DATA_HEADER_LEN..DATA_AT + DATA_SIZE]
            .iter_mut()
            .enumerate()
        {
            *byte = index as u8;
        }
        out[REGN_AT..REGN_AT + 4].copy_from_slice(&REGN_MAGIC);
        out[REGN_AT + 4..REGN_AT + 8].copy_from_slice(&(REGN_SIZE as u32).to_be_bytes());
        let region = REGN_AT + REGION_HEADER_LEN;
        out[region..region + 4].copy_from_slice(&0_u32.to_be_bytes());
        out[region + 4..region + 8].copy_from_slice(&15_u32.to_be_bytes());
        out[region + REGION_ADPCM_AT..region + REGION_ADPCM_AT + 2]
            .copy_from_slice(&1_i16.to_be_bytes());
        out[region + REGION_ADPCM_AT + 2..region + REGION_ADPCM_AT + 4]
            .copy_from_slice(&2_i16.to_be_bytes());
        out[region + REGION_ADPCM_AT + 4..region + REGION_ADPCM_AT + 6]
            .copy_from_slice(&3_i16.to_be_bytes());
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
        assert_eq!(bfstm.info.samples, 14);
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
    fn decodes_dsp_channels() {
        let bytes = fixture(2);
        let bfstm = Bfstm::parse(&bytes).unwrap();
        let pcm = bfstm.decode().unwrap();
        assert_eq!(pcm.len(), 1);
        assert_eq!(pcm[0], [0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 7]);
        let bytes = fixture(1);
        let bfstm = Bfstm::parse(&bytes).unwrap();
        assert!(matches!(
            bfstm.decode(),
            Err(BfstmError::UnsupportedCodec { .. })
        ));
    }

    #[test]
    fn reads_region_entries() {
        let bytes = fixture(2);
        let bfstm = Bfstm::parse(&bytes).unwrap();
        assert_eq!(bfstm.info.region_count, 1);
        assert_eq!(bfstm.info.regions.len(), 1);
        let region = &bfstm.info.regions[0];
        assert_eq!((region.sample_start, region.sample_end), (0, 15));
        assert_eq!(region.channels.len(), 1);
        assert_eq!(region.channels[0].predictor, 1);
        assert_eq!(region.channels[0].history1, 2);
        assert_eq!(region.channels[0].history2, 3);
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
