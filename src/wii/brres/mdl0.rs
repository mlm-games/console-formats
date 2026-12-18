//! The MDL0 model subfile of a BRRES file: fourteen section groups (draw lists, bones, vertex
//! buffers, materials, TEVs, objects, texture links) and the model header.
//!
//! Section meanings, header fields and the vertex buffer record come from the MDL0 format
//! documentation (Custom Mario Kart wiki): section offsets at 0x10 (14 of them in v11), the name
//! offset after them, then the 0x40-byte header (header length, file header offset, scaling
//! mode, texture matrix mode, vertex count, face count, unused, matrices count, flags, matrix
//! table offset, bounding box). Each section offset points at a BRRES index group whose entries
//! are the section's records. All offsets are relative to the MDL0 subfile.

use super::{BrresError, Group, Subfile};
use crate::common::bytes;

const MAGIC: [u8; 4] = *b"MDL0";
const VERSION: u32 = 11;
const SECTION_COUNT: usize = 14;
const SECTION_TABLE_AT: usize = 0x10;
const NAME_OFFSET_AT: usize = SECTION_TABLE_AT + SECTION_COUNT * 4;
const HEADER_AT: usize = NAME_OFFSET_AT + 4;
const HEADER_LEN: usize = 0x40;

pub const SECTION_VERTICES: usize = 2;
pub const SECTION_NORMALS: usize = 3;
pub const SECTION_COLORS: usize = 4;
pub const SECTION_UVS: usize = 5;

pub struct Mdl0<'a> {
    pub vertex_count: i32,
    pub face_count: i32,
    pub matrices_count: u32,
    pub bounding_min: [f32; 3],
    pub bounding_max: [f32; 3],
    src: &'a [u8],
    big: bool,
    sections: Vec<Option<Group<'a>>>,
}

#[derive(Debug)]
pub struct VertexBuffer<'a> {
    pub name: &'a str,
    pub index: u32,
    /// The raw component enum from the record.
    pub component_kind: u32,
    /// The number of components it stands for in this section.
    pub components: usize,
    pub format: u32,
    pub divisor: u8,
    pub stride: u8,
    pub count: u16,
    data: &'a [u8],
}

fn f32_at(src: &[u8], at: usize, big: bool) -> Result<f32, BrresError> {
    let word = if big {
        bytes::be32_at(src, at)
    } else {
        bytes::le32_at(src, at)
    };
    word.map(f32::from_bits).ok_or(BrresError::Truncated { at })
}

impl<'a> Mdl0<'a> {
    pub fn parse(section: &'a [u8], big: bool) -> Result<Self, BrresError> {
        let subfile = Subfile::parse(section, big)?;
        if subfile.magic != MAGIC {
            return Err(BrresError::BadMagic {
                actual: subfile.magic,
            });
        }
        if subfile.version != VERSION {
            return Err(BrresError::UnsupportedVersion {
                version: subfile.version,
            });
        }
        let size = subfile.size as usize;
        if size > section.len() || HEADER_AT + HEADER_LEN > size {
            return Err(BrresError::BadHeader {
                at: HEADER_AT,
                detail: "model header past the subfile",
            });
        }
        let src = section;
        let header_len = subfile.u32(HEADER_AT)?;
        if header_len as usize != HEADER_LEN {
            return Err(BrresError::BadHeader {
                at: HEADER_AT,
                detail: "unexpected model header length",
            });
        }
        let vertex_count = subfile.u32(HEADER_AT + 0x10)? as i32;
        let face_count = subfile.u32(HEADER_AT + 0x14)? as i32;
        let matrices_count = subfile.u32(HEADER_AT + 0x1C)?;
        let mut bounding_min = [0.0; 3];
        for (index, value) in bounding_min.iter_mut().enumerate() {
            *value = f32_at(src, HEADER_AT + 0x28 + index * 4, big)?;
        }
        let mut bounding_max = [0.0; 3];
        for (index, value) in bounding_max.iter_mut().enumerate() {
            *value = f32_at(src, HEADER_AT + 0x34 + index * 4, big)?;
        }
        let mut sections = Vec::with_capacity(SECTION_COUNT);
        for index in 0..SECTION_COUNT {
            let offset = subfile.u32(SECTION_TABLE_AT + index * 4)? as usize;
            if offset == 0 {
                sections.push(None);
                continue;
            }
            sections.push(Some(Group::parse(src, offset, big)?));
        }
        Ok(Self {
            vertex_count,
            face_count,
            matrices_count,
            bounding_min,
            bounding_max,
            src,
            big,
            sections,
        })
    }

