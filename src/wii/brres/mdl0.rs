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

pub const SECTION_BONES: usize = 1;
pub const SECTION_VERTICES: usize = 2;
pub const SECTION_NORMALS: usize = 3;
pub const SECTION_COLORS: usize = 4;
pub const SECTION_UVS: usize = 5;
pub const SECTION_MATERIALS: usize = 8;
pub const SECTION_TEVS: usize = 9;
pub const SECTION_OBJECTS: usize = 10;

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

#[derive(Debug, Clone, Copy)]
pub struct TextureLayer {
    pub texture_id: u32,
    pub palette_id: u32,
    pub wrap_u: u32,
    pub wrap_v: u32,
    pub min_filter: u32,
    pub mag_filter: u32,
    pub lod_bias: f32,
    pub max_anisotropy: u32,
    pub clamp_bias: u8,
    pub texel_interpolate: u8,
}

impl TextureLayer {
    fn parse(src: &[u8], at: usize, big: bool) -> Result<Self, BrresError> {
        let header = bytes::slice_at(src, at, 0x34).ok_or(BrresError::Truncated { at })?;
        let word = |offset: usize| -> Result<u32, BrresError> {
            let value = if big {
                bytes::be32_at(header, offset)
            } else {
                bytes::le32_at(header, offset)
            };
            value.ok_or(BrresError::Truncated { at })
        };
        Ok(Self {
            texture_id: word(0x10)?,
            palette_id: word(0x14)?,
            wrap_u: word(0x18)?,
            wrap_v: word(0x1C)?,
            min_filter: word(0x20)?,
            mag_filter: word(0x24)?,
            lod_bias: f32_at(header, 0x28, big)?,
            max_anisotropy: word(0x2C)?,
            clamp_bias: header[0x30],
            texel_interpolate: header[0x31],
        })
    }
}

#[derive(Debug)]
pub struct Material<'a> {
    pub name: &'a str,
    pub index: u32,
    pub flags: u32,
    pub texgens: u8,
    pub light_channels: u8,
    pub shader_stages: u8,
    pub indirect_textures: u8,
    pub culling: u32,
    pub depth_test: u8,
    pub light_set: u8,
    pub fog: u8,
    pub indirect_methods: [u8; 4],
    pub shader_at: Option<usize>,
    pub texture_count: u32,
    pub texture_flags: u32,
    pub palette_flags: u32,
    pub layers: Vec<TextureLayer>,
}

#[derive(Debug, Clone, Copy)]
pub struct Tev<'a> {
    pub name: &'a str,
    pub index: u32,
    pub stage_count: u8,
    pub tex_scales: [u8; 8],
}

