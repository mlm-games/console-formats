//! DSP audio files (GameCube and Wii): the ADPCM header and frames.
//!
//! Layout from VGAudio's DSP reader (`DspReader`, `DspStructure`): a 0x60-byte
//! header per channel, the first carrying the sample and nibble counts, the
//! sample rate, loop flag, format, start/end/current addresses, the channel
//! count at 0x4A and frames per interleave at 0x4C, and each channel's
//! coefficients at 0x1C, gain at 0x3C, start context at 0x3E and loop context
//! at 0x44. The frames follow the headers; with more than one channel they are
//! interleaved in blocks of `frames_per_interleave` 8-byte frames.

use crate::common::audio::{self, DspHistory};
use crate::common::bytes;

pub const HEADER_LEN: usize = 0x60;
const COEFFICIENTS_AT: usize = 0x1C;
const GAIN_AT: usize = 0x3C;
const START_CONTEXT_AT: usize = 0x3E;
const LOOP_CONTEXT_AT: usize = 0x44;
const CHANNEL_COUNT_AT: usize = 0x4A;
const FRAMES_PER_INTERLEAVE_AT: usize = 0x4C;
const FRAME_LEN: usize = 8;
const SAMPLES_PER_FRAME: usize = 14;

#[derive(Debug)]
pub enum DspError {
    Truncated { at: usize },
    BadHeader { at: usize, detail: &'static str },
}

impl std::fmt::Display for DspError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the DSP file ends at {at:#x}"),
            Self::BadHeader { at, detail } => write!(f, "bad DSP header at {at:#x}: {detail}"),
        }
    }
}

impl std::error::Error for DspError {}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AdpcmContext {
    pub predictor_scale: i16,
    pub history1: i16,
    pub history2: i16,
}

impl AdpcmContext {
    fn parse(src: &[u8], at: usize) -> Result<Self, DspError> {
        Ok(Self {
            predictor_scale: bytes::be16_at(src, at).ok_or(DspError::Truncated { at })? as i16,
            history1: bytes::be16_at(src, at + 2).ok_or(DspError::Truncated { at: at + 2 })? as i16,
            history2: bytes::be16_at(src, at + 4).ok_or(DspError::Truncated { at: at + 4 })? as i16,
        })
    }
}

#[derive(Debug)]
pub struct DspChannel {
    pub coefficients: [i16; 16],
    pub gain: i16,
    pub start: AdpcmContext,
    pub loop_context: AdpcmContext,
}

#[derive(Debug)]
pub struct Dsp<'a> {
    pub sample_count: u32,
    pub nibble_count: u32,
    pub sample_rate: u32,
    pub looping: bool,
    pub format: u16,
    pub start_address: u32,
    pub end_address: u32,
    pub current_address: u32,
    pub channels: Vec<DspChannel>,
    data: &'a [u8],
    interleave: usize,
}

