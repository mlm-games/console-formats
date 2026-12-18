//! Yay0 run-length compression, shipped by N64 ROMs and early GameCube titles.
//!
//! Layout from the reverse engineering wiki (`Format:Yay0`) and the
//! `orthrus-ncompress` decoder: a 16-byte header (`Yay0`, the decompressed
//! size, the link table offset, the data offset), then 32-bit flag words. A set
//! flag bit copies one literal byte from the data stream; a clear one reads a
//! 16-bit link from the link stream: distance `(link & 0xFFF) + 1`, length
//! `(link >> 12) + 2`, or the next data-stream byte plus 0x12 when the length
//! nibble is zero.

pub const YAY0_MAGIC: [u8; 4] = *b"Yay0";

const HEADER_LEN: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Yay0Error {
    BadMagic { actual: [u8; 4] },
    Truncated { at: usize },
    TooLarge { size: usize },
}

impl std::fmt::Display for Yay0Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(
                f,
                "not Yay0 data: expected Yay0, found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::Truncated { at } => write!(f, "the Yay0 stream ends at {at:#x}"),
            Self::TooLarge { size } => {
                write!(
                    f,
                    "the Yay0 stream decodes to {size} bytes, too many to hold"
                )
            }
        }
    }
}

impl std::error::Error for Yay0Error {}

pub fn is_yay0(src: &[u8]) -> bool {
    src.get(..4) == Some(&YAY0_MAGIC[..])
}

pub fn decode(src: &[u8]) -> Result<Vec<u8>, Yay0Error> {
    if src.len() < 4 {
        return Err(Yay0Error::Truncated { at: 0 });
    }
    let magic = [src[0], src[1], src[2], src[3]];
    if magic != YAY0_MAGIC {
        return Err(Yay0Error::BadMagic { actual: magic });
    }
    if src.len() < HEADER_LEN {
        return Err(Yay0Error::Truncated { at: 4 });
    }
    let raw_size = u32::from_be_bytes([src[4], src[5], src[6], src[7]]) as usize;
    let links_at = u32::from_be_bytes([src[8], src[9], src[10], src[11]]) as usize;
    let data_at = u32::from_be_bytes([src[12], src[13], src[14], src[15]]) as usize;
    let mut out = Vec::new();
    out.try_reserve_exact(raw_size)
        .map_err(|_| Yay0Error::TooLarge { size: raw_size })?;
    let mut flags_cursor = HEADER_LEN;
    let mut links_cursor = links_at;
    let mut data_cursor = data_at;
    while out.len() < raw_size {
        let flags = *src
            .get(flags_cursor)
            .ok_or(Yay0Error::Truncated { at: flags_cursor })?;
        flags_cursor += 1;
        for bit in (0..8).rev() {
            if out.len() >= raw_size {
                break;
            }
            if flags & (1 << bit) != 0 {
                let byte = *src
                    .get(data_cursor)
                    .ok_or(Yay0Error::Truncated { at: data_cursor })?;
                data_cursor += 1;
                out.push(byte);
            } else {
                let first = *src
                    .get(links_cursor)
                    .ok_or(Yay0Error::Truncated { at: links_cursor })?;
                let second = *src
                    .get(links_cursor + 1)
                    .ok_or(Yay0Error::Truncated { at: links_cursor })?;
                links_cursor += 2;
                let distance = (usize::from(first & 0x0F) << 8) | usize::from(second);
                let mut length = usize::from(first >> 4);
                if length == 0 {
                    length = usize::from(
                        *src.get(data_cursor)
                            .ok_or(Yay0Error::Truncated { at: data_cursor })?,
                    ) + 0x12;
                    data_cursor += 1;
                } else {
                    length += 2;
                }
                let start = out
                    .len()
                    .checked_sub(distance + 1)
                    .ok_or(Yay0Error::Truncated { at: links_cursor })?;
                for step in 0..length {
                    let byte = out
                        .get(start + step)
                        .copied()
                        .ok_or(Yay0Error::Truncated { at: links_cursor })?;
                    out.push(byte);
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn literal_stream(payload: &[u8]) -> Vec<u8> {
        let flags_len = payload.len().div_ceil(8);
        let data_at = HEADER_LEN + flags_len;
        let mut out = Vec::new();
        out.extend_from_slice(&YAY0_MAGIC);
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        out.extend_from_slice(&(data_at as u32).to_be_bytes());
        out.extend_from_slice(&(data_at as u32).to_be_bytes());
        for chunk in payload.chunks(8) {
            let mut flags = 0_u8;
            for bit in 0..chunk.len() {
                flags |= 1 << (7 - bit);
            }
            out.push(flags);
        }
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn literals_decode() {
        let payload = b"hello yay0";
        assert_eq!(decode(&literal_stream(payload)).unwrap(), payload);
    }

    #[test]
    fn back_reference_decodes() {
        let mut src = Vec::new();
        src.extend_from_slice(&YAY0_MAGIC);
        src.extend_from_slice(&8_u32.to_be_bytes());
        src.extend_from_slice(&0x11_u32.to_be_bytes());
        src.extend_from_slice(&0x13_u32.to_be_bytes());
        src.push(0xF0);
        src.extend_from_slice(&[0x20, 0x03]);
        src.extend_from_slice(b"abcd");
        assert_eq!(decode(&src).unwrap(), b"abcdabcd");
    }

    #[test]
    fn long_back_reference_decodes() {
        let mut src = Vec::new();
        src.extend_from_slice(&YAY0_MAGIC);
        src.extend_from_slice(&22_u32.to_be_bytes());
        src.extend_from_slice(&0x11_u32.to_be_bytes());
        src.extend_from_slice(&0x13_u32.to_be_bytes());
        src.push(0xF0);
        src.extend_from_slice(&[0x00, 0x03]);
        src.extend_from_slice(b"abcd");
        src.push(0x00);
        assert_eq!(decode(&src).unwrap(), b"abcdabcdabcdabcdabcdab");
    }

    #[test]
    fn malformed_streams_are_errors() {
        assert_eq!(decode(b"Yay").unwrap_err(), Yay0Error::Truncated { at: 0 });
        assert!(matches!(
            decode(b"Nope0123456789abcdef").unwrap_err(),
            Yay0Error::BadMagic { .. }
        ));
        let mut src = literal_stream(b"ab");
        src.truncate(17);
        assert!(matches!(
            decode(&src).unwrap_err(),
            Yay0Error::Truncated { .. }
        ));
        let mut early = Vec::new();
        early.extend_from_slice(&YAY0_MAGIC);
        early.extend_from_slice(&4_u32.to_be_bytes());
        early.extend_from_slice(&0x11_u32.to_be_bytes());
        early.extend_from_slice(&0x11_u32.to_be_bytes());
        early.push(0x00);
        early.extend_from_slice(&[0x00, 0x05]);
        assert!(decode(&early).is_err());
    }
}
