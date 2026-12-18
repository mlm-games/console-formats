//! BFFNT font files (Wii U NW4F): a resource header and its FONT, TGLP, CWDH, CMAP, GLYF,
//! GLGR and KRNG blocks.
//!
//! Field layouts from the Wind Waker HD decomp's NW-LYT font reader
//! (`wwhd_src/nw/lyt/FontResource.cpp`, `wwhd_src/include/nw/lyt/FontResource.h`): the header is
//! the NW4F resource file, and each block payload is the runtime record with its pointers
//! replaced by file-relative offsets. FONT is the 0x18-byte font info (kind, height, width,
//! ascent, line feed, replacement, default width, encoding, then sheet/widths/maps offsets);
//! TGLP is the 0x18-byte sheet (cell size, layers, sheet size, line top, format, columns, rows,
//! width, height, then the image offset); CWDH is a chain of width ranges and CMAP a chain of
//! character maps, each linked by a file offset.

use crate::common::bytes;
use crate::common::nw4f::{Block, Nw4fError, ResourceFile};

const MAGIC: [u8; 4] = *b"FFNT";
const FONT_TAG: [u8; 4] = *b"FONT";
const SHEET_TAG: [u8; 4] = *b"TGLP";
const WIDTHS_TAG: [u8; 4] = *b"CWDH";
const MAP_TAG: [u8; 4] = *b"CMAP";
const GLYPHS_TAG: [u8; 4] = *b"GLYF";
const KERNING_TAG: [u8; 4] = *b"KRNG";
const FONT_INFO_LEN: usize = 0x18;
const SHEET_LEN: usize = 0x18;
const WIDTH_RANGE_HEADER_LEN: usize = 0x8;
const CHAR_MAP_HEADER_LEN: usize = 0xC;
const GLYPH_WIDTH_LEN: usize = 3;
const MAX_CHAIN: usize = 64;

#[derive(Debug, Clone, Copy)]
pub struct GlyphWidth {
    pub left: i8,
    pub width: u8,
    pub advance: u8,
}

#[derive(Debug)]
pub struct FontInfo {
    pub kind: u8,
    pub height: u8,
    pub width: u8,
    pub ascent: u8,
    pub line_feed: i16,
    pub replacement: u16,
    pub default_width: GlyphWidth,
    pub encoding: u8,
    pub sheet_offset: u32,
    pub widths_offset: u32,
    pub maps_offset: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct Sheet<'a> {
    pub cell_width: u8,
    pub cell_height: u8,
    pub layers: u8,
    pub sheet_size: u32,
    pub line_top: i16,
    pub format: u16,
    pub columns: u16,
    pub rows: u16,
    pub width: u16,
    pub height: u16,
    /// The raw GX2 texture bytes from the sheet's image offset.
    pub image: &'a [u8],
}

#[derive(Debug, Clone, Copy)]
pub struct WidthRange<'a> {
    pub first: u16,
    pub last: u16,
    entries: &'a [u8],
}

