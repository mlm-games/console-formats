//! Wii U executables (RPX/RPL): the Cafe ELF32 container and its sections.
//!
//! Layout from WiiUBrew (RPL) and the Cafe ELF header write-ups: a
//! big-endian PowerPC ELF32 with no program headers, section headers used for
//! loading, and sections that may be zlib-compressed. The RPL-specific
//! section types are the export, import, CRC and file-info tables. Section
//! names come from the section header string table.

use crate::common::bytes;

pub const ELF_MAGIC: [u8; 4] = [0x7F, b'E', b'L', b'F'];
pub const ELF_CLASS_32: u8 = 1;
pub const ELF_DATA_MSB: u8 = 2;
pub const ET_RPL: u16 = 0xFE01;
pub const EM_PPC: u16 = 0x14;

pub const SHT_RPL_EXPORTS: u32 = 0x8000_0001;
pub const SHT_RPL_IMPORTS: u32 = 0x8000_0002;
pub const SHT_RPL_CRCS: u32 = 0x8000_0003;
pub const SHT_RPL_FILEINFO: u32 = 0x8000_0004;
pub const SHF_COMPRESSED: u32 = 0x0800_0000;

pub const HEADER_LEN: usize = 0x34;
pub const SECTION_HEADER_LEN: usize = 0x28;

const TYPE_AT: usize = 0x10;
const MACHINE_AT: usize = 0x12;
const ENTRY_AT: usize = 0x18;
const SECTION_TABLE_AT: usize = 0x20;
const SECTION_ENTRY_SIZE_AT: usize = 0x2E;
const SECTION_COUNT_AT: usize = 0x30;
const SECTION_NAMES_AT: usize = 0x32;

#[derive(Debug)]
pub enum RpxError {
    Truncated { at: usize },
    BadMagic { actual: [u8; 4] },
    BadClass { actual: u8 },
    BadEndian { actual: u8 },
    BadHeader { at: usize, detail: &'static str },
    BadName { at: usize },
}

impl std::fmt::Display for RpxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the RPX file ends at {at:#x}"),
            Self::BadMagic { actual } => write!(
                f,
                "not an ELF file: found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::BadClass { actual } => write!(f, "ELF class {actual} is not 32-bit"),
            Self::BadEndian { actual } => write!(f, "ELF data {actual} is not big-endian"),
            Self::BadHeader { at, detail } => write!(f, "bad RPX header at {at:#x}: {detail}"),
            Self::BadName { at } => write!(f, "the RPX section name at {at:#x} is not UTF-8"),
        }
    }
}

impl std::error::Error for RpxError {}

#[derive(Debug, Clone, Copy)]
pub struct Section<'a> {
    pub name: &'a str,
    pub section_type: u32,
    pub flags: u32,
    pub address: u32,
    pub offset: u32,
    pub size: u32,
    pub link: u32,
    pub info: u32,
    pub alignment: u32,
    pub entry_size: u32,
    data: &'a [u8],
}

impl<'a> Section<'a> {
    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    pub fn is_compressed(&self) -> bool {
        self.flags & SHF_COMPRESSED != 0
    }

    /// A compressed section's declared decompressed size and zlib payload,
    /// after the 6-byte header the Cafe linker prepends.
    pub fn compressed(&self) -> Option<(u32, &'a [u8])> {
        if !self.is_compressed() {
            return None;
        }
        let size = bytes::be32_at(self.data, 0)?;
        Some((size, self.data.get(6..)?))
    }
}

/// One symbol an export section names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Export<'a> {
    pub address: u32,
    pub name: &'a str,
}

/// An import section's entry count and the library it imports from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Import<'a> {
    pub count: u32,
    pub library: &'a str,
}

impl<'a> Section<'a> {
    /// The symbols named by an export section.
    pub fn exports(&self) -> Option<Vec<Export<'a>>> {
        if self.section_type != SHT_RPL_EXPORTS {
            return None;
        }
        let count = bytes::be32_at(self.data, 0)? as usize;
        let mut out = Vec::new();
        for index in 0..count {
            let at = index.checked_mul(8)?.checked_add(8)?;
            let address = bytes::be32_at(self.data, at)?;
            let name_at = bytes::be32_at(self.data, at + 4)? as usize;
            let name = bytes::c_str_at(self.data, name_at)?;
            let name = std::str::from_utf8(name).ok()?;
            out.push(Export { address, name });
        }
        Some(out)
    }

    /// The CRC32 words a CRC section stores, one per section.
    pub fn crcs(&self) -> Option<Vec<u32>> {
        if self.section_type != SHT_RPL_CRCS {
            return None;
        }
        let mut out = Vec::with_capacity(self.data.len() / 4);
        for index in 0..self.data.len() / 4 {
            out.push(bytes::be32_at(self.data, index * 4)?);
        }
        Some(out)
    }

    /// An import section's entry count and library name.
    pub fn import(&self) -> Option<Import<'a>> {
        if self.section_type != SHT_RPL_IMPORTS {
            return None;
        }
        let count = bytes::be32_at(self.data, 0)?;
        let library = bytes::c_str_at(self.data, 8)?;
        let library = std::str::from_utf8(library).ok()?;
        Some(Import { count, library })
    }
}