    pub fn section(&self, index: usize) -> Option<&Group<'a>> {
        self.sections.get(index)?.as_ref()
    }

    pub fn sections(&self) -> impl Iterator<Item = (usize, &Group<'a>)> + '_ {
        self.sections
            .iter()
            .enumerate()
            .filter_map(|(index, section)| Some((index, section.as_ref()?)))
    }

    /// The vertex buffers of a section (vertices, normals, colors or texture coordinates),
    /// decoded per the section's component meaning.
    pub fn buffers(&self, section: usize) -> Result<Vec<VertexBuffer<'a>>, BrresError> {
        let group = self.section(section).ok_or(BrresError::BadHeader {
            at: SECTION_TABLE_AT,
            detail: "section is empty",
        })?;
        let mut out = Vec::with_capacity(group.len());
        for entry in group.entries() {
            out.push(VertexBuffer::parse(
                self.src,
                entry.data_at,
                self.big,
                entry.name,
                section,
            )?);
        }
        Ok(out)
    }
}

impl<'a> VertexBuffer<'a> {
    fn parse(
        src: &'a [u8],
        at: usize,
        big: bool,
        name: &'a str,
        section: usize,
    ) -> Result<Self, BrresError> {
        let header = bytes::slice_at(src, at, 0x20).ok_or(BrresError::Truncated { at })?;
        let word = |offset: usize| -> Result<u32, BrresError> {
            let value = if big {
                bytes::be32_at(header, offset)
            } else {
                bytes::le32_at(header, offset)
            };
            value.ok_or(BrresError::Truncated { at })
        };
        let data_offset = word(8)? as i32;
        let index = word(0x10)?;
        let component_kind = word(0x14)?;
        let format = word(0x18)?;
        let divisor = header[0x1C];
        let stride = header[0x1D];
        let count = if big {
            bytes::be16_at(header, 0x1E)
        } else {
            bytes::le16_at(header, 0x1E)
        }
        .ok_or(BrresError::Truncated { at: at + 0x1E })?;
        let components = match (section, component_kind) {
            (SECTION_VERTICES, 0) | (SECTION_UVS, 1) => 2,
            (SECTION_VERTICES, 1) => 3,
            (SECTION_NORMALS, 0) | (SECTION_NORMALS, 2) => 3,
            (SECTION_NORMALS, 1) => 9,
            (SECTION_COLORS, 0) => 3,
            (SECTION_COLORS, 1) => 4,
            (SECTION_UVS, 0) => 1,
            _ => {
                return Err(BrresError::BadHeader {
                    at: at + 0x14,
                    detail: "unknown component kind",
                });
            }
        };
        if !matches!(format, 0..=4) {
            return Err(BrresError::BadHeader {
                at: at + 0x18,
                detail: "unknown vertex format",
            });
        }
        let data = usize::try_from(data_offset)
            .ok()
            .and_then(|start| src.get(start..))
            .ok_or(BrresError::BadHeader {
                at: at + 8,
                detail: "vertex data offset out of range",
            })?;
        Ok(Self {
            name,
            index,
            component_kind,
            components,
            format,
            divisor,
            stride,
            count,
            data,
        })
    }

    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    fn type_size(&self) -> usize {
        match self.format {
            0 | 1 => 1,
            2 | 3 => 2,
            _ => 4,
        }
    }

    pub fn stride_bytes(&self) -> usize {
        if self.stride == 0 {
            self.components * self.type_size()
        } else {
            usize::from(self.stride)
        }
    }

