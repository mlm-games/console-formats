//! The U8 archive (Wii and GameCube SDK `ARC`): a 12-byte node table over a name table, the same
//! entry shape as the GC FST, with file data after the header.

use crate::common::bytes;

const MAGIC: u32 = 0x55AA_382D;
const NODE_LEN: usize = 12;
const TYPE_MASK: u32 = 0xFF00_0000;
const NAME_MASK: u32 = 0x00FF_FFFF;
const TYPE_DIR: u32 = 0x0100_0000;

#[derive(Debug)]
pub enum U8Error {
    BadMagic { actual: u32 },
    Truncated { at: usize },
    BadHeader { at: usize, detail: &'static str },
    BadNode { index: usize, detail: &'static str },
    MissingPath { path: String },
    NotAFile { path: String },
}

impl std::fmt::Display for U8Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(f, "not a U8 archive: magic {actual:#010x}"),
            Self::Truncated { at } => write!(f, "the U8 archive ends at {at:#x}"),
            Self::BadHeader { at, detail } => write!(f, "bad U8 header at {at:#x}: {detail}"),
            Self::BadNode { index, detail } => write!(f, "bad U8 node {index}: {detail}"),
            Self::MissingPath { path } => write!(f, "the archive holds no {path}"),
            Self::NotAFile { path } => write!(f, "{path} is not a file"),
        }
    }
}

impl std::error::Error for U8Error {}

#[derive(Debug, Clone, Copy)]
struct Node {
    name_at: usize,
    dir: bool,
    offset: u32,
    size_or_end: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    pub name: &'a [u8],
    pub dir: bool,
    /// The file's bytes, empty for a directory.
    pub data: &'a [u8],
}

impl<'a> Entry<'a> {
    pub fn name(&self) -> Option<&'a str> {
        std::str::from_utf8(self.name).ok()
    }
}

#[derive(Debug)]
pub struct U8<'a> {
    src: &'a [u8],
    names_at: usize,
    data_at: usize,
    nodes: Vec<Node>,
}

impl<'a> crate::Archive<'a> for U8<'a> {
    type Error = U8Error;

    fn read(&self, path: &str) -> Result<&'a [u8], Self::Error> {
        U8::read(self, path)
    }

    fn len(&self) -> usize {
        U8::len(self)
    }

    fn is_empty(&self) -> bool {
        U8::is_empty(self)
    }
}