#[derive(Debug, Clone, Copy)]
pub struct Bone<'a> {
    pub name: &'a str,
    pub index: u32,
    pub id: u32,
    pub flags: u32,
    pub scale: [f32; 3],
    pub rotation: [f32; 3],
    pub translation: [f32; 3],
    pub bounding_min: [f32; 3],
    pub bounding_max: [f32; 3],
    pub parent: i32,
    pub first_child: i32,
    pub next_sibling: i32,
    pub previous_sibling: i32,
    pub user_data: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct Object<'a> {
    pub name: &'a str,
    pub index: u32,
    pub bone_index: i32,
    pub vertex_count: u32,
    pub face_count: u32,
    pub vertex_group: u16,
    pub normal_group: u16,
    pub color_groups: [u16; 2],
    pub uv_groups: [u16; 8],
    /// The GX vertex declaration, offset from the field at 0x20.
    pub vertex_declaration_at: usize,
    /// The GX vertex data, offset from the field at 0x24.
    pub vertex_data_at: usize,
    /// The bone table, an absolute file offset.
    pub bone_table_at: Option<usize>,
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

    /// The TEV records of section 9: shader stage count and texture scale indices.
    pub fn tevs(&self) -> Result<Vec<Tev<'a>>, BrresError> {
        let group = self.section(SECTION_TEVS).ok_or(BrresError::BadHeader {
            at: SECTION_TABLE_AT,
            detail: "TEV section is empty",
        })?;
        let mut out = Vec::with_capacity(group.len());
        for entry in group.entries() {
            out.push(Tev::parse(self.src, entry.data_at, self.big, entry.name)?);
        }
        Ok(out)
    }

    /// The materials of section 8, with their texture layers.
    pub fn materials(&self) -> Result<Vec<Material<'a>>, BrresError> {
        let group = self
            .section(SECTION_MATERIALS)
            .ok_or(BrresError::BadHeader {
                at: SECTION_TABLE_AT,
                detail: "material section is empty",
            })?;
        let mut out = Vec::with_capacity(group.len());
        for entry in group.entries() {
            out.push(Material::parse(
                self.src,
                entry.data_at,
                self.big,
                entry.name,
            )?);
        }
        Ok(out)
    }

    /// The bones of section 1, in index-group order.
    pub fn bones(&self) -> Result<Vec<Bone<'a>>, BrresError> {
        let group = self.section(SECTION_BONES).ok_or(BrresError::BadHeader {
            at: SECTION_TABLE_AT,
            detail: "bone section is empty",
        })?;
        let mut out = Vec::with_capacity(group.len());
        for entry in group.entries() {
            out.push(Bone::parse(self.src, entry.data_at, self.big, entry.name)?);
        }
        Ok(out)
    }

    /// The objects (polygons) of section 10: buffer group indices, counts and GX code offsets.
    pub fn objects(&self) -> Result<Vec<Object<'a>>, BrresError> {
        let group = self.section(SECTION_OBJECTS).ok_or(BrresError::BadHeader {
            at: SECTION_TABLE_AT,
            detail: "object section is empty",
        })?;
        let mut out = Vec::with_capacity(group.len());
        for entry in group.entries() {
            out.push(Object::parse(
                self.src,
                entry.data_at,
                self.big,
                entry.name,
            )?);
        }
        Ok(out)
    }
}

impl<'a> Tev<'a> {
    fn parse(src: &'a [u8], at: usize, big: bool, name: &'a str) -> Result<Self, BrresError> {
        let header = bytes::slice_at(src, at, 0x18).ok_or(BrresError::Truncated { at })?;
        let index = if big {
            bytes::be32_at(header, 8)
        } else {
            bytes::le32_at(header, 8)
        }
        .ok_or(BrresError::Truncated { at })?;
        let mut tex_scales = [0_u8; 8];
        tex_scales
            .copy_from_slice(bytes::slice_at(header, 0x10, 8).ok_or(BrresError::Truncated { at })?);
        Ok(Self {
            name,
            index,
            stage_count: header[0x0C],
            tex_scales,
        })
    }
}