#[derive(Debug)]
pub struct Rpx<'a> {
    pub file_type: u16,
    pub machine: u16,
    pub entry: u32,
    sections: Vec<Section<'a>>,
}

impl<'a> Rpx<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, RpxError> {
        let magic = src.get(..4).ok_or(RpxError::Truncated { at: 0 })?;
        if magic != &ELF_MAGIC[..] {
            return Err(RpxError::BadMagic {
                actual: [magic[0], magic[1], magic[2], magic[3]],
            });
        }
        let class = *src.get(4).ok_or(RpxError::Truncated { at: 4 })?;
        if class != ELF_CLASS_32 {
            return Err(RpxError::BadClass { actual: class });
        }
        let endian = *src.get(5).ok_or(RpxError::Truncated { at: 5 })?;
        if endian != ELF_DATA_MSB {
            return Err(RpxError::BadEndian { actual: endian });
        }
        let file_type = bytes::be16_at(src, TYPE_AT).ok_or(RpxError::Truncated { at: TYPE_AT })?;
        let machine =
            bytes::be16_at(src, MACHINE_AT).ok_or(RpxError::Truncated { at: MACHINE_AT })?;
        let entry = bytes::be32_at(src, ENTRY_AT).ok_or(RpxError::Truncated { at: ENTRY_AT })?;
        let table_at = bytes::be32_at(src, SECTION_TABLE_AT).ok_or(RpxError::Truncated {
            at: SECTION_TABLE_AT,
        })? as usize;
        let entry_size = usize::from(bytes::be16_at(src, SECTION_ENTRY_SIZE_AT).ok_or(
            RpxError::Truncated {
                at: SECTION_ENTRY_SIZE_AT,
            },
        )?);
        if entry_size != SECTION_HEADER_LEN {
            return Err(RpxError::BadHeader {
                at: SECTION_ENTRY_SIZE_AT,
                detail: "section header size is not 0x28",
            });
        }
        let count = usize::from(bytes::be16_at(src, SECTION_COUNT_AT).ok_or(
            RpxError::Truncated {
                at: SECTION_COUNT_AT,
            },
        )?);
        let names_index = usize::from(bytes::be16_at(src, SECTION_NAMES_AT).ok_or(
            RpxError::Truncated {
                at: SECTION_NAMES_AT,
            },
        )?);
        let table_len = count.checked_mul(entry_size).ok_or(RpxError::BadHeader {
            at: SECTION_COUNT_AT,
            detail: "section table overflows",
        })?;
        bytes::slice_at(src, table_at, table_len).ok_or(RpxError::Truncated { at: table_at })?;
        let names = section_header(src, table_at, names_index, entry_size)?;
        let names_data = bytes::slice_at(src, names.1 as usize, names.2 as usize).ok_or(
            RpxError::Truncated {
                at: names.1 as usize,
            },
        )?;
        let mut sections = Vec::with_capacity(count);
        for index in 0..count {
            let at = table_at + index * entry_size;
            let name_offset = bytes::be32_at(src, at).ok_or(RpxError::Truncated { at })?;
            let name =
                bytes::c_str_at(names_data, name_offset as usize).ok_or(RpxError::BadHeader {
                    at,
                    detail: "section name out of range",
                })?;
            let name = std::str::from_utf8(name).map_err(|_| RpxError::BadName { at })?;
            let offset = bytes::be32_at(src, at + 0x10).ok_or(RpxError::Truncated { at })?;
            let size = bytes::be32_at(src, at + 0x14).ok_or(RpxError::Truncated { at })?;
            let data = bytes::slice_at(src, offset as usize, size as usize).unwrap_or(&[]);
            sections.push(Section {
                name,
                section_type: bytes::be32_at(src, at + 4).ok_or(RpxError::Truncated { at })?,
                flags: bytes::be32_at(src, at + 8).ok_or(RpxError::Truncated { at })?,
                address: bytes::be32_at(src, at + 0xC).ok_or(RpxError::Truncated { at })?,
                offset,
                size,
                link: bytes::be32_at(src, at + 0x18).ok_or(RpxError::Truncated { at })?,
                info: bytes::be32_at(src, at + 0x1C).ok_or(RpxError::Truncated { at })?,
                alignment: bytes::be32_at(src, at + 0x20).ok_or(RpxError::Truncated { at })?,
                entry_size: bytes::be32_at(src, at + 0x24).ok_or(RpxError::Truncated { at })?,
                data,
            });
        }
        Ok(Self {
            file_type,
            machine,
            entry,
            sections,
        })
    }

    pub fn sections(&self) -> &[Section<'a>] {
        &self.sections
    }

    pub fn section(&self, name: &str) -> Option<&Section<'a>> {
        self.sections.iter().find(|section| section.name == name)
    }

    pub fn section_by_type(&self, section_type: u32) -> Option<&Section<'a>> {
        self.sections
            .iter()
            .find(|section| section.section_type == section_type)
    }
}

