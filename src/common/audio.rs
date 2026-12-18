//! Audio stream facts and codecs shared by the Wii and Wii U stream readers.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Pcm8,
    Pcm16,
    DspAdpcm,
    Other(u8),
}

impl Codec {
    pub fn from_id(id: u8) -> Self {
        match id {
            0 => Self::Pcm8,
            1 => Self::Pcm16,
            2 => Self::DspAdpcm,
            other => Self::Other(other),
        }
    }
}

/// Bytes in one DSP-ADPCM frame: a header and fourteen nibbles.
pub const DSP_FRAME_LEN: usize = 8;
/// Samples in one DSP-ADPCM frame.
pub const DSP_FRAME_SAMPLES: usize = 14;

fn nibble(value: u8) -> i32 {
    if value >= 8 {
        i32::from(value) - 16
    } else {
        i32::from(value)
    }
}

fn clamp16(value: i64) -> i16 {
    value.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16
}

/// The last two decoded samples a DSP-ADPCM stream starts from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DspHistory {
    pub history1: i16,
    pub history2: i16,
}

/// Decodes DSP-ADPCM frames with zeroed history to s16 samples.
///
/// Layout from VGAudio's `GcAdpcmDecoder`: the frame header holds the
/// predictor in the high nibble and the scale exponent in the low one; each
/// nibble is a residual scaled by `(1 << exponent) * 2048` and added to the
/// prediction `coef1 * hist1 + coef2 * hist2`, rounded and shifted by 11, then
/// clamped. `coefficients` is the s16 table the stream headers carry, eight
/// pairs of predictor coefficients.
pub fn dsp_adpcm_decode(src: &[u8], coefficients: &[i16]) -> Vec<i16> {
    dsp_adpcm_decode_with_history(src, coefficients, DspHistory::default())
}

/// Decodes DSP-ADPCM frames starting from a history, for loop points.
pub fn dsp_adpcm_decode_with_history(
    src: &[u8],
    coefficients: &[i16],
    history: DspHistory,
) -> Vec<i16> {
    let mut out = Vec::with_capacity(src.len() / DSP_FRAME_LEN * DSP_FRAME_SAMPLES);
    let mut hist1 = history.history1;
    let mut hist2 = history.history2;
    for frame in src.chunks_exact(DSP_FRAME_LEN) {
        let predictor = usize::from(frame[0] >> 4);
        let scale = i64::from((1_i32 << (frame[0] & 0x0F)) * 2048);
        let coef1 = i64::from(coefficients.get(predictor * 2).copied().unwrap_or(0));
        let coef2 = i64::from(coefficients.get(predictor * 2 + 1).copied().unwrap_or(0));
        for index in 0..DSP_FRAME_SAMPLES {
            let byte = frame[1 + index / 2];
            let raw = if index % 2 == 0 {
                byte >> 4
            } else {
                byte & 0x0F
            };
            let distance = scale * i64::from(nibble(raw));
            let predicted = coef1 * i64::from(hist1) + coef2 * i64::from(hist2);
            let sample = clamp16((predicted + distance + 1024) >> 11);
            hist2 = hist1;
            hist1 = sample;
            out.push(sample);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dsp_frames_decode_against_the_coefficients() {
        let mut coefficients = [0_i16; 16];
        coefficients[0] = 0x0800;
        let frame = [0x00, 0x11, 0, 0, 0, 0, 0, 0];
        let samples = dsp_adpcm_decode(&frame, &coefficients);
        assert_eq!(samples, [1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2]);
    }

    #[test]
    fn dsp_samples_clamp() {
        let coefficients = [0_i16; 16];
        let frame = [0x7F, 0x70, 0, 0, 0, 0, 0, 0];
        assert_eq!(dsp_adpcm_decode(&frame, &coefficients)[0], i16::MAX);
    }

    #[test]
    fn partial_dsp_frames_are_ignored() {
        assert!(dsp_adpcm_decode(&[0; 7], &[]).is_empty());
        assert_eq!(dsp_adpcm_decode(&[0; 8], &[]).len(), DSP_FRAME_SAMPLES);
    }
}
