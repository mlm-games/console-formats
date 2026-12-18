//! N64 VADPCM audio in AIFC files: the SDK's compressed sample format.
//!
//! Layout from the N64 SDK audio tools as implemented by `ssb-decomp-re`'s
//! audio codec and libdragon's VADPCM decoder: an AIFC `FORM` with a `COMM`
//! chunk (channels, frames, sample
//! size, 80-bit extended sample rate, compression type and name), `APPL`
//! `stoc` chunks holding `VADPCMCODES` (prediction order, predictor count and
//! the s16 codebook) and `VADPCMLOOPS` (loop points and predictor state), and
//! an `SSND` chunk with the compressed frames. A frame is 9 bytes: a
//! scale/predictor header and 16 signed nibbles, decoded in two halves of 8
//! against the codebook and the last `order` samples.

use crate::common::bytes;

const FORM_MAGIC: [u8; 4] = *b"FORM";
const AIFC_MAGIC: [u8; 4] = *b"AIFC";
const AIFF_MAGIC: [u8; 4] = *b"AIFF";
const APPL_MAGIC: [u8; 4] = *b"stoc";
const CODES_NAME: &[u8] = b"VADPCMCODES";
const LOOPS_NAME: &[u8] = b"VADPCMLOOPS";
const CHUNK_HEADER_LEN: usize = 8;
const COMM_LEN: usize = 18;
const SSND_HEADER_LEN: usize = 8;
const FRAME_LEN: usize = 9;
const FRAME_SAMPLES: usize = 16;
const LOOP_LEN: usize = 4 + 4 + 4 + 32;
const VERSION: i16 = 1;
const MAX_ORDER: usize = 8;

#[derive(Debug)]
pub enum AifcError {
    Truncated { at: usize },
    BadMagic { at: usize, actual: [u8; 4] },
    BadHeader { at: usize, detail: &'static str },
}

impl std::fmt::Display for AifcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the AIFC file ends at {at:#x}"),
            Self::BadMagic { at, actual } => write!(
                f,
                "not an AIFC file at {at:#x}: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::BadHeader { at, detail } => write!(f, "bad AIFC header at {at:#x}: {detail}"),
        }
    }
}

impl std::error::Error for AifcError {}

#[derive(Debug, Clone, Copy)]
pub struct Loop {
    pub start: u32,
    pub end: u32,
    pub count: u32,
    pub state: [i16; 16],
}

pub struct Aifc<'a> {
    pub channels: u16,
    pub frames: u32,
    pub sample_size: u16,
    pub sample_rate: f64,
    /// The AIFC compression type; `None` in a plain AIFF.
    pub compression: Option<[u8; 4]>,
    pub order: usize,
    pub npredictors: usize,
    pub codebook: Vec<i16>,
    pub loops: Vec<Loop>,
    pub adpcm: &'a [u8],
}

