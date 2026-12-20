//! Virtual Boy cartridge headers (.vb, .vboy).
//!
//! Layout from the Sacred Tech Scroll and the official Virtual Boy programming
//! documentation (vbprog.txt): the 32-byte ROM header sits at 0xFFFFFDE0,
//! that is 0x220 bytes before the end of the image, and holds a 20-byte title
//! (Shift-JIS), five reserved bytes, a 2-byte maker code, a 4-byte game code
//! and the version byte.

pub const HEADER_FROM_END: usize = 0x220;
pub const HEADER_LEN: usize = 0x20;
pub const TITLE_LEN: usize = 0x14;
pub const RESERVED_LEN: usize = 5;
pub const MAKER_CODE_AT: usize = TITLE_LEN + RESERVED_LEN;
pub const MAKER_CODE_LEN: usize = 2;
pub const GAME_CODE_AT: usize = MAKER_CODE_AT + MAKER_CODE_LEN;
pub const GAME_CODE_LEN: usize = 4;
pub const VERSION_AT: usize = GAME_CODE_AT + GAME_CODE_LEN;

#[derive(Debug)]
pub enum VbError {
    Truncated { at: usize },
}

impl std::fmt::Display for VbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { at } => write!(f, "the Virtual Boy image is too short at {at:#x}"),
        }
    }
}

impl std::error::Error for VbError {}

#[derive(Debug, Clone, Copy)]
pub struct Header<'a> {
    /// The 20-byte title, Shift-JIS, usually NUL padded.
    pub title: &'a [u8],
    pub maker_code: &'a [u8],
    pub game_code: &'a [u8],
    pub version: u8,
}

impl<'a> Header<'a> {
    pub fn parse(src: &'a [u8]) -> Result<Self, VbError> {
        let at = src
            .len()
            .checked_sub(HEADER_FROM_END)
            .ok_or(VbError::Truncated { at: src.len() })?;
        let header = src
            .get(at..at + HEADER_LEN)
            .ok_or(VbError::Truncated { at })?;
        Ok(Self {
            title: &header[..TITLE_LEN],
            maker_code: &header[MAKER_CODE_AT..MAKER_CODE_AT + MAKER_CODE_LEN],
            game_code: &header[GAME_CODE_AT..GAME_CODE_AT + GAME_CODE_LEN],
            version: header[VERSION_AT],
        })
    }

    /// The title up to its first NUL.
    pub fn title_str(&self) -> &'a str {
        let end = self
            .title
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(self.title.len());
        std::str::from_utf8(&self.title[..end]).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut out = vec![0_u8; 0x1000];
        let at = out.len() - HEADER_FROM_END;
        out[at..at + 9].copy_from_slice(b"TEST GAME");
        out[at + MAKER_CODE_AT..at + MAKER_CODE_AT + 2].copy_from_slice(b"NM");
        out[at + GAME_CODE_AT..at + GAME_CODE_AT + 4].copy_from_slice(b"TEST");
        out[at + VERSION_AT] = 1;
        out
    }

    #[test]
    fn reads_the_header() {
        let bytes = fixture();
        let header = Header::parse(&bytes).unwrap();
        assert_eq!(header.title_str(), "TEST GAME");
        assert_eq!(header.maker_code, b"NM");
        assert_eq!(header.game_code, b"TEST");
        assert_eq!(header.version, 1);
    }

    #[test]
    fn short_images_are_errors() {
        assert!(matches!(Header::parse(&[]), Err(VbError::Truncated { .. })));
        assert!(matches!(
            Header::parse(&[0; HEADER_FROM_END - 1]),
            Err(VbError::Truncated { .. })
        ));
        assert!(Header::parse(&[0; HEADER_FROM_END]).is_ok());
    }
}