    /// Every component of every vertex, as floats: integers are divided by 2^divisor, floats
    /// are read as stored.
    pub fn values(&self) -> Vec<f32> {
        let count = usize::from(self.count);
        let type_size = self.type_size();
        let stride = self.stride_bytes();
        let scale = f32::powi(2.0, -i32::from(self.divisor));
        let mut out = Vec::with_capacity(count * self.components);
        for vertex in 0..count {
            let row = vertex * stride;
            for component in 0..self.components {
                let at = row + component * type_size;
                let value = match (self.format, type_size) {
                    (0, _) => self.data.get(at).map(|&value| f32::from(value)),
                    (1, _) => self.data.get(at).map(|&value| f32::from(value as i8)),
                    (2, _) => bytes::be16_at(self.data, at).map(|value| f32::from(value)),
                    (3, _) => bytes::be16_at(self.data, at).map(|value| f32::from(value as i16)),
                    _ => bytes::be_f32_at(self.data, at),
                };
                let Some(value) = value else {
                    return out;
                };
                out.push(if self.format == 4 {
                    value
                } else {
                    value * scale
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put32(out: &mut [u8], at: usize, value: u32) {
        out[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }

    fn fixture() -> Vec<u8> {
        let group_at = 0x90_usize;
        let name_at = 0xBC_usize;
        let buffer_at = 0xE0_usize;
        let data_at = 0x120_usize;
        let size = data_at + 24;
        let mut out = vec![0_u8; size];
        out[0..4].copy_from_slice(&MAGIC);
        put32(&mut out, 4, size as u32);
        put32(&mut out, 8, VERSION);
        put32(
            &mut out,
            SECTION_TABLE_AT + SECTION_VERTICES * 4,
            group_at as u32,
        );
        put32(&mut out, HEADER_AT, HEADER_LEN as u32);
        put32(&mut out, HEADER_AT + 0x10, 2);
        put32(&mut out, HEADER_AT + 0x14, 1);
        put32(&mut out, HEADER_AT + 0x1C, 1);
        put32(&mut out, group_at, 0x28);
        put32(&mut out, group_at + 4, 1);
        let entry = group_at + 8 + 16;
        put32(&mut out, entry + 8, (name_at - group_at) as u32);
        put32(&mut out, entry + 12, (buffer_at - group_at) as u32);
        put32(&mut out, name_at - 4, 3);
        out[name_at..name_at + 3].copy_from_slice(b"vtx");
        put32(&mut out, buffer_at, 0x20);
        put32(&mut out, buffer_at + 8, data_at as u32);
        put32(&mut out, buffer_at + 0x10, 0);
        put32(&mut out, buffer_at + 0x14, 1);
        put32(&mut out, buffer_at + 0x18, 4);
        out[buffer_at + 0x1D] = 0xC;
        out[buffer_at + 0x1E..buffer_at + 0x20].copy_from_slice(&2_u16.to_be_bytes());
        for (index, value) in [1.0_f32, 2.0, 3.0, 4.0, 5.0, 6.0].iter().enumerate() {
            out[data_at + index * 4..data_at + index * 4 + 4].copy_from_slice(&value.to_be_bytes());
        }
        out
    }

    #[test]
    fn reads_the_header_and_vertex_buffers() {
        let bytes = fixture();
        let mdl0 = Mdl0::parse(&bytes, true).unwrap();
        assert_eq!(mdl0.vertex_count, 2);
        assert_eq!(mdl0.face_count, 1);
        assert_eq!(mdl0.matrices_count, 1);
        assert_eq!(mdl0.sections().count(), 1);
        let buffers = mdl0.buffers(SECTION_VERTICES).unwrap();
        assert_eq!(buffers.len(), 1);
        let buffer = &buffers[0];
        assert_eq!(buffer.name, "vtx");
        assert_eq!(buffer.components, 3);
        assert_eq!(buffer.stride_bytes(), 0xC);
        assert_eq!(buffer.values(), vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    }

    #[test]
    fn malformed_models_are_errors() {
        assert!(Mdl0::parse(b"MDL0", true).is_err());
        let mut bytes = fixture();
        put32(&mut bytes, 8, 8);
        assert!(matches!(
            Mdl0::parse(&bytes, true),
            Err(BrresError::UnsupportedVersion { .. })
        ));
        let mut bytes = fixture();
        put32(&mut bytes, SECTION_TABLE_AT + SECTION_VERTICES * 4, 0x10);
        assert!(matches!(
            Mdl0::parse(&bytes, true),
            Err(BrresError::BadGroup { .. })
        ));
    }
}