impl<'a> Aifc<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, AifcError> {
        let magic = src.get(..4).ok_or(AifcError::Truncated { at: 0 })?;
        if magic != &FORM_MAGIC[..] {
            return Err(AifcError::BadMagic {
                at: 0,
                actual: [magic[0], magic[1], magic[2], magic[3]],
            });
        }
        let form_len = bytes::be32_at(src, 4).ok_or(AifcError::Truncated { at: 4 })? as usize;
        let body = bytes::slice_at(src, 8, form_len).ok_or(AifcError::Truncated { at: 8 })?;
        let kind = body.get(..4).ok_or(AifcError::Truncated { at: 8 })?;
        let kind = [kind[0], kind[1], kind[2], kind[3]];
        let aifc = if kind == AIFC_MAGIC {
            true
        } else if kind == AIFF_MAGIC {
            false
        } else {
            return Err(AifcError::BadMagic {
                at: 8,
                actual: kind,
            });
        };
        let mut parsed = Self {
            channels: 0,
            frames: 0,
            sample_size: 0,
            sample_rate: 0.0,
            compression: None,
            order: 0,
            npredictors: 0,
            codebook: Vec::new(),
            loops: Vec::new(),
            adpcm: &[],
        };
        let mut at = 4;
        while let Some(rest) = body.get(at..) {
            if rest.len() < CHUNK_HEADER_LEN {
                break;
            }
            let magic = [rest[0], rest[1], rest[2], rest[3]];
            let size = bytes::be32_at(rest, 4).ok_or(AifcError::Truncated { at: at + 4 })? as usize;
            let data =
                bytes::slice_at(rest, CHUNK_HEADER_LEN, size).ok_or(AifcError::Truncated {
                    at: at + CHUNK_HEADER_LEN,
                })?;
            if magic == *b"COMM" {
                parsed.read_comm(data, aifc)?;
            } else if magic == *b"APPL" {
                parsed.read_appl(data)?;
            } else if magic == *b"SSND" {
                parsed.read_ssnd(data)?;
            }
            at += CHUNK_HEADER_LEN + size + (size & 1);
        }
        Ok(parsed)
    }

    fn read_comm(&mut self, data: &[u8], aifc: bool) -> Result<(), AifcError> {
        if data.len() < COMM_LEN {
            return Err(AifcError::Truncated { at: 8 });
        }
        self.channels = bytes::be16_at(data, 0).unwrap_or(0);
        self.frames = bytes::be32_at(data, 2).unwrap_or(0);
        self.sample_size = bytes::be16_at(data, 6).unwrap_or(0);
        self.sample_rate = extended80(&data[8..18]);
        if aifc {
            self.compression = bytes::slice_at(data, 18, 4).map(|b| [b[0], b[1], b[2], b[3]]);
            if self.compression.is_none() {
                return Err(AifcError::Truncated { at: 26 });
            }
        }
        Ok(())
    }

    fn read_appl(&mut self, data: &[u8]) -> Result<(), AifcError> {
        if data.get(..4) != Some(&APPL_MAGIC[..]) {
            return Ok(());
        }
        let name_len = *data.get(4).ok_or(AifcError::Truncated { at: 4 })? as usize;
        let name = bytes::slice_at(data, 5, name_len).ok_or(AifcError::Truncated { at: 5 })?;
        let pstring = 1 + name_len;
        let version_at = 4 + pstring + (pstring & 1);
        let version =
            bytes::be16_at(data, version_at).ok_or(AifcError::Truncated { at: version_at })?;
        if version as i16 != VERSION {
            return Ok(());
        }
        let payload = data
            .get(version_at + 2..)
            .ok_or(AifcError::Truncated { at: version_at + 2 })?;
        if name == CODES_NAME {
            self.read_codes(payload)
        } else if name == LOOPS_NAME {
            self.read_loops(payload)
        } else {
            Ok(())
        }
    }

    fn read_codes(&mut self, payload: &[u8]) -> Result<(), AifcError> {
        let order = bytes::be16_at(payload, 0).ok_or(AifcError::Truncated { at: 0 })?;
        let npredictors = bytes::be16_at(payload, 2).ok_or(AifcError::Truncated { at: 2 })?;
        let order = order as i16;
        let npredictors = npredictors as i16;
        if order <= 0 || npredictors <= 0 {
            return Err(AifcError::BadHeader {
                at: 0,
                detail: "the codebook geometry is not positive",
            });
        }
        let order = order as usize;
        let npredictors = npredictors as usize;
        let count = order
            .checked_mul(npredictors)
            .and_then(|n| n.checked_mul(8))
            .ok_or(AifcError::BadHeader {
                at: 0,
                detail: "the codebook size overflows",
            })?;
        let raw_len = count.checked_mul(2).ok_or(AifcError::BadHeader {
            at: 0,
            detail: "the codebook size overflows",
        })?;
        let raw = bytes::slice_at(payload, 4, raw_len).ok_or(AifcError::Truncated { at: 4 })?;
        self.codebook = raw
            .chunks_exact(2)
            .map(|pair| i16::from_be_bytes([pair[0], pair[1]]))
            .collect();
        self.order = order;
        self.npredictors = npredictors;
        Ok(())
    }

    fn read_loops(&mut self, payload: &[u8]) -> Result<(), AifcError> {
        let nloops = bytes::be16_at(payload, 0).ok_or(AifcError::Truncated { at: 0 })?;
        let nloops = nloops as i16;
        if nloops <= 0 {
            return Ok(());
        }
        let len = (nloops as usize)
            .checked_mul(LOOP_LEN)
            .ok_or(AifcError::BadHeader {
                at: 0,
                detail: "the loop count overflows",
            })?;
        let raw = bytes::slice_at(payload, 2, len).ok_or(AifcError::Truncated { at: 2 })?;
        for entry in raw.chunks_exact(LOOP_LEN) {
            let mut state = [0_i16; 16];
            for (index, slot) in state.iter_mut().enumerate() {
                *slot = i16::from_be_bytes([entry[12 + index * 2], entry[13 + index * 2]]);
            }
            self.loops.push(Loop {
                start: bytes::be32_at(entry, 0).unwrap_or(0),
                end: bytes::be32_at(entry, 4).unwrap_or(0),
                count: bytes::be32_at(entry, 8).unwrap_or(0),
                state,
            });
        }
        Ok(())
    }

    fn read_ssnd(&mut self, data: &'a [u8]) -> Result<(), AifcError> {
        let offset = bytes::be32_at(data, 0).ok_or(AifcError::Truncated { at: 0 })? as usize;
        let start = SSND_HEADER_LEN
            .checked_add(offset)
            .ok_or(AifcError::BadHeader {
                at: 0,
                detail: "the SSND offset overflows",
            })?;
        self.adpcm = data
            .get(start..)
            .ok_or(AifcError::Truncated { at: start })?;
        Ok(())
    }

    /// Decodes the ADPCM frames to s16 samples.
    pub fn decode(&self) -> Result<Vec<i16>, AifcError> {
        if self.order == 0 || self.npredictors == 0 {
            return Err(AifcError::BadHeader {
                at: 0,
                detail: "there is no VADPCM codebook",
            });
        }
        if self.order > MAX_ORDER {
            return Err(AifcError::BadHeader {
                at: 0,
                detail: "the prediction order is above 8",
            });
        }
        let needed = self
            .order
            .checked_mul(self.npredictors)
            .and_then(|count| count.checked_mul(8))
            .ok_or(AifcError::BadHeader {
                at: 0,
                detail: "the codebook size overflows",
            })?;
        if self.codebook.len() < needed {
            return Err(AifcError::BadHeader {
                at: 0,
                detail: "the codebook is shorter than its geometry",
            });
        }
        let mut state = vec![0_i16; self.order];
        let mut out = Vec::with_capacity(self.adpcm.len() / FRAME_LEN * FRAME_SAMPLES);
        for frame in self.adpcm.chunks_exact(FRAME_LEN) {
            let header = frame[0];
            let scale_index = header >> 4;
            let predictor = usize::from(header & 0x0F);
            if predictor >= self.npredictors {
                return Err(AifcError::BadHeader {
                    at: 0,
                    detail: "the frame predictor is out of range",
                });
            }
            let scale = 1_i32 << scale_index;
            let mut residuals = [0_i32; FRAME_SAMPLES];
            for (index, &byte) in frame[1..].iter().enumerate() {
                residuals[index * 2] = nibble(byte >> 4) * scale;
                residuals[index * 2 + 1] = nibble(byte & 0x0F) * scale;
            }
            let base = predictor * self.order * 8;
            let book = |k: usize, j: usize| i32::from(self.codebook[base + k * 8 + j]);
            for half in 0..2 {
                let half_residuals = &residuals[half * 8..half * 8 + 8];
                let mut decoded = [0_i16; 8];
                for j in 0..8 {
                    let mut acc = 0_i64;
                    for k in 0..self.order {
                        acc += i64::from(state[k]) * i64::from(book(k, j));
                    }
                    for m in 0..j {
                        acc += i64::from(half_residuals[m])
                            * i64::from(book(self.order - 1, j - 1 - m));
                    }
                    decoded[j] = clip((acc >> 11) + i64::from(half_residuals[j]));
                }
                out.extend_from_slice(&decoded);
                state.copy_from_slice(&decoded[8 - self.order..]);
            }
        }
        Ok(out)
    }
}