impl<'a> Material<'a> {
    fn parse(src: &'a [u8], at: usize, big: bool, name: &'a str) -> Result<Self, BrresError> {
        let header = bytes::slice_at(src, at, 0x148).ok_or(BrresError::Truncated { at })?;
        let word = |offset: usize| -> Result<u32, BrresError> {
            let value = if big {
                bytes::be32_at(header, offset)
            } else {
                bytes::le32_at(header, offset)
            };
            value.ok_or(BrresError::Truncated { at })
        };
        let absolute = |field: usize| -> Result<Option<usize>, BrresError> {
            let value = word(field)? as i32;
            if value == 0 {
                return Ok(None);
            }
            if value < 0 || value as usize >= src.len() {
                return Err(BrresError::BadHeader {
                    at,
                    detail: "material offset out of range",
                });
            }
            Ok(Some(value as usize))
        };
        let shader_at = absolute(0x28)?;
        let texture_count = word(0x2C)?;
        let layer_at = absolute(0x30)?;
        let mut indirect_methods = [0_u8; 4];
        indirect_methods
            .copy_from_slice(bytes::slice_at(header, 0x20, 4).ok_or(BrresError::Truncated { at })?);
        let mut layers = Vec::new();
        if texture_count != 0 {
            let layer_at = layer_at.ok_or(BrresError::BadHeader {
                at,
                detail: "material has textures but no layer table",
            })?;
            for index in 0..texture_count as usize {
                let layer = layer_at
                    .checked_add(index * 0x34)
                    .ok_or(BrresError::BadHeader {
                        at,
                        detail: "layer table overflow",
                    })?;
                layers.push(TextureLayer::parse(src, layer, big)?);
            }
        }
        Ok(Self {
            name,
            index: word(0x0C)?,
            flags: word(0x10)?,
            texgens: header[0x14],
            light_channels: header[0x15],
            shader_stages: header[0x16],
            indirect_textures: header[0x17],
            culling: word(0x18)?,
            depth_test: header[0x1C],
            light_set: header[0x1D],
            fog: header[0x1E],
            indirect_methods,
            shader_at,
            texture_count,
            texture_flags: word(0x40)?,
            palette_flags: word(0x144)?,
            layers,
        })
    }
}

impl<'a> Bone<'a> {
    fn parse(src: &'a [u8], at: usize, big: bool, name: &'a str) -> Result<Self, BrresError> {
        let header = bytes::slice_at(src, at, 0xD0).ok_or(BrresError::Truncated { at })?;
        let word = |offset: usize| -> Result<u32, BrresError> {
            let value = if big {
                bytes::be32_at(header, offset)
            } else {
                bytes::le32_at(header, offset)
            };
            value.ok_or(BrresError::Truncated { at })
        };
        let floats = |offset: usize| -> Result<[f32; 3], BrresError> {
            let mut values = [0.0; 3];
            for (index, value) in values.iter_mut().enumerate() {
                let at = offset + index * 4;
                *value = f32_at(header, at, big)?;
            }
            Ok(values)
        };
        Ok(Self {
            name,
            index: word(0x0C)?,
            id: word(0x10)?,
            flags: word(0x14)?,
            scale: floats(0x20)?,
            rotation: floats(0x2C)?,
            translation: floats(0x38)?,
            bounding_min: floats(0x44)?,
            bounding_max: floats(0x50)?,
            parent: word(0x5C)? as i32,
            first_child: word(0x60)? as i32,
            next_sibling: word(0x64)? as i32,
            previous_sibling: word(0x68)? as i32,
            user_data: word(0x6C)? as i32,
        })
    }
}

