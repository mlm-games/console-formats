//! Audio stream facts shared by the Wii and Wii U stream readers.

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