fn nibble(value: u8) -> i32 {
    if value >= 8 {
        i32::from(value) - 16
    } else {
        i32::from(value)
    }
}

fn clip(value: i64) -> i16 {
    value.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16
}

fn extended80(src: &[u8]) -> f64 {
    let sign_exp = u16::from_be_bytes([src[0], src[1]]);
    let mantissa = u64::from_be_bytes([
        src[2], src[3], src[4], src[5], src[6], src[7], src[8], src[9],
    ]);
    let sign = if sign_exp & 0x8000 != 0 { -1.0 } else { 1.0 };
    let biased = i32::from(sign_exp & 0x7FFF);
    if biased == 0 && mantissa == 0 {
        return 0.0;
    }
    sign * (mantissa as f64 / (1_u64 << 63) as f64) * 2.0_f64.powi(biased - 16383)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(out: &mut Vec<u8>, magic: &[u8; 4], body: &[u8]) {
        out.extend_from_slice(magic);
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(body);
        if body.len() & 1 != 0 {
            out.push(0);
        }
    }

    fn appl(out: &mut Vec<u8>, name: &[u8], payload: &[u8]) {
        let mut body = Vec::new();
        body.extend_from_slice(&APPL_MAGIC);
        body.push(name.len() as u8);
        body.extend_from_slice(name);
        if (1 + name.len()) & 1 != 0 {
            body.push(0);
        }
        body.extend_from_slice(&VERSION.to_be_bytes());
        body.extend_from_slice(payload);
        chunk(out, b"APPL", &body);
    }

    fn fixture() -> Vec<u8> {
        let mut chunks = Vec::new();
        let mut comm = Vec::new();
        comm.extend_from_slice(&1_i16.to_be_bytes());
        comm.extend_from_slice(&16_u32.to_be_bytes());
        comm.extend_from_slice(&16_i16.to_be_bytes());
        comm.extend_from_slice(&[0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0]);
        comm.extend_from_slice(b"VAPC");
        comm.extend_from_slice(&[0, 0]);
        chunk(&mut chunks, b"COMM", &comm);

        let mut codes = Vec::new();
        codes.extend_from_slice(&1_i16.to_be_bytes());
        codes.extend_from_slice(&1_i16.to_be_bytes());
        for _ in 0..8 {
            codes.extend_from_slice(&0x800_i16.to_be_bytes());
        }
        appl(&mut chunks, CODES_NAME, &codes);

        let mut loops = Vec::new();
        loops.extend_from_slice(&1_i16.to_be_bytes());
        loops.extend_from_slice(&0_u32.to_be_bytes());
        loops.extend_from_slice(&16_u32.to_be_bytes());
        loops.extend_from_slice(&0_u32.to_be_bytes());
        loops.extend_from_slice(&[0; 32]);
        appl(&mut chunks, LOOPS_NAME, &loops);

        let mut ssnd = Vec::new();
        ssnd.extend_from_slice(&0_u32.to_be_bytes());
        ssnd.extend_from_slice(&0_u32.to_be_bytes());
        ssnd.extend_from_slice(&[0x00, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11]);
        chunk(&mut chunks, b"SSND", &ssnd);

        let mut body = Vec::new();
        body.extend_from_slice(&AIFC_MAGIC);
        body.extend_from_slice(&chunks);
        let mut out = Vec::new();
        chunk(&mut out, &FORM_MAGIC, &body);
        out
    }

    #[test]
    fn reads_the_vadpcm_chunks() {
        let bytes = fixture();
        let aifc = Aifc::parse(&bytes).unwrap();
        assert_eq!(aifc.channels, 1);
        assert_eq!(aifc.frames, 16);
        assert_eq!(aifc.sample_size, 16);
        assert_eq!(aifc.sample_rate, 44100.0);
        assert_eq!(aifc.compression, Some(*b"VAPC"));
        assert_eq!((aifc.order, aifc.npredictors), (1, 1));
        assert_eq!(aifc.codebook, [0x800; 8]);
        assert_eq!(aifc.loops.len(), 1);
        assert_eq!((aifc.loops[0].start, aifc.loops[0].end), (0, 16));
        assert_eq!(aifc.adpcm.len(), FRAME_LEN);
    }

    #[test]
    fn decodes_frames_against_the_codebook() {
        let bytes = fixture();
        let aifc = Aifc::parse(&bytes).unwrap();
        let samples = aifc.decode().unwrap();
        assert_eq!(
            samples,
            [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
        );
    }

    #[test]
    fn large_scales_are_not_zeroed() {
        let mut coefficients = [0_i16; 16];
        coefficients[0] = 0x0800;
        let frame = [0xC0, 0x11, 0, 0, 0, 0, 0, 0, 0];
        let samples = Aifc {
            channels: 1,
            frames: 16,
            sample_size: 16,
            sample_rate: 44100.0,
            compression: Some(*b"VAPC"),
            order: 1,
            npredictors: 1,
            codebook: coefficients.to_vec(),
            loops: Vec::new(),
            adpcm: &frame,
        }
        .decode()
        .unwrap();
        assert_eq!(samples[0], 4096);
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(Aifc::parse(&[]), Err(AifcError::Truncated { .. })));
        assert!(matches!(
            Aifc::parse(b"FORM\x00\x00\x00\x04NOPE"),
            Err(AifcError::BadMagic { .. })
        ));
        let bytes = fixture();
        assert!(matches!(
            Aifc::parse(&bytes[..bytes.len() - 4]),
            Err(AifcError::Truncated { .. })
        ));
        let mut bytes = fixture();
        let ssnd = bytes.windows(4).position(|w| w == b"SSND").unwrap();
        bytes[ssnd + 4..ssnd + 8].copy_from_slice(&0xFFFF_FFFF_u32.to_be_bytes());
        assert!(matches!(
            Aifc::parse(&bytes),
            Err(AifcError::Truncated { .. })
        ));
        let mut plain = Vec::new();
        chunk(&mut plain, &FORM_MAGIC, b"AIFF");
        let aifc = Aifc::parse(&plain).unwrap();
        assert!(matches!(aifc.decode(), Err(AifcError::BadHeader { .. })));
    }
}