impl<'a> Dsp<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, DspError> {
        let sample_count = bytes::be32_at(src, 0).ok_or(DspError::Truncated { at: 0 })?;
        let nibble_count = bytes::be32_at(src, 4).ok_or(DspError::Truncated { at: 4 })?;
        let sample_rate = bytes::be32_at(src, 8).ok_or(DspError::Truncated { at: 8 })?;
        let looping = bytes::be16_at(src, 0x0C).ok_or(DspError::Truncated { at: 0x0C })? == 1;
        let format = bytes::be16_at(src, 0x0E).ok_or(DspError::Truncated { at: 0x0E })?;
        let start_address = bytes::be32_at(src, 0x10).ok_or(DspError::Truncated { at: 0x10 })?;
        let end_address = bytes::be32_at(src, 0x14).ok_or(DspError::Truncated { at: 0x14 })?;
        let current_address = bytes::be32_at(src, 0x18).ok_or(DspError::Truncated { at: 0x18 })?;
        let channel_count = bytes::be16_at(src, CHANNEL_COUNT_AT).ok_or(DspError::Truncated {
            at: CHANNEL_COUNT_AT,
        })? as i16;
        let channel_count = if channel_count < 1 {
            1
        } else {
            channel_count as usize
        };
        let frames_per_interleave =
            bytes::be16_at(src, FRAMES_PER_INTERLEAVE_AT).ok_or(DspError::Truncated {
                at: FRAMES_PER_INTERLEAVE_AT,
            })?;
        let headers_len = channel_count
            .checked_mul(HEADER_LEN)
            .ok_or(DspError::BadHeader {
                at: CHANNEL_COUNT_AT,
                detail: "channel count overflows",
            })?;
        if src.len() < headers_len {
            return Err(DspError::Truncated { at: src.len() });
        }
        let mut channels = Vec::with_capacity(channel_count);
        for channel in 0..channel_count {
            let at = channel * HEADER_LEN;
            let mut coefficients = [0_i16; 16];
            for (index, slot) in coefficients.iter_mut().enumerate() {
                let field = at + COEFFICIENTS_AT + index * 2;
                *slot = bytes::be16_at(src, field).ok_or(DspError::Truncated { at: field })? as i16;
            }
            channels.push(DspChannel {
                coefficients,
                gain: bytes::be16_at(src, at + GAIN_AT)
                    .ok_or(DspError::Truncated { at: at + GAIN_AT })? as i16,
                start: AdpcmContext::parse(src, at + START_CONTEXT_AT)?,
                loop_context: AdpcmContext::parse(src, at + LOOP_CONTEXT_AT)?,
            });
        }
        let interleave = usize::from(frames_per_interleave) * FRAME_LEN;
        let data = src
            .get(headers_len..)
            .ok_or(DspError::Truncated { at: headers_len })?;
        let byte_count = samples_to_bytes(sample_count).ok_or(DspError::BadHeader {
            at: 0,
            detail: "sample count overflows",
        })?;
        if channel_count == 1 {
            if data.len() < byte_count {
                return Err(DspError::Truncated { at: headers_len });
            }
        } else {
            if interleave == 0 {
                return Err(DspError::BadHeader {
                    at: FRAMES_PER_INTERLEAVE_AT,
                    detail: "no interleave size",
                });
            }
            let padded = byte_count.checked_add(7).ok_or(DspError::BadHeader {
                at: 0,
                detail: "sample count overflows",
            })? & !7;
            let len = padded
                .checked_mul(channel_count)
                .ok_or(DspError::BadHeader {
                    at: 0,
                    detail: "channel data overflows",
                })?;
            if data.len() < len {
                return Err(DspError::Truncated { at: headers_len });
            }
        }
        Ok(Self {
            sample_count,
            nibble_count,
            sample_rate,
            looping,
            format,
            start_address,
            end_address,
            current_address,
            channels,
            data,
            interleave,
        })
    }

    /// The ADPCM frames of one channel, deinterleaved.
    pub fn channel_data(&self, channel: usize) -> Option<Vec<u8>> {
        if channel >= self.channels.len() {
            return None;
        }
        let byte_count = samples_to_bytes(self.sample_count)?;
        if self.channels.len() == 1 {
            return self.data.get(..byte_count).map(|data| data.to_vec());
        }
        let padded = byte_count.checked_add(7)? & !7;
        let mut out = Vec::with_capacity(byte_count);
        let mut at = 0;
        let mut remaining = padded;
        while remaining > 0 {
            let len = remaining.min(self.interleave);
            for index in 0..self.channels.len() {
                let block = self.data.get(at..at + len)?;
                if index == channel {
                    let take = (byte_count - out.len()).min(len);
                    out.extend_from_slice(&block[..take]);
                }
                at += len;
            }
            remaining -= len;
        }
        Some(out)
    }

    /// Decodes every channel to s16 samples, trimmed to the sample count.
    pub fn decode(&self) -> Vec<Vec<i16>> {
        let count = self.sample_count as usize;
        self.channels
            .iter()
            .enumerate()
            .map(|(index, channel)| {
                let data = self.channel_data(index).unwrap_or_default();
                let history = DspHistory {
                    history1: channel.start.history1,
                    history2: channel.start.history2,
                };
                let mut samples =
                    audio::dsp_adpcm_decode_with_history(&data, &channel.coefficients, history);
                samples.truncate(count);
                samples
            })
            .collect()
    }
}