impl<'a> U8<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, U8Error> {
        let magic = bytes::be32_at(src, 0).ok_or(U8Error::Truncated { at: 0 })?;
        if magic != MAGIC {
            return Err(U8Error::BadMagic { actual: magic });
        }
        let root_at = bytes::be32_at(src, 4).ok_or(U8Error::Truncated { at: 4 })? as usize;
        let header_size = bytes::be32_at(src, 8).ok_or(U8Error::Truncated { at: 8 })? as usize;
        let data_at = bytes::be32_at(src, 0xC).ok_or(U8Error::Truncated { at: 0xC })? as usize;
        if root_at < 0x20 || root_at.checked_add(NODE_LEN).map(|end| end > src.len()) != Some(false)
        {
            return Err(U8Error::BadHeader {
                at: 4,
                detail: "root node out of range",
            });
        }
        let count =
            bytes::be32_at(src, root_at + 8).ok_or(U8Error::Truncated { at: root_at })? as usize;
        if count == 0 {
            return Err(U8Error::BadHeader {
                at: root_at,
                detail: "no root node",
            });
        }
        let nodes_end = root_at
            .checked_add(count.checked_mul(NODE_LEN).ok_or(U8Error::BadHeader {
                at: root_at,
                detail: "node table overflow",
            })?)
            .ok_or(U8Error::BadHeader {
                at: root_at,
                detail: "node table overflow",
            })?;
        if header_size < nodes_end || header_size > data_at || data_at > src.len() {
            return Err(U8Error::BadHeader {
                at: 8,
                detail: "header size or data offset out of range",
            });
        }
        let mut nodes = Vec::with_capacity(count);
        for index in 0..count {
            let at = root_at + index * NODE_LEN;
            let word = bytes::be32_at(src, at).ok_or(U8Error::Truncated { at })?;
            let name_at = (word & NAME_MASK) as usize;
            if nodes_end
                .checked_add(name_at)
                .filter(|&at| at < header_size)
                .and_then(|at| bytes::c_str_at(&src[..header_size], at))
                .is_none()
            {
                return Err(U8Error::BadNode {
                    index,
                    detail: "name offset out of range",
                });
            }
            let dir = word & TYPE_MASK == TYPE_DIR;
            let offset = bytes::be32_at(src, at + 4).ok_or(U8Error::Truncated { at })?;
            let size_or_end = bytes::be32_at(src, at + 8).ok_or(U8Error::Truncated { at })?;
            if dir {
                let end = size_or_end as usize;
                if end <= index || end > count {
                    return Err(U8Error::BadNode {
                        index,
                        detail: "directory range out of bounds",
                    });
                }
            } else if data_at
                .checked_add(offset as usize)
                .and_then(|start| start.checked_add(size_or_end as usize))
                .map(|end| end > src.len())
                != Some(false)
            {
                return Err(U8Error::BadNode {
                    index,
                    detail: "file range out of bounds",
                });
            }
            nodes.push(Node {
                name_at,
                dir,
                offset,
                size_or_end,
            });
        }
        if nodes[0].dir && nodes[0].size_or_end as usize != count {
            return Err(U8Error::BadNode {
                index: 0,
                detail: "root does not span the node table",
            });
        }
        Ok(Self {
            src,
            names_at: nodes_end,
            data_at,
            nodes,
        })
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    fn name(&self, node: Node) -> &'a [u8] {
        bytes::c_str_at(self.src, self.names_at + node.name_at).unwrap_or(&[])
    }

    fn entry(&self, index: usize) -> Entry<'a> {
        let node = self.nodes[index];
        let name = self.name(node);
        let data = if node.dir {
            &[][..]
        } else {
            let start = self.data_at + node.offset as usize;
            &self.src[start..start + node.size_or_end as usize]
        };
        Entry {
            name,
            dir: node.dir,
            data,
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = Entry<'a>> + '_ {
        (0..self.nodes.len()).map(|index| self.entry(index))
    }

    pub fn paths(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![(0_usize, String::new())];
        while let Some((index, prefix)) = stack.pop() {
            let node = self.nodes[index];
            let name = String::from_utf8_lossy(self.name(node)).into_owned();
            let path = if prefix.is_empty() {
                name
            } else if name.is_empty() {
                prefix.clone()
            } else {
                format!("{prefix}/{name}")
            };
            if !node.dir && index != 0 {
                out.push(path.clone());
            }
            let end = if node.dir {
                node.size_or_end as usize
            } else {
                index + 1
            };
            let mut children = Vec::new();
            let mut child = index + 1;
            while child < end {
                children.push(child);
                child = if self.nodes[child].dir {
                    self.nodes[child].size_or_end as usize
                } else {
                    child + 1
                };
            }
            for child in children.into_iter().rev() {
                stack.push((child, path.clone()));
            }
        }
        out.sort();
        out
    }

    pub fn read(&self, path: &str) -> Result<&'a [u8], U8Error> {
        let mut index = 0_usize;
        let mut parts = path
            .split('/')
            .filter(|part| !part.is_empty() && *part != ".")
            .peekable();
        while let Some(part) = parts.next() {
            let node = self.nodes[index];
            if !node.dir {
                return Err(U8Error::MissingPath {
                    path: path.to_owned(),
                });
            }
            let end = node.size_or_end as usize;
            let mut found = None;
            let mut child = index + 1;
            while child < end {
                let candidate = self.nodes[child];
                let name = self.name(candidate);
                if name == part.as_bytes() {
                    found = Some(child);
                    break;
                }
                child = if candidate.dir {
                    candidate.size_or_end as usize
                } else {
                    child + 1
                };
            }
            let Some(found) = found else {
                return Err(U8Error::MissingPath {
                    path: path.to_owned(),
                });
            };
            index = found;
        }
        let node = self.nodes[index];
        if node.dir {
            return Err(U8Error::NotAFile {
                path: path.to_owned(),
            });
        }
        let start = self.data_at + node.offset as usize;
        Ok(&self.src[start..start + node.size_or_end as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn align(value: usize, to: usize) -> usize {
        value.div_ceil(to) * to
    }

    fn fixture() -> Vec<u8> {
        let names: &[u8] = b"\0a.bin\0dir\0b.bin\0";
        let root_at = 0x20_usize;
        let count = 4_usize;
        let header_size = root_at + count * NODE_LEN + names.len();
        let data_at = align(header_size, 0x20);
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC.to_be_bytes());
        out.extend_from_slice(&(root_at as u32).to_be_bytes());
        out.extend_from_slice(&(header_size as u32).to_be_bytes());
        out.extend_from_slice(&(data_at as u32).to_be_bytes());
        out.resize(root_at, 0);
        // root: name "", parent itself, spans all nodes
        out.extend_from_slice(&0x0100_0000_u32.to_be_bytes());
        out.extend_from_slice(&0_u32.to_be_bytes());
        out.extend_from_slice(&(count as u32).to_be_bytes());
        // a.bin at data 0, 2 bytes
        out.extend_from_slice(&1_u32.to_be_bytes());
        out.extend_from_slice(&0_u32.to_be_bytes());
        out.extend_from_slice(&2_u32.to_be_bytes());
        // dir spans nodes 2..4
        out.extend_from_slice(&(0x0100_0007_u32).to_be_bytes());
        out.extend_from_slice(&0_u32.to_be_bytes());
        out.extend_from_slice(&4_u32.to_be_bytes());
        // dir/b.bin at data 2, 2 bytes
        out.extend_from_slice(&11_u32.to_be_bytes());
        out.extend_from_slice(&2_u32.to_be_bytes());
        out.extend_from_slice(&2_u32.to_be_bytes());
        out.extend_from_slice(names);
        out.resize(data_at, 0);
        out.extend_from_slice(b"AABB");
        out
    }

    #[test]
    fn reads_nested_paths() {
        let bytes = fixture();
        let archive = U8::parse(&bytes).unwrap();
        assert_eq!(archive.len(), 4);
        assert_eq!(archive.read("a.bin").unwrap(), b"AA");
        assert_eq!(archive.read("dir/b.bin").unwrap(), b"BB");
        assert_eq!(archive.paths(), vec!["a.bin", "dir/b.bin"]);
        assert!(matches!(archive.read("dir"), Err(U8Error::NotAFile { .. })));
        assert!(matches!(
            archive.read("nope"),
            Err(U8Error::MissingPath { .. })
        ));
    }

    #[test]
    fn malformed_archives_are_errors() {
        assert!(matches!(
            U8::parse(b"short").unwrap_err(),
            U8Error::BadMagic { .. }
        ));
        let mut bytes = fixture();
        bytes[3] = 0;
        assert!(matches!(
            U8::parse(&bytes).unwrap_err(),
            U8Error::BadMagic { .. }
        ));
        let mut bytes = fixture();
        bytes.truncate(bytes.len() - 1);
        assert!(matches!(
            U8::parse(&bytes).unwrap_err(),
            U8Error::BadNode { .. }
        ));
    }
}
