//! GX texture and palette codec (decode/encode), via `gx-texture`.
//!
//! File-side counterpart to [`super::texture`]: that module describes the
//! format tables the runtime uses, this one converts raw texel bytes to and
//! from RGBA8. Paletted formats take a TLUT decoded with [`decode_palette`]
//! (indices past the palette end decode as transparent black, matching the
//! codec's contract).

pub use gx_texture::{DecodeError, EncodeError, PaletteFormat, TextureFormat};

pub fn format_from_gx(value: u32) -> Result<TextureFormat, gx_texture::UnsupportedTextureFormat> {
    TextureFormat::from_gx(value)
}

pub fn palette_format_from_gx(
    value: u32,
) -> Result<PaletteFormat, gx_texture::UnsupportedPaletteFormat> {
    PaletteFormat::from_gx(value)
}

pub fn decode_palette(
    raw: &[u8],
    format: PaletteFormat,
    count: u16,
) -> Result<Vec<[u8; 4]>, DecodeError> {
    gx_texture::decode_palette(raw, format, count)
}

pub fn decode(
    raw: &[u8],
    width: u16,
    height: u16,
    format: TextureFormat,
    palette: Option<&[[u8; 4]]>,
) -> Result<Vec<u8>, DecodeError> {
    gx_texture::decode(raw, width, height, format, palette)
}

pub fn decode_with_palette_raw(
    raw: &[u8],
    width: u16,
    height: u16,
    format: TextureFormat,
    palette_raw: Option<(&[u8], PaletteFormat, u16)>,
) -> Result<Vec<u8>, DecodeError> {
    let palette = palette_raw
        .map(|(bytes, palette_format, count)| {
            gx_texture::decode_palette(bytes, palette_format, count)
        })
        .transpose()?;
    gx_texture::decode(raw, width, height, format, palette.as_deref())
}

pub fn encode(
    rgba: &[u8],
    width: u16,
    height: u16,
    format: TextureFormat,
) -> Result<Vec<u8>, EncodeError> {
    gx_texture::encode(rgba, width, height, format, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb565_round_trip() {
        let rgba: Vec<u8> = (0..16)
            .flat_map(|i| [i * 16, 128, 255 - i * 16, 255])
            .collect();
        let encoded = encode(&rgba, 4, 4, TextureFormat::Rgb565).unwrap();
        let decoded = decode(&encoded, 4, 4, TextureFormat::Rgb565, None).unwrap();
        assert_eq!(decoded.len(), rgba.len());
        assert_eq!(decoded[3], 255);
    }

    #[test]
    fn format_values() {
        assert_eq!(format_from_gx(14).unwrap(), TextureFormat::Cmpr);
        assert_eq!(format_from_gx(6).unwrap(), TextureFormat::Rgba8);
        assert!(format_from_gx(7).is_err());
    }
}
