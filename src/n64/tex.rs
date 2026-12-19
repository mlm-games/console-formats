//! N64 texture formats: the RDP texel formats expanded to RGBA8.
//!
//! Bit packing from the N64brew wiki (Reality Display Processor/Commands, Set
//! Tile and Set Texture Image) and libdragon's `mksprite` encoder: texels are
//! read most significant bit first, 4-bit ones fill the high nibble of a byte,
//! RGBA16 is 5/5/5/1, IA16 is intensity then alpha, IA8 is 4/4, IA4 is 3/1.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TexFmt {
    Rgba16,
    Rgba32,
    Ia16,
    Ia8,
    Ia4,
    I8,
    I4,
    Ci4,
    Ci8,
}

impl TexFmt {
    /// Bits per texel.
    pub fn bits(self) -> usize {
        match self {
            Self::Rgba32 => 32,
            Self::Rgba16 | Self::Ia16 => 16,
            Self::Ia8 | Self::I8 | Self::Ci8 => 8,
            Self::Ia4 | Self::I4 | Self::Ci4 => 4,
        }
    }

    pub fn is_indexed(self) -> bool {
        matches!(self, Self::Ci4 | Self::Ci8)
    }
}

pub struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl crate::Texture for Image {
    type Error = std::convert::Infallible;

    fn width(&self) -> usize {
        self.width
    }

    fn height(&self) -> usize {
        self.height
    }

    fn decode_rgba(&self) -> Result<Vec<u8>, Self::Error> {
        Ok(self.pixels.clone())
    }
}

fn expand(value: u32, bits: u32) -> u8 {
    match bits {
        1 => (value * 255) as u8,
        3 => ((value << 5) | (value << 2) | (value >> 1)) as u8,
        _ => ((value << (8 - bits)) | (value >> (bits * 2 - 8))) as u8,
    }
}

/// One RGBA16 texel: red, green and blue 5 bits each, then alpha.
pub fn rgba16(texel: u16) -> [u8; 4] {
    [
        expand(u32::from(texel >> 11), 5),
        expand(u32::from((texel >> 6) & 0x1F), 5),
        expand(u32::from((texel >> 1) & 0x1F), 5),
        if texel & 1 != 0 { 0xFF } else { 0 },
    ]
}

/// One IA16 texel: intensity then alpha, 8 bits each.
pub fn ia16(texel: u16) -> [u8; 4] {
    let intensity = (texel >> 8) as u8;
    [intensity, intensity, intensity, texel as u8]
}

fn read_bits(src: &[u8], bit: usize, count: usize) -> Option<u32> {
    let mut value = 0_u32;
    for step in 0..count {
        let at = bit.checked_add(step)?;
        let byte = *src.get(at / 8)?;
        value = (value << 1) | u32::from((byte >> (7 - at % 8)) & 1);
    }
    Some(value)
}

fn shade(format: TexFmt, raw: u32, palette: &[[u8; 4]]) -> [u8; 4] {
    match format {
        TexFmt::Rgba16 => rgba16(raw as u16),
        TexFmt::Rgba32 => [
            (raw >> 24) as u8,
            (raw >> 16) as u8,
            (raw >> 8) as u8,
            raw as u8,
        ],
        TexFmt::Ia16 => ia16(raw as u16),
        TexFmt::Ia8 => [
            expand(raw >> 4, 4),
            expand(raw >> 4, 4),
            expand(raw >> 4, 4),
            expand(raw & 0xF, 4),
        ],
        TexFmt::Ia4 => [
            expand(raw >> 1, 3),
            expand(raw >> 1, 3),
            expand(raw >> 1, 3),
            expand(raw & 1, 1),
        ],
        TexFmt::I8 => [raw as u8, raw as u8, raw as u8, 0xFF],
        TexFmt::I4 => {
            let value = expand(raw, 4);
            [value, value, value, 0xFF]
        }
        TexFmt::Ci4 | TexFmt::Ci8 => palette.get(raw as usize).copied().unwrap_or([0, 0, 0, 0]),
    }
}