fn section_header(
    src: &[u8],
    table_at: usize,
    index: usize,
    entry_size: usize,
) -> Result<(u32, u32, u32), RpxError> {
    let at = table_at
        .checked_add(index.checked_mul(entry_size).ok_or(RpxError::BadHeader {
            at: table_at,
            detail: "section index overflows",
        })?)
        .ok_or(RpxError::BadHeader {
            at: table_at,
            detail: "section index overflows",
        })?;
    Ok((
        bytes::be32_at(src, at).ok_or(RpxError::Truncated { at })?,
        bytes::be32_at(src, at + 0x10).ok_or(RpxError::Truncated { at })?,
        bytes::be32_at(src, at + 0x14).ok_or(RpxError::Truncated { at })?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE_AT: usize = 0x40;
    const NAMES_AT: usize = 0x110;

    fn fixture() -> Vec<u8> {
        let names: &[u8] = b"\0.shstrtab\0.text\0.fexports\0.fimport_coreinit\0";
        let mut out = vec![0_u8; 0x1A0];
        out[..4].copy_from_slice(&ELF_MAGIC);
        out[4] = ELF_CLASS_32;
        out[5] = ELF_DATA_MSB;
        out[6] = 1;
        out[TYPE_AT..TYPE_AT + 2].copy_from_slice(&ET_RPL.to_be_bytes());
        out[MACHINE_AT..MACHINE_AT + 2].copy_from_slice(&EM_PPC.to_be_bytes());
        out[ENTRY_AT..ENTRY_AT + 4].copy_from_slice(&0x0200_0000_u32.to_be_bytes());
        out[SECTION_TABLE_AT..SECTION_TABLE_AT + 4]
            .copy_from_slice(&(TABLE_AT as u32).to_be_bytes());
        out[SECTION_ENTRY_SIZE_AT..SECTION_ENTRY_SIZE_AT + 2]
            .copy_from_slice(&(SECTION_HEADER_LEN as u16).to_be_bytes());
        out[SECTION_COUNT_AT..SECTION_COUNT_AT + 2].copy_from_slice(&5_u16.to_be_bytes());
        out[SECTION_NAMES_AT..SECTION_NAMES_AT + 2].copy_from_slice(&1_u16.to_be_bytes());
        out[NAMES_AT..NAMES_AT + names.len()].copy_from_slice(names);

        let names_section = TABLE_AT + SECTION_HEADER_LEN;
        out[names_section..names_section + 4].copy_from_slice(&1_u32.to_be_bytes());
        out[names_section + 4..names_section + 8].copy_from_slice(&3_u32.to_be_bytes());
        out[names_section + 0x10..names_section + 0x14]
            .copy_from_slice(&(NAMES_AT as u32).to_be_bytes());
        out[names_section + 0x14..names_section + 0x18]
            .copy_from_slice(&(names.len() as u32).to_be_bytes());

        let text = TABLE_AT + SECTION_HEADER_LEN * 2;
        out[text..text + 4].copy_from_slice(&11_u32.to_be_bytes());
        out[text + 4..text + 8].copy_from_slice(&1_u32.to_be_bytes());
        out[text + 8..text + 12].copy_from_slice(&6_u32.to_be_bytes());
        out[text + 0xC..text + 0x10].copy_from_slice(&0x0200_0000_u32.to_be_bytes());
        out[text + 0x10..text + 0x14].copy_from_slice(&0x140_u32.to_be_bytes());
        out[text + 0x14..text + 0x18].copy_from_slice(&4_u32.to_be_bytes());
        out[0x140..0x144].copy_from_slice(&[0xAA; 4]);

        let exports = TABLE_AT + SECTION_HEADER_LEN * 3;
        out[exports..exports + 4].copy_from_slice(&17_u32.to_be_bytes());
        out[exports + 4..exports + 8].copy_from_slice(&SHT_RPL_EXPORTS.to_be_bytes());
        out[exports + 0x10..exports + 0x14].copy_from_slice(&0x150_u32.to_be_bytes());
        out[exports + 0x14..exports + 0x18].copy_from_slice(&0x1D_u32.to_be_bytes());
        out[0x150..0x154].copy_from_slice(&1_u32.to_be_bytes());
        out[0x158..0x15C].copy_from_slice(&0x0200_0010_u32.to_be_bytes());
        out[0x15C..0x160].copy_from_slice(&0x18_u32.to_be_bytes());
        out[0x168..0x16D].copy_from_slice(b"main\0");

        let imports = TABLE_AT + SECTION_HEADER_LEN * 4;
        out[imports..imports + 4].copy_from_slice(&27_u32.to_be_bytes());
        out[imports + 4..imports + 8].copy_from_slice(&SHT_RPL_IMPORTS.to_be_bytes());
        out[imports + 0x10..imports + 0x14].copy_from_slice(&0x180_u32.to_be_bytes());
        out[imports + 0x14..imports + 0x18].copy_from_slice(&0x11_u32.to_be_bytes());
        out[0x180..0x184].copy_from_slice(&1_u32.to_be_bytes());
        out[0x188..0x191].copy_from_slice(b"coreinit\0");
        out
    }

    #[test]
    fn reads_the_sections() {
        let bytes = fixture();
        let rpx = Rpx::parse(&bytes).unwrap();
        assert_eq!(rpx.file_type, ET_RPL);
        assert_eq!(rpx.machine, EM_PPC);
        assert_eq!(rpx.entry, 0x0200_0000);
        assert_eq!(rpx.sections().len(), 5);
        let text = rpx.section(".text").unwrap();
        assert_eq!(text.address, 0x0200_0000);
        assert_eq!(text.flags, 6);
        assert_eq!(text.data(), &[0xAA; 4]);
        assert!(!text.is_compressed());
        assert!(text.compressed().is_none());
        assert_eq!(rpx.section(".shstrtab").unwrap().section_type, 3);
        assert!(rpx.section(".missing").is_none());
        assert_eq!(
            rpx.section_by_type(SHT_RPL_EXPORTS)
                .unwrap()
                .exports()
                .unwrap(),
            [Export {
                address: 0x0200_0010,
                name: "main"
            }]
        );
        assert_eq!(
            rpx.section(".fimport_coreinit").unwrap().import().unwrap(),
            Import {
                count: 1,
                library: "coreinit"
            }
        );
        assert!(rpx.section(".text").unwrap().exports().is_none());
        assert!(rpx.section(".text").unwrap().import().is_none());
    }

    #[test]
    fn compressed_sections_expose_their_payload() {
        let mut bytes = fixture();
        bytes[0x140..0x144].copy_from_slice(&7_u32.to_be_bytes());
        bytes[0x146..0x148].copy_from_slice(&[0x78, 0x9C]);
        let text = TABLE_AT + SECTION_HEADER_LEN * 2;
        bytes[text + 8..text + 12].copy_from_slice(&SHF_COMPRESSED.to_be_bytes());
        bytes[text + 0x14..text + 0x18].copy_from_slice(&8_u32.to_be_bytes());
        let rpx = Rpx::parse(&bytes).unwrap();
        let section = rpx.section(".text").unwrap();
        assert!(section.is_compressed());
        let (size, payload) = section.compressed().unwrap();
        assert_eq!(size, 7);
        assert_eq!(payload, &[0x78, 0x9C]);
    }

    fn section(section_type: u32, data: &[u8]) -> Section<'_> {
        Section {
            name: "",
            section_type,
            flags: 0,
            address: 0,
            offset: 0,
            size: data.len() as u32,
            link: 0,
            info: 0,
            alignment: 0,
            entry_size: 0,
            data,
        }
    }

    #[test]
    fn crc_sections_expose_their_words() {
        let data = [0_u8, 0, 0, 1, 0, 0, 0, 2];
        assert_eq!(section(SHT_RPL_CRCS, &data).crcs().unwrap(), [1, 2]);
        assert!(section(SHT_RPL_EXPORTS, &[]).crcs().is_none());
    }

    #[test]
    fn malformed_files_are_errors() {
        assert!(matches!(Rpx::parse(&[]), Err(RpxError::Truncated { .. })));
        assert!(matches!(
            Rpx::parse(b"NOPE"),
            Err(RpxError::BadMagic { .. })
        ));
        let mut bytes = fixture();
        bytes[4] = 2;
        assert!(matches!(Rpx::parse(&bytes), Err(RpxError::BadClass { .. })));
        let mut bytes = fixture();
        bytes[5] = 1;
        assert!(matches!(
            Rpx::parse(&bytes),
            Err(RpxError::BadEndian { .. })
        ));
        let mut bytes = fixture();
        bytes[SECTION_TABLE_AT..SECTION_TABLE_AT + 4].copy_from_slice(&0xFFFF_u32.to_be_bytes());
        assert!(matches!(
            Rpx::parse(&bytes),
            Err(RpxError::Truncated { .. })
        ));
    }
}
