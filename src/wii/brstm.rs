//! BRSTM streamed audio (Wii): an `RSTM` header with a `HEAD` chunk carrying the stream
//! parameters and per-channel DSP-ADPCM coefficients, and a `DATA` chunk with the samples.
//!
//! Field offsets follow vgmstream's BRSTM reader (`src/meta/brstm.c`): BOM at 0x04, version at
//! 0x06, file size 0x08, header size 0x0C. Version 1 puts HEAD right after the header and INFO
//! at HEAD + 8; other versions take the HEAD offset from 0x10 and INFO sits at HEAD + 0x20.
//! INFO carries the codec at 0, loop flag 1, channels 2, sample rate 4, loop start 8, sample
//! count 0xC, audio data offset 0x10, interleave block size 0x18 and last block size 0x28.

use crate::common::audio::{self, Codec};
use crate::common::bytes;

const MAGIC: [u8; 4] = *b"RSTM";
const HEAD_MAGIC: [u8; 4] = *b"HEAD";
const INFO_STREAM_AT: usize = 0x0;
const COEF_COUNT: usize = 16;

#[derive(Debug)]
pub enum BrstmError {
    BadMagic { actual: [u8; 4] },
    Truncated { at: usize },
    BadByteOrder { actual: [u8; 2] },
    BadHeader { at: usize, detail: &'static str },
    UnsupportedCodec { codec: Codec },
}

impl std::fmt::Display for BrstmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(
                f,
                "not a BRSTM file: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::Truncated { at } => write!(f, "the BRSTM file ends at {at:#x}"),
            Self::BadByteOrder { actual } => write!(f, "unknown byte order mark {actual:02X?}"),
            Self::BadHeader { at, detail } => write!(f, "bad BRSTM header at {at:#x}: {detail}"),
            Self::UnsupportedCodec { codec } => {
                write!(f, "the BRSTM codec {codec:?} is not decoded yet")
            }
        }
    }
}

impl std::error::Error for BrstmError {}

#[derive(Debug)]
pub struct Info<'a> {
    pub codec: Codec,
    pub looped: bool,
    pub channels: u8,
    pub sample_rate: u16,
    pub loop_start: i32,
    pub samples: i32,
    pub block_size: u32,
    pub last_block_size: u32,
    /// Sixteen DSP-ADPCM coefficients per channel, empty for other codecs.
    pub coefs: Vec<[i16; COEF_COUNT]>,
    info: &'a [u8],
}

impl<'a> Info<'a> {
    pub fn raw(&self) -> &'a [u8] {
        self.info
    }
}

pub struct Brstm<'a> {
    pub info: Info<'a>,
    pub data: &'a [u8],
}

