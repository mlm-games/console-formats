//! BFLYT layout files (Wii U NW4F): a resource header and a run of blocks, one per record.
//!
//! Block tags and field layouts from the Wind Waker HD decomp's NW-LYT reader
//! (`wwhd_src/nw/lyt/LayoutBuild.cpp`, `wwhd_src/include/nw/lyt/LayoutBuild.h`): `lyt1` is the
//! layout description, `pan1`/`pic1`/`txt1`/`wnd1`/`bnd1`/`prt1` blocks are panes sharing a
//! 0x54-byte head (`PaneResource`: flags, origin, alpha, scale flags, 24-byte name, 8-byte user
//! info, translation, rotation, scale, size).

use crate::common::bytes;
use crate::common::nw4f::{self, Nw4fError, ResourceFile};

const MAGIC: [u8; 4] = *b"FLYT";
const DESCRIPTION_TAG: [u8; 4] = *b"lyt1";
const PANE_TAG: [u8; 4] = *b"pan1";
const TEXT_TAG: [u8; 4] = *b"txt1";

#[derive(Debug, Clone, Copy)]
pub struct Description<'a> {
    pub flags: u32,
    pub width: f32,
    pub height: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub name: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub struct Pane<'a> {
    pub flags: u8,
    pub origin: u8,
    pub alpha: u8,
    pub scale_flags: u8,
    pub name: &'a str,
    pub user_info: &'a [u8],
    pub translation: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 2],
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct TextPane<'a> {
    pub pane: Pane<'a>,
    pub buffer_bytes: u16,
    pub text_bytes: u16,
    pub material_index: u16,
    pub font_index: u16,
    pub position: u8,
    pub alignment: u8,
    pub flags: u8,
    pub italic_ratio: f32,
    pub text_offset: u32,
    pub colors: [u32; 2],
    pub font_width: f32,
    pub font_height: f32,
    pub character_space: f32,
    pub line_space: f32,
    pub text_id_offset: u32,
    pub shadow_offset: [f32; 2],
    pub shadow_scale: [f32; 2],
    pub shadow_colors: [u32; 2],
    pub shadow_italic_ratio: f32,
}

impl<'a> TextPane<'a> {
    fn parse(data: &'a [u8], big: bool) -> Result<Self, Nw4fError> {
        if data.len() < 0x98 {
            return Err(Nw4fError::Truncated { at: 0x98 });
        }
        Ok(Self {
            pane: Pane::parse(data, big)?,
            buffer_bytes: u16_at(data, 0x4C, big)?,
            text_bytes: u16_at(data, 0x4E, big)?,
            material_index: u16_at(data, 0x50, big)?,
            font_index: u16_at(data, 0x52, big)?,
            position: data[0x54],
            alignment: data[0x55],
            flags: data[0x56],
            italic_ratio: f32_at(data, 0x58, big)?,
            text_offset: u32_at(data, 0x5C, big)?,
            colors: [u32_at(data, 0x60, big)?, u32_at(data, 0x64, big)?],
            font_width: f32_at(data, 0x68, big)?,
            font_height: f32_at(data, 0x6C, big)?,
            character_space: f32_at(data, 0x70, big)?,
            line_space: f32_at(data, 0x74, big)?,
            text_id_offset: u32_at(data, 0x78, big)?,
            shadow_offset: [f32_at(data, 0x7C, big)?, f32_at(data, 0x80, big)?],
            shadow_scale: [f32_at(data, 0x84, big)?, f32_at(data, 0x88, big)?],
            shadow_colors: [u32_at(data, 0x8C, big)?, u32_at(data, 0x90, big)?],
            shadow_italic_ratio: f32_at(data, 0x94, big)?,
        })
    }
}

pub struct Bflyt<'a> {
    file: ResourceFile<'a>,
    description: Option<Description<'a>>,
    panes: Vec<Pane<'a>>,
    text_panes: Vec<TextPane<'a>>,
}

fn u16_at(data: &[u8], at: usize, big: bool) -> Result<u16, Nw4fError> {
    let word = if big {
        bytes::be16_at(data, at)
    } else {
        bytes::le16_at(data, at)
    };
    word.ok_or(Nw4fError::Truncated { at })
}

