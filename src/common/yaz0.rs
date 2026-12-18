//! Yaz0 run-length compression, shared by every Nintendo platform that ships it.

pub const YAZ0_MAGIC: [u8; 4] = *b"Yaz0";

const HEADER_LEN: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Yaz0Error {
    BadMagic { actual: [u8; 4] },
    Truncated { at: usize },
    TooLarge { size: usize },
}

impl std::fmt::Display for Yaz0Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic { actual } => write!(
                f,
                "not Yaz0 data: expected Yaz0, found {:?}",
                String::from_utf8_lossy(actual)
            ),
            Self::Truncated { at } => write!(f, "the Yaz0 stream ends at {at:#x}"),
            Self::TooLarge { size } => {
                write!(
                    f,
                    "the Yaz0 stream decodes to {size} bytes, too many to hold"
                )
            }
        }
    }
}

impl std::error::Error for Yaz0Error {}

pub fn is_yaz0(src: &[u8]) -> bool {
    src.get(..4) == Some(&YAZ0_MAGIC[..])
}

pub fn decode(src: &[u8]) -> Result<Vec<u8>, Yaz0Error> {
    if src.len() < 4 {
        return Err(Yaz0Error::Truncated { at: 0 });
    }
    let magic = [src[0], src[1], src[2], src[3]];
    if magic != YAZ0_MAGIC {
        return Err(Yaz0Error::BadMagic { actual: magic });
    }
    if src.len() < HEADER_LEN {
        return Err(Yaz0Error::Truncated { at: 4 });
    }
    let raw_size = u32::from_be_bytes([src[4], src[5], src[6], src[7]]) as usize;
    let mut out = Vec::new();
    out.try_reserve_exact(raw_size)
        .map_err(|_| Yaz0Error::TooLarge { size: raw_size })?;
    let mut cursor = HEADER_LEN;
    while out.len() < raw_size {
        let flags = *src.get(cursor).ok_or(Yaz0Error::Truncated { at: cursor })?;
        cursor += 1;
        for bit in (0..8).rev() {
            if out.len() >= raw_size {
                break;
            }
            if flags & (1 << bit) != 0 {
                let byte = *src.get(cursor).ok_or(Yaz0Error::Truncated { at: cursor })?;
                cursor += 1;
                out.push(byte);
            } else {
                let first = *src.get(cursor).ok_or(Yaz0Error::Truncated { at: cursor })?;
                let second = *src
                    .get(cursor + 1)
                    .ok_or(Yaz0Error::Truncated { at: cursor })?;
                cursor += 2;
                let distance = (usize::from(first & 0x0F) << 8) | usize::from(second);
                let mut length = usize::from(first >> 4);
                if length == 0 {
                    length =
                        usize::from(*src.get(cursor).ok_or(Yaz0Error::Truncated { at: cursor })?)
                            + 0x12;
                    cursor += 1;
                } else {
                    length += 2;
                }
                let start = out
                    .len()
                    .checked_sub(distance + 1)
                    .ok_or(Yaz0Error::Truncated { at: cursor })?;
                for step in 0..length {
                    let byte = out
                        .get(start + step)
                        .copied()
                        .ok_or(Yaz0Error::Truncated { at: cursor })?;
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
        let mut out = Vec::new();
        out.extend_from_slice(&YAZ0_MAGIC);
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        out.extend_from_slice(&[0; 8]);
        for chunk in payload.chunks(8) {
            out.push(0xFF);
            out.extend_from_slice(chunk);
        }
        out
    }

    #[test]
    fn literals_decode() {
        let payload = b"hello yaz0";
        assert_eq!(decode(&literal_stream(payload)).unwrap(), payload);
    }

    #[test]
    fn back_reference_decodes() {
        let mut src = Vec::new();
        src.extend_from_slice(&YAZ0_MAGIC);
        src.extend_from_slice(&8_u32.to_be_bytes());
        src.extend_from_slice(&[0; 8]);
        src.push(0xF0);
        src.extend_from_slice(b"abcd");
        src.extend_from_slice(&[0x20, 0x03]);
        assert_eq!(decode(&src).unwrap(), b"abcdabcd");
    }

    #[test]
    fn malformed_streams_are_errors() {
        assert_eq!(decode(b"Yaz").unwrap_err(), Yaz0Error::Truncated { at: 0 });
        assert!(matches!(
            decode(b"Nope0123456789abcdef").unwrap_err(),
            Yaz0Error::BadMagic { .. }
        ));
        let mut src = literal_stream(b"ab");
        src.truncate(17);
        assert!(matches!(
            decode(&src).unwrap_err(),
            Yaz0Error::Truncated { .. }
        ));
        let mut early = Vec::new();
        early.extend_from_slice(&YAZ0_MAGIC);
        early.extend_from_slice(&4_u32.to_be_bytes());
        early.extend_from_slice(&[0; 8]);
        early.push(0x00);
        early.extend_from_slice(&[0x00, 0x05]);
        assert!(decode(&early).is_err());
    }
}