fn samples_to_bytes(samples: u32) -> Option<usize> {
    let frames = u64::from(samples) / SAMPLES_PER_FRAME as u64;
    let extra = u64::from(samples) % SAMPLES_PER_FRAME as u64;
    let nibbles = frames * 16 + if extra == 0 { 0 } else { extra + 2 };
    usize::try_from(nibbles.div_ceil(2)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(
        channels: u16,
        frames_per_interleave: u16,
        sample_count: u32,
        frames: &[&[u8]],
    ) -> Vec<u8> {
        let channel_count = channels.max(1) as usize;
        let mut out = vec![0_u8; HEADER_LEN * channel_count];
        out[0..4].copy_from_slice(&sample_count.to_be_bytes());
        let nibbles = sample_count / 14 * 16
            + if sample_count % 14 == 0 {
                0
            } else {
                sample_count % 14 + 2
            };
        out[4..8].copy_from_slice(&nibbles.to_be_bytes());
        out[8..12].copy_from_slice(&32000_u32.to_be_bytes());
        for channel in 0..channel_count {
            let at = channel * HEADER_LEN;
            out[at + COEFFICIENTS_AT..at + COEFFICIENTS_AT + 2]
                .copy_from_slice(&0x0800_i16.to_be_bytes());
            out[at + CHANNEL_COUNT_AT..at + CHANNEL_COUNT_AT + 2]
                .copy_from_slice(&channels.to_be_bytes());
            out[at + FRAMES_PER_INTERLEAVE_AT..at + FRAMES_PER_INTERLEAVE_AT + 2]
                .copy_from_slice(&frames_per_interleave.to_be_bytes());
        }
        for frame in frames {
            out.extend_from_slice(frame);
        }
        out
    }

    #[test]
    fn decodes_a_mono_stream() {
        let frame = [0x00_u8, 0x11, 0, 0, 0, 0, 0, 0];
        let bytes = fixture(1, 1, 14, &[&frame[..]]);
        let dsp = Dsp::parse(&bytes).unwrap();
        assert_eq!(dsp.sample_count, 14);
        assert_eq!(dsp.nibble_count, 16);
        assert_eq!(dsp.sample_rate, 32000);
        assert!(!dsp.looping);
        assert_eq!(dsp.channels.len(), 1);
        assert_eq!(dsp.channels[0].coefficients[0], 0x800);
        let decoded = dsp.decode();
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0], [1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2]);
    }

    #[test]
    fn splits_interleaved_channels() {
        let first = [0x00_u8, 0x11, 0, 0, 0, 0, 0, 0];
        let second = [0x00_u8, 0x22, 0, 0, 0, 0, 0, 0];
        let bytes = fixture(2, 1, 14, &[&first[..], &second[..]]);
        let dsp = Dsp::parse(&bytes).unwrap();
        assert_eq!(dsp.channel_data(0).unwrap(), first);
        assert_eq!(dsp.channel_data(1).unwrap(), second);
        assert_eq!(dsp.channel_data(2), None);
        let decoded = dsp.decode();
        assert_eq!(decoded[0][1], 2);
        assert_eq!(decoded[1][1], 4);
    }

    #[test]
    fn splits_padded_interleaved_channels() {
        let rounds = [[0x01_u8; 8], [0x02; 8], [0x03; 8], [0x04; 8]];
        let frames: Vec<&[u8]> = rounds.iter().map(|block| &block[..]).collect();
        let bytes = fixture(2, 1, 20, &frames);
        let dsp = Dsp::parse(&bytes).unwrap();
        assert_eq!(
            dsp.channel_data(0).unwrap(),
            [1, 1, 1, 1, 1, 1, 1, 1, 3, 3, 3, 3]
        );
        assert_eq!(
            dsp.channel_data(1).unwrap(),
            [2, 2, 2, 2, 2, 2, 2, 2, 4, 4, 4, 4]
        );
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(Dsp::parse(&[]), Err(DspError::Truncated { .. })));
        let bytes = fixture(1, 1, 14, &[]);
        assert!(matches!(
            Dsp::parse(&bytes[..0x40]),
            Err(DspError::Truncated { .. })
        ));
        let bytes = fixture(2, 0, 14, &[]);
        assert!(matches!(
            Dsp::parse(&bytes),
            Err(DspError::BadHeader { .. })
        ));
    }
}