fn u32_at(data: &[u8], at: usize, big: bool) -> Result<u32, Nw4fError> {
    let word = if big {
        bytes::be32_at(data, at)
    } else {
        bytes::le32_at(data, at)
    };
    word.ok_or(Nw4fError::Truncated { at })
}

fn f32_at(data: &[u8], at: usize, big: bool) -> Result<f32, Nw4fError> {
    u32_at(data, at, big).map(f32::from_bits)
}

impl<'a> Description<'a> {
    fn parse(data: &'a [u8], big: bool) -> Result<Self, Nw4fError> {
        let flags = u32_at(data, 0, big)?;
        let width = f32_at(data, 4, big)?;
        let height = f32_at(data, 8, big)?;
        let offset_x = f32_at(data, 0xC, big)?;
        let offset_y = f32_at(data, 0x10, big)?;
        let name = nw4f::name_at(data, 0x14, data.len().saturating_sub(0x14)).ok_or(
            Nw4fError::BadHeader {
                at: 0x14,
                detail: "layout name out of range",
            },
        )?;
        Ok(Self {
            flags,
            width,
            height,
            offset_x,
            offset_y,
            name,
        })
    }
}

impl<'a> Pane<'a> {
    fn parse(data: &'a [u8], big: bool) -> Result<Self, Nw4fError> {
        if data.len() < 0x4C {
            return Err(Nw4fError::Truncated { at: 0x4C });
        }
        let name = nw4f::name_at(data, 4, 24).ok_or(Nw4fError::BadHeader {
            at: 4,
            detail: "pane name out of range",
        })?;
        let user_info = bytes::slice_at(data, 28, 8).ok_or(Nw4fError::Truncated { at: 28 })?;
        let mut translation = [0.0; 3];
        for (index, value) in translation.iter_mut().enumerate() {
            *value = f32_at(data, 36 + index * 4, big)?;
        }
        let mut rotation = [0.0; 3];
        for (index, value) in rotation.iter_mut().enumerate() {
            *value = f32_at(data, 48 + index * 4, big)?;
        }
        let mut scale = [0.0; 2];
        for (index, value) in scale.iter_mut().enumerate() {
            *value = f32_at(data, 60 + index * 4, big)?;
        }
        Ok(Self {
            flags: data[0],
            origin: data[1],
            alpha: data[2],
            scale_flags: data[3],
            name,
            user_info,
            translation,
            rotation,
            scale,
            width: f32_at(data, 68, big)?,
            height: f32_at(data, 72, big)?,
        })
    }
}