/// Decodes `width * height` texels from a flat stream (no row padding) into
/// RGBA8. Indexed formats read `palette` entries already expanded to RGBA.
pub fn decode(
    format: TexFmt,
    width: usize,
    height: usize,
    src: &[u8],
    palette: &[[u8; 4]],
) -> Option<Image> {
    if width == 0 || height == 0 {
        return None;
    }
    let count = width.checked_mul(height)?;
    let bits = format.bits();
    let needed = count.checked_mul(bits)?.div_ceil(8);
    if src.len() < needed {
        return None;
    }
    let mut pixels = Vec::with_capacity(count.checked_mul(4)?);
    for index in 0..count {
        let raw = read_bits(src, index * bits, bits)?;
        pixels.extend_from_slice(&shade(format, raw, palette));
    }
    Some(Image {
        width,
        height,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_one(format: TexFmt, src: &[u8], palette: &[[u8; 4]]) -> [u8; 4] {
        let image = decode(format, 1, 1, src, palette).unwrap();
        [
            image.pixels[0],
            image.pixels[1],
            image.pixels[2],
            image.pixels[3],
        ]
    }

    #[test]
    fn expands_every_format() {
        assert_eq!(
            decode_one(TexFmt::Rgba16, &[0xF8, 0x01], &[]),
            [255, 0, 0, 255]
        );
        assert_eq!(decode_one(TexFmt::Rgba32, &[1, 2, 3, 4], &[]), [1, 2, 3, 4]);
        assert_eq!(
            decode_one(TexFmt::Ia16, &[0x12, 0x34], &[]),
            [0x12, 0x12, 0x12, 0x34]
        );
        assert_eq!(decode_one(TexFmt::Ia8, &[0x5A], &[]), [85, 85, 85, 170]);
        assert_eq!(decode_one(TexFmt::Ia4, &[0xE0], &[]), [255, 255, 255, 0]);
        assert_eq!(
            decode_one(TexFmt::I8, &[0x42], &[]),
            [0x42, 0x42, 0x42, 255]
        );
        assert_eq!(decode_one(TexFmt::I4, &[0x20], &[]), [34, 34, 34, 255]);
        let palette = [[1, 2, 3, 4], [5, 6, 7, 8]];
        assert_eq!(decode_one(TexFmt::Ci4, &[0x10], &palette), [5, 6, 7, 8]);
        assert_eq!(decode_one(TexFmt::Ci8, &[0x01], &palette), [5, 6, 7, 8]);
    }

    #[test]
    fn packs_nibbles_high_first() {
        let image = decode(TexFmt::I4, 2, 1, &[0x21], &[]).unwrap();
        assert_eq!(image.pixels, [34, 34, 34, 255, 17, 17, 17, 255]);
        let palette = [[1, 0, 0, 0], [2, 0, 0, 0]];
        let image = decode(TexFmt::Ci4, 2, 1, &[0x10], &palette).unwrap();
        assert_eq!(image.pixels, [2, 0, 0, 0, 1, 0, 0, 0]);
    }

    #[test]
    fn short_data_and_empty_sizes_are_rejected() {
        assert!(decode(TexFmt::Rgba16, 2, 2, &[0; 7], &[]).is_none());
        assert!(decode(TexFmt::Rgba16, 2, 2, &[0; 8], &[]).is_some());
        assert!(decode(TexFmt::I8, 0, 1, &[0], &[]).is_none());
        assert!(decode(TexFmt::I8, 1, 0, &[0], &[]).is_none());
    }

    #[test]
    fn missing_palette_entries_are_transparent() {
        let image = decode(TexFmt::Ci8, 1, 1, &[9], &[]).unwrap();
        assert_eq!(image.pixels, [0, 0, 0, 0]);
    }
}