impl<'a> Object<'a> {
    fn parse(src: &'a [u8], at: usize, big: bool, name: &'a str) -> Result<Self, BrresError> {
        let header = bytes::slice_at(src, at, 0x68).ok_or(BrresError::Truncated { at })?;
        let word = |offset: usize| -> Result<u32, BrresError> {
            let value = if big {
                bytes::be32_at(header, offset)
            } else {
                bytes::le32_at(header, offset)
            };
            value.ok_or(BrresError::Truncated { at })
        };
        let half = |offset: usize| -> Result<u16, BrresError> {
            let value = if big {
                bytes::be16_at(header, offset)
            } else {
                bytes::le16_at(header, offset)
            };
            value.ok_or(BrresError::Truncated { at })
        };
        let relative = |field: usize, base: usize| -> Result<usize, BrresError> {
            let value = word(field)? as i32;
            let target = at as i64 + base as i64 + i64::from(value);
            if target < 0 || target as usize >= src.len() {
                return Err(BrresError::BadHeader {
                    at,
                    detail: "object offset out of range",
                });
            }
            Ok(target as usize)
        };
        let vertex_declaration_at = relative(0x20, 0x20)?;
        let vertex_data_at = relative(0x2C, 0x24)?;
        let bone_table = word(0x64)? as i32;
        let bone_table_at = if bone_table == 0 {
            None
        } else if bone_table < 0 || bone_table as usize >= src.len() {
            return Err(BrresError::BadHeader {
                at,
                detail: "bone table out of range",
            });
        } else {
            Some(bone_table as usize)
        };
        let mut color_groups = [0_u16; 2];
        for (index, slot) in color_groups.iter_mut().enumerate() {
            *slot = half(0x4C + index * 2)?;
        }
        let mut uv_groups = [0_u16; 8];
        for (index, slot) in uv_groups.iter_mut().enumerate() {
            *slot = half(0x50 + index * 2)?;
        }
        Ok(Self {
            name,
            index: word(0x3C)?,
            bone_index: word(0x08)? as i32,
            vertex_count: word(0x40)?,
            face_count: word(0x44)?,
            vertex_group: half(0x48)?,
            normal_group: half(0x4A)?,
            color_groups,
            uv_groups,
            vertex_declaration_at,
            vertex_data_at,
            bone_table_at,
        })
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
        };
        let count = count.ok_or(BrresError::Truncated { at: at + 0x1E })?;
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
        let size = 0x800;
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
        let object_group_at = 0x140_usize;
        let object_name_at = 0x16C_usize;
        let object_at = 0x180_usize;
        put32(
            &mut out,
            SECTION_TABLE_AT + SECTION_OBJECTS * 4,
            object_group_at as u32,
        );
        put32(&mut out, object_group_at, 0x28);
        put32(&mut out, object_group_at + 4, 1);
        let entry = object_group_at + 8 + 16;
        put32(
            &mut out,
            entry + 8,
            (object_name_at - object_group_at) as u32,
        );
        put32(&mut out, entry + 12, (object_at - object_group_at) as u32);
        put32(&mut out, object_name_at - 4, 3);
        out[object_name_at..object_name_at + 3].copy_from_slice(b"obj");
        put32(&mut out, object_at, 0x68);
        put32(&mut out, object_at + 0x20, 0x40);
        put32(&mut out, object_at + 0x2C, 0x48);
        put32(&mut out, object_at + 0x3C, 7);
        put32(&mut out, object_at + 0x40, 3);
        put32(&mut out, object_at + 0x44, 1);
        out[object_at + 0x4A..object_at + 0x4C].copy_from_slice(&1_u16.to_be_bytes());
        out[object_at + 0x4C..object_at + 0x4E].copy_from_slice(&2_u16.to_be_bytes());
        out[object_at + 0x4E..object_at + 0x50].copy_from_slice(&3_u16.to_be_bytes());
        for index in 0..8_u16 {
            let slot = object_at + 0x50 + usize::from(index) * 2;
            out[slot..slot + 2].copy_from_slice(&(4 + index).to_be_bytes());
        }
        let bone_group_at = 0x200_usize;
        let bone_name_at = 0x22C_usize;
        let bone_at = 0x240_usize;
        put32(
            &mut out,
            SECTION_TABLE_AT + SECTION_BONES * 4,
            bone_group_at as u32,
        );
        put32(&mut out, bone_group_at, 0x28);
        put32(&mut out, bone_group_at + 4, 1);
        let entry = bone_group_at + 8 + 16;
        put32(&mut out, entry + 8, (bone_name_at - bone_group_at) as u32);
        put32(&mut out, entry + 12, (bone_at - bone_group_at) as u32);
        put32(&mut out, bone_name_at - 4, 4);
        out[bone_name_at..bone_name_at + 4].copy_from_slice(b"bone");
        put32(&mut out, bone_at, 0xD0);
        put32(&mut out, bone_at + 0x0C, 2);
        put32(&mut out, bone_at + 0x10, 5);
        put32(&mut out, bone_at + 0x14, 0x11);
        for (index, value) in [1.0_f32, 2.0, 3.0, 4.0, 5.0, 6.0].iter().enumerate() {
            let slot = bone_at + 0x20 + index * 4;
            out[slot..slot + 4].copy_from_slice(&value.to_be_bytes());
        }
        put32(&mut out, bone_at + 0x5C, 0xFFFF_FFFF);
        put32(&mut out, bone_at + 0x60, 8);
        put32(&mut out, bone_at + 0x64, 9);
        put32(&mut out, bone_at + 0x68, 0xFFFF_FFFF);
        let material_group_at = 0x340_usize;
        let material_name_at = 0x36C_usize;
        let material_at = 0x380_usize;
        let layer_at = 0x500_usize;
        let shader_at = 0x600_usize;
        put32(
            &mut out,
            SECTION_TABLE_AT + SECTION_MATERIALS * 4,
            material_group_at as u32,
        );
        put32(&mut out, material_group_at, 0x28);
        put32(&mut out, material_group_at + 4, 1);
        let entry = material_group_at + 8 + 16;
        put32(
            &mut out,
            entry + 8,
            (material_name_at - material_group_at) as u32,
        );
        put32(
            &mut out,
            entry + 12,
            (material_at - material_group_at) as u32,
        );
        put32(&mut out, material_name_at - 4, 3);
        out[material_name_at..material_name_at + 3].copy_from_slice(b"mat");
        put32(&mut out, material_at, 0x418);
        put32(&mut out, material_at + 0x0C, 3);
        put32(&mut out, material_at + 0x10, 0xF);
        out[material_at + 0x14..material_at + 0x18].copy_from_slice(&[1, 2, 3, 4]);
        put32(&mut out, material_at + 0x18, 2);
        out[material_at + 0x1C..material_at + 0x1F].copy_from_slice(&[1, 5, 6]);
        out[material_at + 0x20..material_at + 0x24].copy_from_slice(&[7, 8, 9, 10]);
        put32(&mut out, material_at + 0x28, shader_at as u32);
        put32(&mut out, material_at + 0x2C, 2);
        put32(&mut out, material_at + 0x30, layer_at as u32);
        put32(&mut out, material_at + 0x40, 0x3);
        put32(&mut out, material_at + 0x144, 0x1);
        put32(&mut out, layer_at + 0x10, 1);
        put32(&mut out, layer_at + 0x14, 2);
        put32(&mut out, layer_at + 0x18, 1);
        put32(&mut out, layer_at + 0x1C, 2);
        put32(&mut out, layer_at + 0x20, 3);
        put32(&mut out, layer_at + 0x24, 4);
        put32(&mut out, layer_at + 0x28, 0.5_f32.to_bits());
        put32(&mut out, layer_at + 0x2C, 2);
        out[layer_at + 0x30] = 1;
        put32(&mut out, layer_at + 0x34 + 0x10, 3);
        let tev_group_at = 0x700_usize;
        let tev_name_at = 0x72C_usize;
        let tev_at = 0x740_usize;
        put32(
            &mut out,
            SECTION_TABLE_AT + SECTION_TEVS * 4,
            tev_group_at as u32,
        );
        put32(&mut out, tev_group_at, 0x28);
        put32(&mut out, tev_group_at + 4, 1);
        let entry = tev_group_at + 8 + 16;
        put32(&mut out, entry + 8, (tev_name_at - tev_group_at) as u32);
        put32(&mut out, entry + 12, (tev_at - tev_group_at) as u32);
        put32(&mut out, tev_name_at - 4, 3);
        out[tev_name_at..tev_name_at + 3].copy_from_slice(b"tev");
        put32(&mut out, tev_at, 0x18);
        put32(&mut out, tev_at + 8, 1);
        out[tev_at + 0x0C] = 2;
        out[tev_at + 0x10..tev_at + 0x18].copy_from_slice(&[0, 1, 2, 3, 4, 5, 6, 7]);
        out
    }

    #[test]
    fn reads_the_header_and_vertex_buffers() {
        let bytes = fixture();
        let mdl0 = Mdl0::parse(&bytes, true).unwrap();
        assert_eq!(mdl0.vertex_count, 2);
        assert_eq!(mdl0.face_count, 1);
        assert_eq!(mdl0.matrices_count, 1);
        assert_eq!(mdl0.sections().count(), 5);
        let buffers = mdl0.buffers(SECTION_VERTICES).unwrap();
        assert_eq!(buffers.len(), 1);
        let buffer = &buffers[0];
        assert_eq!(buffer.name, "vtx");
        assert_eq!(buffer.components, 3);
        assert_eq!(buffer.stride_bytes(), 0xC);
        assert_eq!(buffer.values(), vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        let objects = mdl0.objects().unwrap();
        assert_eq!(objects.len(), 1);
        let object = objects[0];
        assert_eq!(object.name, "obj");
        assert_eq!(object.index, 7);
        assert_eq!(object.vertex_count, 3);
        assert_eq!(object.face_count, 1);
        assert_eq!(object.normal_group, 1);
        assert_eq!(object.color_groups, [2, 3]);
        assert_eq!(object.uv_groups[0], 4);
        assert_eq!(object.vertex_declaration_at, 0x1E0);
        assert_eq!(object.vertex_data_at, 0x1EC);
        assert_eq!(object.bone_table_at, None);
        let bones = mdl0.bones().unwrap();
        assert_eq!(bones.len(), 1);
        let bone = bones[0];
        assert_eq!(bone.name, "bone");
        assert_eq!(bone.index, 2);
        assert_eq!(bone.id, 5);
        assert_eq!(bone.flags, 0x11);
        assert_eq!(bone.scale, [1.0, 2.0, 3.0]);
        assert_eq!(bone.rotation, [4.0, 5.0, 6.0]);
        assert_eq!(bone.parent, -1);
        assert_eq!(bone.first_child, 8);
        assert_eq!(bone.next_sibling, 9);
        assert_eq!(bone.previous_sibling, -1);
        let materials = mdl0.materials().unwrap();
        assert_eq!(materials.len(), 1);
        let material = &materials[0];
        assert_eq!(material.name, "mat");
        assert_eq!(material.index, 3);
        assert_eq!(material.flags, 0xF);
        assert_eq!(material.texgens, 1);
        assert_eq!(material.light_channels, 2);
        assert_eq!(material.shader_stages, 3);
        assert_eq!(material.indirect_textures, 4);
        assert_eq!(material.culling, 2);
        assert_eq!(material.depth_test, 1);
        assert_eq!(material.light_set, 5);
        assert_eq!(material.fog, 6);
        assert_eq!(material.indirect_methods, [7, 8, 9, 10]);
        assert_eq!(material.shader_at, Some(0x600));
        assert_eq!(material.texture_count, 2);
        assert_eq!(material.texture_flags, 0x3);
        assert_eq!(material.palette_flags, 0x1);
        assert_eq!(material.layers.len(), 2);
        assert_eq!(material.layers[0].texture_id, 1);
        assert_eq!(material.layers[0].palette_id, 2);
        assert_eq!(material.layers[0].wrap_u, 1);
        assert_eq!(material.layers[0].min_filter, 3);
        assert_eq!(material.layers[0].mag_filter, 4);
        assert_eq!(material.layers[0].lod_bias, 0.5);
        assert_eq!(material.layers[0].max_anisotropy, 2);
        assert_eq!(material.layers[0].clamp_bias, 1);
        assert_eq!(material.layers[1].texture_id, 3);
        let tevs = mdl0.tevs().unwrap();
        assert_eq!(tevs.len(), 1);
        assert_eq!(tevs[0].name, "tev");
        assert_eq!(tevs[0].index, 1);
        assert_eq!(tevs[0].stage_count, 2);
        assert_eq!(tevs[0].tex_scales, [0, 1, 2, 3, 4, 5, 6, 7]);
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