impl<'a> Bflyt<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, Nw4fError> {
        let file = ResourceFile::parse(src)?;
        let magic = file.magic();
        if magic != MAGIC {
            return Err(Nw4fError::BadMagic { actual: magic });
        }
        let big = file.big_endian();
        let description = match file.block(&DESCRIPTION_TAG) {
            Some(block) => Some(Description::parse(block.data, big)?),
            None => None,
        };
        let mut panes = Vec::new();
        let mut text_panes = Vec::new();
        for block in file.blocks() {
            if block.tag == PANE_TAG {
                panes.push(Pane::parse(block.data, big)?);
            } else if block.tag == TEXT_TAG {
                text_panes.push(TextPane::parse(block.data, big)?);
            }
        }
        Ok(Self {
            file,
            description,
            panes,
            text_panes,
        })
    }

    pub fn file(&self) -> &ResourceFile<'a> {
        &self.file
    }

    pub fn description(&self) -> Option<Description<'a>> {
        self.description
    }

    pub fn panes(&self) -> &[Pane<'a>] {
        &self.panes
    }

    pub fn text_panes(&self) -> &[TextPane<'a>] {
        &self.text_panes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
        out.extend_from_slice(tag);
        out.extend_from_slice(&((payload.len() + 8) as u32).to_be_bytes());
        out.extend_from_slice(payload);
    }

    fn fixture() -> Vec<u8> {
        let mut description = Vec::new();
        description.extend_from_slice(&1_u32.to_be_bytes());
        description.extend_from_slice(&640.0_f32.to_be_bytes());
        description.extend_from_slice(&480.0_f32.to_be_bytes());
        description.extend_from_slice(&0.0_f32.to_be_bytes());
        description.extend_from_slice(&0.0_f32.to_be_bytes());
        description.extend_from_slice(b"test layout\0");
        let mut pane = vec![0_u8; 0x4C];
        pane[0] = 1;
        pane[2] = 0xFF;
        pane[4..9].copy_from_slice(b"root\0");
        pane[36..40].copy_from_slice(&16.0_f32.to_be_bytes());
        pane[68..72].copy_from_slice(&100.0_f32.to_be_bytes());
        pane[72..76].copy_from_slice(&50.0_f32.to_be_bytes());
        let mut text = vec![0_u8; 0x98];
        text[0] = 1;
        text[4..9].copy_from_slice(b"text\0");
        text[0x4C..0x4E].copy_from_slice(&0x40_u16.to_be_bytes());
        text[0x4E..0x50].copy_from_slice(&0x10_u16.to_be_bytes());
        text[0x50..0x52].copy_from_slice(&2_u16.to_be_bytes());
        text[0x52..0x54].copy_from_slice(&1_u16.to_be_bytes());
        text[0x55] = 1;
        text[0x58..0x5C].copy_from_slice(&0.5_f32.to_be_bytes());
        text[0x5C..0x60].copy_from_slice(&0x100_u32.to_be_bytes());
        text[0x60..0x64].copy_from_slice(&0xAABBCCDD_u32.to_be_bytes());
        text[0x64..0x68].copy_from_slice(&0x11223344_u32.to_be_bytes());
        text[0x68..0x6C].copy_from_slice(&12.0_f32.to_be_bytes());
        text[0x6C..0x70].copy_from_slice(&20.0_f32.to_be_bytes());
        text[0x78..0x7C].copy_from_slice(&0x200_u32.to_be_bytes());
        text[0x94..0x98].copy_from_slice(&0.25_f32.to_be_bytes());
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&[0xFE, 0xFF]);
        out.extend_from_slice(&0x14_u16.to_be_bytes());
        out.extend_from_slice(&0x0008_0000_u32.to_be_bytes());
        let mut size = 0x14;
        let mut blocks = Vec::new();
        block(&mut blocks, &DESCRIPTION_TAG, &description);
        block(&mut blocks, &PANE_TAG, &pane);
        block(&mut blocks, &PANE_TAG, &pane);
        block(&mut blocks, b"txt1", &text);
        size += blocks.len();
        out.extend_from_slice(&(size as u32).to_be_bytes());
        out.extend_from_slice(&4_u16.to_be_bytes());
        out.extend_from_slice(&0_u16.to_be_bytes());
        out.extend_from_slice(&blocks);
        out
    }

    #[test]
    fn reads_description_and_panes() {
        let bytes = fixture();
        let bflyt = Bflyt::parse(&bytes).unwrap();
        let description = bflyt.description().unwrap();
        assert_eq!((description.width, description.height), (640.0, 480.0));
        assert_eq!(description.name, "test layout");
        assert_eq!(bflyt.panes().len(), 2);
        let pane = bflyt.panes()[0];
        assert_eq!(pane.name, "root");
        assert_eq!(pane.alpha, 0xFF);
        assert_eq!(pane.translation[0], 16.0);
        assert_eq!((pane.width, pane.height), (100.0, 50.0));
        assert_eq!(bflyt.file().block_count(), 4);
        let text = bflyt.text_panes()[0];
        assert_eq!(text.pane.name, "text");
        assert_eq!((text.material_index, text.font_index), (2, 1));
        assert_eq!(text.buffer_bytes, 0x40);
        assert_eq!(text.colors, [0xAABBCCDD, 0x11223344]);
        assert_eq!(text.font_width, 12.0);
        assert_eq!(text.shadow_italic_ratio, 0.25);
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(
            Bflyt::parse(b"short"),
            Err(Nw4fError::Truncated { .. })
        ));
        let mut bytes = fixture();
        bytes[0] = 0;
        assert!(matches!(
            Bflyt::parse(&bytes),
            Err(Nw4fError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        let pane_at = bytes.len() - 2 * (0x4C + 8);
        bytes.truncate(pane_at + 8);
        let len = bytes.len() as u32;
        bytes[12..16].copy_from_slice(&len.to_be_bytes());
        assert!(matches!(
            Bflyt::parse(&bytes),
            Err(Nw4fError::BadBlock { .. })
        ));
    }
}
