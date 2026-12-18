//! Bounds-checked byte reads over a borrowed buffer.

pub fn u8_at(src: &[u8], at: usize) -> Option<u8> {
    src.get(at).copied()
}

pub fn be16_at(src: &[u8], at: usize) -> Option<u16> {
    let bytes = src.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

pub fn le16_at(src: &[u8], at: usize) -> Option<u16> {
    let bytes = src.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

pub fn be32_at(src: &[u8], at: usize) -> Option<u32> {
    let bytes = src.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

pub fn le32_at(src: &[u8], at: usize) -> Option<u32> {
    let bytes = src.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

pub fn be64_at(src: &[u8], at: usize) -> Option<u64> {
    let bytes = src.get(at..at.checked_add(8)?)?;
    Some(u64::from_be_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]))
}

pub fn le64_at(src: &[u8], at: usize) -> Option<u64> {
    let bytes = src.get(at..at.checked_add(8)?)?;
    Some(u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]))
}

pub fn be_f32_at(src: &[u8], at: usize) -> Option<f32> {
    be32_at(src, at).map(f32::from_bits)
}

pub fn le_f32_at(src: &[u8], at: usize) -> Option<f32> {
    le32_at(src, at).map(f32::from_bits)
}

pub fn slice_at(src: &[u8], at: usize, len: usize) -> Option<&[u8]> {
    src.get(at..at.checked_add(len)?)
}

/// The bytes of a NUL-terminated string, without the terminator.
pub fn c_str_at(src: &[u8], at: usize) -> Option<&[u8]> {
    let rest = src.get(at..)?;
    let end = rest.iter().position(|&byte| byte == 0)?;
    Some(&rest[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_stay_in_bounds() {
        let src = [0x12, 0x34, 0x56, 0x78, 0x9A, b'a', b'b', 0];
        assert_eq!(be16_at(&src, 0), Some(0x1234));
        assert_eq!(le16_at(&src, 0), Some(0x3412));
        assert_eq!(be32_at(&src, 0), Some(0x1234_5678));
        assert_eq!(le32_at(&src, 0), Some(0x7856_3412));
        assert_eq!(be32_at(&src, 5), None);
        assert_eq!(slice_at(&src, 4, 4), Some(&src[4..8]));
        assert_eq!(slice_at(&src, 6, 4), None);
        assert_eq!(c_str_at(&src, 5), Some(&b"ab"[..]));
        assert_eq!(c_str_at(&src, 8), None);
    }
}
