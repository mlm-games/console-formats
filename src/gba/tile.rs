//! GBA tile graphics: 4bpp and 8bpp 8x8 tiles with BGR555 palettes.
//!
//! Layout from GBATEK (GBA LCD Video Controller): a 4bpp tile is 32 bytes,
//! two pixels per byte with the left pixel in the low nibble; an 8bpp tile is
//! 64 bytes, one pixel per byte. Palette entries are 15-bit BGR555: red in bits
//! 0-4, green 5-9, blue 10-14. Tiles fill the image left to right, top to
//! bottom.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bpp {
    Four,
    Eight,
}

impl Bpp {
    pub fn bytes_per_tile(self) -> usize {
        match self {
            Self::Four => 32,
            Self::Eight => 64,
        }
    }
}

pub struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

fn expand(value: u32, bits: u32) -> u8 {
    ((value << (8 - bits)) | (value >> (bits * 2 - 8))) as u8
}

/// One BGR555 palette entry as RGBA8.
pub fn bgr555(color: u16) -> [u8; 4] {
    [
        expand(u32::from(color & 0x1F), 5),
        expand(u32::from((color >> 5) & 0x1F), 5),
        expand(u32::from((color >> 10) & 0x1F), 5),
        0xFF,
    ]
}

/// Decodes a grid of 8x8 tiles to RGBA8; palette misses become transparent.
pub fn decode(
    data: &[u8],
    bpp: Bpp,
    palette: &[u16],
    tiles_x: usize,
    tiles_y: usize,
) -> Option<Image> {
    if tiles_x == 0 || tiles_y == 0 {
        return None;
    }
    let tile_len = bpp.bytes_per_tile();
    let needed = tiles_x.checked_mul(tiles_y)?.checked_mul(tile_len)?;
    if data.len() < needed {
        return None;
    }
    let width = tiles_x.checked_mul(8)?;
    let height = tiles_y.checked_mul(8)?;
    let mut pixels = vec![0_u8; width.checked_mul(height)?.checked_mul(4)?];
    for tile_y in 0..tiles_y {
        for tile_x in 0..tiles_x {
            let base = (tile_y * tiles_x + tile_x) * tile_len;
            for row in 0..8 {
                for col in 0..8 {
                    let index = match bpp {
                        Bpp::Four => {
                            let byte = data[base + row * 4 + col / 2];
                            if col % 2 == 0 { byte & 0x0F } else { byte >> 4 }
                        }
                        Bpp::Eight => data[base + row * 8 + col],
                    } as usize;
                    let color = palette
                        .get(index)
                        .copied()
                        .map(bgr555)
                        .unwrap_or([0, 0, 0, 0]);
                    let target = ((tile_y * 8 + row) * width + tile_x * 8 + col) * 4;
                    pixels[target..target + 4].copy_from_slice(&color);
                }
            }
        }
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

    fn pixel(image: &Image, x: usize, y: usize) -> [u8; 4] {
        let at = (y * image.width + x) * 4;
        [
            image.pixels[at],
            image.pixels[at + 1],
            image.pixels[at + 2],
            image.pixels[at + 3],
        ]
    }

    #[test]
    fn palette_entries_expand() {
        assert_eq!(bgr555(0x001F), [255, 0, 0, 255]);
        assert_eq!(bgr555(0x03E0), [0, 255, 0, 255]);
        assert_eq!(bgr555(0x7C00), [0, 0, 255, 255]);
        assert_eq!(bgr555(0x7FFF), [255, 255, 255, 255]);
    }

    #[test]
    fn four_bpp_tiles_decode() {
        let mut data = [0_u8; 32];
        data[0] = 0x10;
        data[1] = 0x32;
        let palette = [0x001F, 0x03E0, 0x7C00, 0x7FFF];
        let image = decode(&data, Bpp::Four, &palette, 1, 1).unwrap();
        assert_eq!((image.width, image.height), (8, 8));
        assert_eq!(pixel(&image, 0, 0), bgr555(0x001F));
        assert_eq!(pixel(&image, 1, 0), bgr555(0x03E0));
        assert_eq!(pixel(&image, 2, 0), bgr555(0x7C00));
        assert_eq!(pixel(&image, 3, 0), bgr555(0x7FFF));
        assert_eq!(pixel(&image, 0, 1), bgr555(0x001F));
    }

    #[test]
    fn eight_bpp_tiles_decode() {
        let mut data = [0_u8; 64];
        data[0] = 2;
        data[1] = 1;
        let palette = [0_u16, 0x001F, 0x03E0];
        let image = decode(&data, Bpp::Eight, &palette, 1, 1).unwrap();
        assert_eq!(pixel(&image, 0, 0), bgr555(0x03E0));
        assert_eq!(pixel(&image, 1, 0), bgr555(0x001F));
        assert_eq!(pixel(&image, 2, 0), bgr555(0));
    }

    #[test]
    fn missing_palette_entries_are_transparent() {
        let mut data = [0_u8; 32];
        data[0] = 0x05;
        let image = decode(&data, Bpp::Four, &[0x001F], 1, 1).unwrap();
        assert_eq!(pixel(&image, 0, 0), [0, 0, 0, 0]);
        assert_eq!(pixel(&image, 1, 0), bgr555(0x001F));
    }

    #[test]
    fn tiles_fill_the_grid() {
        let mut data = [0_u8; 64];
        data[32] = 0x01;
        let palette = [0_u16, 0x001F];
        let image = decode(&data, Bpp::Four, &palette, 2, 1).unwrap();
        assert_eq!((image.width, image.height), (16, 8));
        assert_eq!(pixel(&image, 0, 0), bgr555(0));
        assert_eq!(pixel(&image, 8, 0), bgr555(0x001F));
    }

    #[test]
    fn short_data_is_rejected() {
        assert!(decode(&[0; 31], Bpp::Four, &[], 1, 1).is_none());
        assert!(decode(&[0; 64], Bpp::Four, &[], 1, 1).is_some());
        assert!(decode(&[0; 64], Bpp::Eight, &[], 0, 1).is_none());
    }
}