impl<'a> Brstm<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, BrstmError> {
        let magic = src.get(..4).ok_or(BrstmError::Truncated { at: 0 })?;
        if magic != &MAGIC[..] {
            return Err(BrstmError::BadMagic {
                actual: [magic[0], magic[1], magic[2], magic[3]],
            });
        }
        if src.len() < 0x10 {
            return Err(BrstmError::Truncated { at: 4 });
        }
        let order = [src[4], src[5]];
        if order != [0xFE, 0xFF] && order != [0xFF, 0xFE] {
            return Err(BrstmError::BadByteOrder { actual: order });
        }
        let big = order == [0xFE, 0xFF];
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
        let version = u16_at(6).ok_or(BrstmError::Truncated { at: 6 })?;
        let file_size = u32_at(8).ok_or(BrstmError::Truncated { at: 8 })? as usize;
        if file_size > src.len() {
            return Err(BrstmError::BadHeader {
                at: 8,
                detail: "file size past the end",
            });
        }
        let header_size = usize::from(u16_at(0xC).ok_or(BrstmError::Truncated { at: 0xC })?);
        let (head_at, info_at) = if version == 1 {
            (header_size, header_size + 8)
        } else {
            let head_at = u32_at(0x10).ok_or(BrstmError::Truncated { at: 0x10 })? as usize;
            (head_at, head_at + 0x20)
        };
        if bytes::slice_at(src, head_at, 4) != Some(&HEAD_MAGIC[..]) {
            return Err(BrstmError::BadHeader {
                at: head_at,
                detail: "missing HEAD chunk",
            });
        }
        let info_size = 0x2C;
        let info = bytes::slice_at(src, info_at, info_size)
            .ok_or(BrstmError::Truncated { at: info_at })?;
        let codec = Codec::from_id(info[INFO_STREAM_AT]);
        let looped = info[INFO_STREAM_AT + 1] != 0;
        let channels = info[INFO_STREAM_AT + 2];
        let read_u16 = |at: usize| {
            if big {
                bytes::be16_at(info, at)
            } else {
                bytes::le16_at(info, at)
            }
        };
        let read_u32 = |at: usize| {
            if big {
                bytes::be32_at(info, at)
            } else {
                bytes::le32_at(info, at)
            }
        };
        let sample_rate = read_u16(4).ok_or(BrstmError::Truncated { at: info_at + 4 })?;
        let loop_start = read_u32(8).unwrap_or(0) as i32;
        let samples = read_u32(0xC).unwrap_or(0) as i32;
        let data_at = read_u32(0x10).unwrap_or(0) as usize;
        let block_size = read_u32(0x18).unwrap_or(0);
        let last_block_size = read_u32(0x28).unwrap_or(0);
        let data = src.get(data_at..).ok_or(BrstmError::BadHeader {
            at: info_at + 0x10,
            detail: "audio data offset out of range",
        })?;
        let mut coefs = Vec::new();
        if codec == Codec::DspAdpcm {
            for channel in 0..usize::from(channels) {
                let coefs_at = if version == 1 {
                    head_at + 0x38 + channel * 0x30
                } else {
                    let part3 = u32_at(head_at + 0x1C)
                        .ok_or(BrstmError::Truncated { at: head_at + 0x1C })?
                        as usize;
                    let adpcm_field = head_at
                        .checked_add(8)
                        .and_then(|at| at.checked_add(part3))
                        .and_then(|at| at.checked_add(4 + channel * 8 + 4))
                        .ok_or(BrstmError::BadHeader {
                            at: head_at,
                            detail: "channel table out of range",
                        })?;
                    let adpcm_offset = u32_at(adpcm_field)
                        .ok_or(BrstmError::Truncated { at: adpcm_field })?
                        as usize;
                    head_at
                        .checked_add(8)
                        .and_then(|at| at.checked_add(adpcm_offset))
                        .and_then(|at| at.checked_add(8))
                        .ok_or(BrstmError::BadHeader {
                            at: head_at,
                            detail: "coefficient table out of range",
                        })?
                };
                if coefs_at >= src.len() {
                    return Err(BrstmError::Truncated { at: coefs_at });
                }
                let mut table = [0_i16; COEF_COUNT];
                for (index, slot) in table.iter_mut().enumerate() {
                    let at = coefs_at + index * 2;
                    let word = u16_at(at).ok_or(BrstmError::Truncated { at })?;
                    *slot = word as i16;
                }
                coefs.push(table);
            }
        }
        Ok(Self {
            info: Info {
                codec,
                looped,
                channels,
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

    /// Every channel's DSP-ADPCM frames decoded to s16 samples, trimmed to the
    /// sample count.
    pub fn decode(&self) -> Result<Vec<Vec<i16>>, BrstmError> {
        if self.info.codec != Codec::DspAdpcm {
            return Err(BrstmError::UnsupportedCodec {
                codec: self.info.codec,
            });
        }
        let samples = u32::try_from(self.info.samples).map_err(|_| BrstmError::BadHeader {
            at: INFO_STREAM_AT + 0xC,
            detail: "negative sample count",
        })?;
        let byte_count = audio::dsp_samples_to_bytes(samples).ok_or(BrstmError::BadHeader {
            at: INFO_STREAM_AT + 0xC,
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
        .ok_or(BrstmError::BadHeader {
            at: INFO_STREAM_AT + 0x18,
            detail: "channel data truncated",
        })?;
        Ok(split
            .iter()
            .enumerate()
            .map(|(index, data)| {
                let coefficients = self
                    .info
                    .coefs
                    .get(index)
                    .copied()
                    .unwrap_or([0; COEF_COUNT]);
                let mut pcm = audio::dsp_adpcm_decode(data, &coefficients);
                pcm.resize(samples as usize, 0);
                pcm
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(codec: u8) -> Vec<u8> {
        let header_size = 0x20_usize;
        let head_at = header_size;
        let info_at = head_at + 8;
        let data_at = 0x100_usize;
        let mut out = vec![0_u8; data_at + 8];
        out[0..4].copy_from_slice(&MAGIC);
        out[4..6].copy_from_slice(&[0xFE, 0xFF]);
        out[6..8].copy_from_slice(&1_u16.to_be_bytes());
        let size = out.len() as u32;
        out[8..12].copy_from_slice(&size.to_be_bytes());
        out[0xC..0xE].copy_from_slice(&(header_size as u16).to_be_bytes());
        out[0xE..0x10].copy_from_slice(&1_u16.to_be_bytes());
        out[head_at..head_at + 4].copy_from_slice(&HEAD_MAGIC);
        out[head_at + 4..head_at + 8].copy_from_slice(&8_u32.to_be_bytes());
        out[info_at] = codec;
        out[info_at + 2] = 1;
        out[info_at + 4..info_at + 6].copy_from_slice(&32000_u16.to_be_bytes());
        out[info_at + 0xC..info_at + 0x10].copy_from_slice(&14_u32.to_be_bytes());
        out[info_at + 0x10..info_at + 0x14].copy_from_slice(&(data_at as u32).to_be_bytes());
        out[info_at + 0x18..info_at + 0x1C].copy_from_slice(&8_u32.to_be_bytes());
        if codec == 2 {
            let coefs = head_at + 0x38;
            for index in 0..16 {
                let value = (index as i16) * 10;
                out[coefs + index * 2..coefs + index * 2 + 2].copy_from_slice(&value.to_be_bytes());
            }
        }
        for (index, byte) in out[data_at..].iter_mut().enumerate() {
            *byte = index as u8;
        }
        out
    }

    #[test]
    fn reads_stream_info() {
        let bytes = fixture(1);
        let brstm = Brstm::parse(&bytes).unwrap();
        assert_eq!(brstm.info.codec, Codec::Pcm16);
        assert_eq!(brstm.info.channels, 1);
        assert_eq!(brstm.info.sample_rate, 32000);
        assert_eq!(brstm.info.samples, 14);
        assert_eq!(brstm.info.block_size, 8);
        assert!(brstm.info.coefs.is_empty());
        assert_eq!(brstm.data.len(), 8);
        assert_eq!(brstm.data[0], 0);
    }

    #[test]
    fn reads_dsp_coefficients() {
        let bytes = fixture(2);
        let brstm = Brstm::parse(&bytes).unwrap();
        assert_eq!(brstm.info.codec, Codec::DspAdpcm);
        assert_eq!(brstm.info.coefs.len(), 1);
        assert_eq!(brstm.info.coefs[0][1], 10);
    }

    #[test]
    fn decodes_dsp_channels() {
        let bytes = fixture(2);
        let brstm = Brstm::parse(&bytes).unwrap();
        let pcm = brstm.decode().unwrap();
        assert_eq!(pcm.len(), 1);
        assert_eq!(pcm[0], [0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 7]);
        let bytes = fixture(1);
        let brstm = Brstm::parse(&bytes).unwrap();
        assert!(matches!(
            brstm.decode(),
            Err(BrstmError::UnsupportedCodec { .. })
        ));
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(
            Brstm::parse(b"RSTM"),
            Err(BrstmError::Truncated { .. })
        ));
        let mut bytes = fixture(1);
        bytes[0] = 0;
        assert!(matches!(
            Brstm::parse(&bytes),
            Err(BrstmError::BadMagic { .. })
        ));
        let mut bytes = fixture(1);
        bytes[4..6].copy_from_slice(&[0, 0]);
        assert!(matches!(
            Brstm::parse(&bytes),
            Err(BrstmError::BadByteOrder { .. })
        ));
        let mut bytes = fixture(1);
        let info_at = 0x28;
        bytes[info_at + 0x10..info_at + 0x14].copy_from_slice(&0xFFFF_u32.to_be_bytes());
        assert!(matches!(
            Brstm::parse(&bytes),
            Err(BrstmError::BadHeader { .. })
        ));
    }
}