impl<'a> WidthRange<'a> {
    pub fn width(&self, index: u16) -> Option<GlyphWidth> {
        if index < self.first || index > self.last {
            return None;
        }
        let at = usize::from(index - self.first) * GLYPH_WIDTH_LEN;
        let entry = bytes::slice_at(self.entries, at, GLYPH_WIDTH_LEN)?;
        Some(GlyphWidth {
            left: entry[0] as i8,
            width: entry[1],
            advance: entry[2],
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CharMap<'a> {
    pub first: u16,
    pub last: u16,
    pub method: u16,
    values: &'a [u8],
    big: bool,
}

impl<'a> CharMap<'a> {
    pub fn index(&self, character: u16) -> Option<u16> {
        if character < self.first || character > self.last {
            return None;
        }
        match self.method {
            0 => {
                let base = self.u16_at(0)?;
                Some(character.wrapping_sub(self.first).wrapping_add(base))
            }
            1 => {
                let at = usize::from(character - self.first) * 2;
                self.u16_at(at)
            }
            2 => {
                let mut low = 0_usize;
                let mut high = self.values.len() / 4;
                while low < high {
                    let middle = low + (high - low) / 2;
                    let key = self.u16_at(middle * 4)?;
                    match character.cmp(&key) {
                        std::cmp::Ordering::Equal => return self.u16_at(middle * 4 + 2),
                        std::cmp::Ordering::Less => high = middle,
                        std::cmp::Ordering::Greater => low = middle + 1,
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn u16_at(&self, at: usize) -> Option<u16> {
        if self.big {
            bytes::be16_at(self.values, at)
        } else {
            bytes::le16_at(self.values, at)
        }
    }
}

pub struct Bffnt<'a> {
    src: &'a [u8],
    file: ResourceFile<'a>,
    font: Option<FontInfo>,
    sheets: Vec<Sheet<'a>>,
    widths: Vec<WidthRange<'a>>,
    maps: Vec<CharMap<'a>>,
}

fn u16_at(data: &[u8], at: usize, big: bool) -> Option<u16> {
    if big {
        bytes::be16_at(data, at)
    } else {
        bytes::le16_at(data, at)
    }
}

fn u32_at(data: &[u8], at: usize, big: bool) -> Option<u32> {
    if big {
        bytes::be32_at(data, at)
    } else {
        bytes::le32_at(data, at)
    }
}

fn bad_header(at: usize, detail: &'static str) -> Nw4fError {
    Nw4fError::BadHeader { at, detail }
}

impl<'a> Bffnt<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, Nw4fError> {
        let file = ResourceFile::parse(src)?;
        let magic = file.magic();
        if magic != MAGIC {
            return Err(Nw4fError::BadMagic { actual: magic });
        }
        let big = file.big_endian();
        let blocks: Vec<Block<'a>> = file.blocks().collect();
        let font = match blocks.iter().find(|block| block.tag == FONT_TAG) {
            Some(block) => Some(parse_font(block.data, big)?),
            None => None,
        };
        let mut sheets = Vec::new();
        for block in blocks.iter().filter(|block| block.tag == SHEET_TAG) {
            sheets.push(parse_sheet(src, block.data, big)?);
        }
        let mut widths = Vec::new();
        let mut maps = Vec::new();
        if let Some(font) = &font {
            if font.widths_offset != 0 {
                walk_widths(src, &blocks, font.widths_offset as usize, big, &mut widths)?;
            }
            if font.maps_offset != 0 {
                walk_maps(src, &blocks, font.maps_offset as usize, big, &mut maps)?;
            }
        }
        Ok(Self {
            src,
            file,
            font,
            sheets,
            widths,
            maps,
        })
    }

    pub fn src(&self) -> &'a [u8] {
        self.src
    }

    pub fn file(&self) -> &ResourceFile<'a> {
        &self.file
    }

    pub fn block(&self, tag: &[u8; 4]) -> Option<Block<'a>> {
        self.file.block(tag)
    }

    pub fn font(&self) -> Option<&FontInfo> {
        self.font.as_ref()
    }

    pub fn sheets(&self) -> &[Sheet<'a>] {
        &self.sheets
    }

    pub fn widths(&self) -> &[WidthRange<'a>] {
        &self.widths
    }

    pub fn maps(&self) -> &[CharMap<'a>] {
        &self.maps
    }

    pub fn glyphs(&self) -> Option<Block<'a>> {
        self.block(&GLYPHS_TAG)
    }

    pub fn kerning(&self) -> Option<Block<'a>> {
        self.block(&KERNING_TAG)
    }

    /// The kerning block as (left, right) character pairs: NW-LYT hands the block to
    /// `FontResource::attach` as a flat u16 array (`wwhd_src/nw/lyt/FontResource.cpp`).
    pub fn kerning_pairs(&self) -> impl Iterator<Item = (u16, u16)> + '_ {
        let big = self.file.big_endian();
        let data = self.kerning().map(|block| block.data).unwrap_or(&[]);
        data.chunks_exact(4).map(move |pair| {
            (
                u16_at(pair, 0, big).unwrap_or(0),
                u16_at(pair, 2, big).unwrap_or(0),
            )
        })
    }

    /// The glyph index a character maps to, searching the character-map chain.
    pub fn glyph_index(&self, character: u16) -> Option<u16> {
        self.maps.iter().find_map(|map| map.index(character))
    }

    /// A glyph's metrics from the width-range chain, falling back to the font default.
    pub fn glyph_width(&self, index: u16) -> Option<GlyphWidth> {
        self.widths
            .iter()
            .find_map(|range| range.width(index))
            .or_else(|| self.font.as_ref().map(|font| font.default_width))
    }
}

fn parse_font(data: &[u8], big: bool) -> Result<FontInfo, Nw4fError> {
    if data.len() < FONT_INFO_LEN {
        return Err(Nw4fError::Truncated { at: FONT_INFO_LEN });
    }
    let width_at = 8;
    Ok(FontInfo {
        kind: data[0],
        height: data[1],
        width: data[2],
        ascent: data[3],
        line_feed: u16_at(data, 4, big).unwrap_or(0) as i16,
        replacement: u16_at(data, 6, big).unwrap_or(0),
        default_width: GlyphWidth {
            left: data[width_at] as i8,
            width: data[width_at + 1],
            advance: data[width_at + 2],
        },
        encoding: data[11],
        sheet_offset: u32_at(data, 12, big).unwrap_or(0),
        widths_offset: u32_at(data, 16, big).unwrap_or(0),
        maps_offset: u32_at(data, 20, big).unwrap_or(0),
    })
}

