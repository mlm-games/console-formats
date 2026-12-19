//! Tiled GameCube images: the RGB5A3 and CI8 formats banners and icons use.
//!
//! Layout from YAGCD chapter 17 (Texture formats): an image is a grid of
//! 32-byte tiles, left to right then top to bottom; 16-bit formats use 4x4
//! tiles and 8-bit indexed ones 8x4, and CI8 palettes are RGB5A3 entries.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Rgb5a3,
    Ci8,
}

impl Format {
    pub const TILE_HEIGHT: usize = 4;
    pub const TILE_LEN: usize = 32;

    pub fn tile_width(self) -> usize {
        match self {
            Self::Rgb5a3 => 4,
            Self::Ci8 => 8,
        }
    }
}

fn expand(value: u8, bits: u32) -> u8 {
    match bits {
        3 => ((u16::from(value) << 5) | (u16::from(value) << 2) | (u16::from(value) >> 1)) as u8,
        _ => ((u16::from(value) << (8 - bits)) | (u16::from(value) >> (bits * 2 - 8))) as u8,
    }
}

/// One RGB5A3 texel: the top bit picks 5-bit RGB with opaque alpha, otherwise
/// 4-bit RGB and 3-bit alpha.
pub fn rgb5a3(texel: u16) -> [u8; 4] {
    if texel & 0x8000 != 0 {
        [
            expand(((texel >> 10) & 0x1F) as u8, 5),
            expand(((texel >> 5) & 0x1F) as u8, 5),
            expand((texel & 0x1F) as u8, 5),
            0xFF,
        ]
    } else {
        [
            expand(((texel >> 8) & 0xF) as u8, 4),
            expand(((texel >> 4) & 0xF) as u8, 4),
            expand((texel & 0xF) as u8, 4),
            expand(((texel >> 12) & 0x7) as u8, 3),
        ]
    }
}

/// Decodes a tiled image to RGBA8. `palette` holds RGB5A3 entries, two bytes
/// each, and is unused by RGB5A3 images.
pub fn decode(
    format: Format,
    width: usize,
    height: usize,
    data: &[u8],
    palette: &[u8],
) -> Option<Vec<u8>> {
    let tile_width = format.tile_width();
    if width == 0 || height == 0 || width % tile_width != 0 || height % Format::TILE_HEIGHT != 0 {
        return None;
    }
    let tiles_x = width / tile_width;
    let tiles_y = height / Format::TILE_HEIGHT;
    let needed = tiles_x
        .checked_mul(tiles_y)?
        .checked_mul(Format::TILE_LEN)?;
    if data.len() < needed {
        return None;
    }
    let mut out = vec![0_u8; width.checked_mul(height)?.checked_mul(4)?];
    for tile_y in 0..tiles_y {
        for tile_x in 0..tiles_x {
            let base = (tile_y * tiles_x + tile_x) * Format::TILE_LEN;
            for row in 0..Format::TILE_HEIGHT {
                for col in 0..tile_width {
                    let index = row * tile_width + col;
                    let color = match format {
                        Format::Rgb5a3 => rgb5a3(u16::from_be_bytes([
                            data[base + index * 2],
                            data[base + index * 2 + 1],
                        ])),
                        Format::Ci8 => {
                            let entry = usize::from(data[base + index]) * 2;
                            match palette.get(entry..entry + 2) {
                                Some(pair) => rgb5a3(u16::from_be_bytes([pair[0], pair[1]])),
                                None => [0, 0, 0, 0],
                            }
                        }
                    };
                    let x = tile_x * tile_width + col;
                    let y = tile_y * Format::TILE_HEIGHT + row;
                    let target = (y * width + x) * 4;
                    out[target..target + 4].copy_from_slice(&color);
                }
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        let at = (y * width + x) * 4;
        [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
    }

    #[test]
    fn rgb5a3_texels_expand() {
        assert_eq!(rgb5a3(0xFC00), [255, 0, 0, 255]);
        assert_eq!(rgb5a3(0x83E0), [0, 255, 0, 255]);
        assert_eq!(rgb5a3(0x801F), [0, 0, 255, 255]);
        assert_eq!(rgb5a3(0x0000), [0, 0, 0, 0]);
        assert_eq!(rgb5a3(0xFFFF), [255, 255, 255, 255]);
        assert_eq!(rgb5a3(0x0FFF), [255, 255, 255, 0]);
    }

    #[test]
    fn rgb5a3_tiles_decode() {
        let mut data = [0_u8; 32];
        data[0..2].copy_from_slice(&0xFC00_u16.to_be_bytes());
        data[2..4].copy_from_slice(&0x83E0_u16.to_be_bytes());
        let rgba = decode(Format::Rgb5a3, 4, 4, &data, &[]).unwrap();
        assert_eq!(pixel(&rgba, 4, 0, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&rgba, 4, 1, 0), [0, 255, 0, 255]);
        assert_eq!(pixel(&rgba, 4, 0, 1), [0, 0, 0, 0]);
    }

    #[test]
    fn ci8_tiles_use_the_palette() {
        let mut data = [0_u8; 32];
        data[0] = 1;
        data[1] = 0;
        data[8] = 0;
        let mut palette = [0_u8; 512];
        palette[0..2].copy_from_slice(&0x83E0_u16.to_be_bytes());
        palette[2..4].copy_from_slice(&0xFC00_u16.to_be_bytes());
        let rgba = decode(Format::Ci8, 8, 4, &data, &palette).unwrap();
        assert_eq!(pixel(&rgba, 8, 0, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&rgba, 8, 1, 0), [0, 255, 0, 255]);
        assert_eq!(pixel(&rgba, 8, 0, 1), [0, 255, 0, 255]);
    }

    #[test]
    fn short_data_is_rejected() {
        assert!(decode(Format::Rgb5a3, 4, 4, &[0; 31], &[]).is_none());
        assert!(decode(Format::Rgb5a3, 4, 4, &[0; 32], &[]).is_some());
        assert!(decode(Format::Rgb5a3, 3, 4, &[0; 32], &[]).is_none());
    }
}