fn parse_sheet<'a>(src: &'a [u8], data: &'a [u8], big: bool) -> Result<Sheet<'a>, Nw4fError> {
    if data.len() < SHEET_LEN {
        return Err(Nw4fError::Truncated { at: SHEET_LEN });
    }
    let image_at = u32_at(data, 0x14, big).unwrap_or(0) as usize;
    let image = src.get(image_at..).ok_or(Nw4fError::BadHeader {
        at: image_at,
        detail: "sheet image out of range",
    })?;
    Ok(Sheet {
        cell_width: data[0],
        cell_height: data[1],
        layers: data[2],
        sheet_size: u32_at(data, 4, big).unwrap_or(0),
        line_top: u16_at(data, 8, big).unwrap_or(0) as i16,
        format: u16_at(data, 0xA, big).unwrap_or(0),
        columns: u16_at(data, 0xC, big).unwrap_or(0),
        rows: u16_at(data, 0xE, big).unwrap_or(0),
        width: u16_at(data, 0x10, big).unwrap_or(0),
        height: u16_at(data, 0x12, big).unwrap_or(0),
        image,
    })
}

/// The end of the block that contains `offset`, or the file end when it is in none.
fn containing_end(blocks: &[Block<'_>], offset: usize, file_end: usize) -> usize {
    blocks
        .iter()
        .filter(|block| block.at <= offset)
        .map(|block| block.at + block.data.len())
        .filter(|&end| end > offset)
        .min()
        .unwrap_or(file_end)
}

fn walk_widths<'a>(
    src: &'a [u8],
    blocks: &[Block<'a>],
    start: usize,
    big: bool,
    out: &mut Vec<WidthRange<'a>>,
) -> Result<(), Nw4fError> {
    let mut at = start;
    while at != 0 {
        if out.len() >= MAX_CHAIN {
            return Err(bad_header(at, "width range chain loops"));
        }
        let header = bytes::slice_at(src, at, WIDTH_RANGE_HEADER_LEN)
            .ok_or_else(|| bad_header(at, "width range header out of range"))?;
        let first = u16_at(header, 0, big).unwrap_or(0);
        let last = u16_at(header, 2, big).unwrap_or(0);
        let next = u32_at(header, 4, big).unwrap_or(0) as usize;
        let end = if next != 0 {
            next
        } else {
            containing_end(blocks, at, src.len())
        };
        if end <= at + WIDTH_RANGE_HEADER_LEN || end > src.len() {
            return Err(bad_header(at, "width range entries out of range"));
        }
        out.push(WidthRange {
            first,
            last,
            entries: &src[at + WIDTH_RANGE_HEADER_LEN..end],
        });
        at = next;
    }
    Ok(())
}

fn walk_maps<'a>(
    src: &'a [u8],
    blocks: &[Block<'a>],
    start: usize,
    big: bool,
    out: &mut Vec<CharMap<'a>>,
) -> Result<(), Nw4fError> {
    let mut at = start;
    while at != 0 {
        if out.len() >= MAX_CHAIN {
            return Err(bad_header(at, "character map chain loops"));
        }
        let header = bytes::slice_at(src, at, CHAR_MAP_HEADER_LEN)
            .ok_or_else(|| bad_header(at, "character map header out of range"))?;
        let first = u16_at(header, 0, big).unwrap_or(0);
        let last = u16_at(header, 2, big).unwrap_or(0);
        let method = u16_at(header, 4, big).unwrap_or(0);
        let next = u32_at(header, 8, big).unwrap_or(0) as usize;
        let end = if next != 0 {
            next
        } else {
            containing_end(blocks, at, src.len())
        };
        if end <= at + CHAR_MAP_HEADER_LEN || end > src.len() {
            return Err(bad_header(at, "character map values out of range"));
        }
        out.push(CharMap {
            first,
            last,
            method,
            values: &src[at + CHAR_MAP_HEADER_LEN..end],
            big,
        });
        at = next;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put16(out: &mut Vec<u8>, value: u16) {
        out.extend_from_slice(&value.to_be_bytes());
    }

    fn put32(out: &mut Vec<u8>, value: u32) {
        out.extend_from_slice(&value.to_be_bytes());
    }

    fn block(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
        out.extend_from_slice(tag);
        put32(out, (payload.len() + 8) as u32);
        out.extend_from_slice(payload);
    }

    fn fixture() -> Vec<u8> {
        let header_len = 0x14_usize;
        let font_at = header_len + 8;
        let font_len = FONT_INFO_LEN;
        let sheet_at = font_at + font_len + 8;
        let sheet_len = SHEET_LEN;
        let widths_at = sheet_at + sheet_len + 8;
        let widths_len = 8 + 6;
        let maps_at = widths_at + widths_len + 8;
        let maps_len = 0xC + 4;
        let image_at = maps_at + maps_len;
        let image = b"TEXELS";
        let size = image_at + image.len();
        let mut font = vec![0_u8; FONT_INFO_LEN];
        font[1] = 20;
        font[11] = 1;
        font[12..16].copy_from_slice(&(sheet_at as u32).to_be_bytes());
        font[16..20].copy_from_slice(&(widths_at as u32).to_be_bytes());
        font[20..24].copy_from_slice(&(maps_at as u32).to_be_bytes());
        let mut sheet = vec![0_u8; SHEET_LEN];
        sheet[0] = 16;
        sheet[1] = 28;
        sheet[4..8].copy_from_slice(&(image.len() as u32).to_be_bytes());
        sheet[0xC..0xE].copy_from_slice(&8_u16.to_be_bytes());
        sheet[0xE..0x10].copy_from_slice(&4_u16.to_be_bytes());
        sheet[0x10..0x12].copy_from_slice(&128_u16.to_be_bytes());
        sheet[0x12..0x14].copy_from_slice(&112_u16.to_be_bytes());
        sheet[0x14..0x18].copy_from_slice(&(image_at as u32).to_be_bytes());
        let mut widths = Vec::new();
        put16(&mut widths, 10);
        put16(&mut widths, 11);
        put32(&mut widths, 0);
        widths.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
        let mut maps = Vec::new();
        put16(&mut maps, 0x20);
        put16(&mut maps, 0x21);
        put16(&mut maps, 1);
        put16(&mut maps, 0);
        put32(&mut maps, 0);
        put16(&mut maps, 7);
        put16(&mut maps, 5);
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&[0xFE, 0xFF]);
        put16(&mut out, header_len as u16);
        put32(&mut out, 0x0004_0000);
        put32(&mut out, size as u32);
        put16(&mut out, 4);
        put16(&mut out, 0);
        block(&mut out, &FONT_TAG, &font);
        block(&mut out, &SHEET_TAG, &sheet);
        block(&mut out, &WIDTHS_TAG, &widths);
        block(&mut out, &MAP_TAG, &maps);
        out.extend_from_slice(image);
        out
    }

    #[test]
    fn reads_font_sheet_and_tables() {
        let bytes = fixture();
        let font = Bffnt::parse(&bytes).unwrap();
        let info = font.font().unwrap();
        assert_eq!(info.height, 20);
        assert_eq!(info.encoding, 1);
        let sheet = font.sheets()[0];
        assert_eq!((sheet.columns, sheet.rows), (8, 4));
        assert_eq!((sheet.width, sheet.height), (128, 112));
        assert_eq!(sheet.image, b"TEXELS");
        assert_eq!(font.widths().len(), 1);
        assert_eq!(font.widths()[0].width(11).unwrap().advance, 6);
        assert_eq!(font.glyph_index(0x21), Some(5));
        assert_eq!(font.glyph_width(11).unwrap().width, 5);
        assert_eq!(font.glyph_width(99).unwrap().width, 0);
    }

    #[test]
    fn reads_kerning_pairs() {
        let pairs = [1_u16, 2, 3, 4];
        let mut kerning = Vec::new();
        for value in pairs {
            put16(&mut kerning, value);
        }
        let size = 0x14 + 8 + kerning.len();
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&[0xFE, 0xFF]);
        put16(&mut out, 0x14);
        put32(&mut out, 0x0004_0000);
        put32(&mut out, size as u32);
        put16(&mut out, 1);
        put16(&mut out, 0);
        out.extend_from_slice(&KERNING_TAG);
        put32(&mut out, (kerning.len() + 8) as u32);
        out.extend_from_slice(&kerning);
        let font = Bffnt::parse(&out).unwrap();
        assert_eq!(
            font.kerning_pairs().collect::<Vec<_>>(),
            vec![(1, 2), (3, 4)]
        );
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(
            Bffnt::parse(b"short"),
            Err(Nw4fError::Truncated { .. })
        ));
        let mut bytes = fixture();
        bytes[0] = 0;
        assert!(matches!(
            Bffnt::parse(&bytes),
            Err(Nw4fError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        let font_at = 0x14 + 8;
        bytes[font_at + 16..font_at + 20].copy_from_slice(&0xFFFF_u32.to_be_bytes());
        assert!(matches!(
            Bffnt::parse(&bytes),
            Err(Nw4fError::BadHeader { .. })
        ));
    }
}
