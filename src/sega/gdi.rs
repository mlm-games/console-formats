//! Dreamcast GDI track lists: the text descriptor of a GD-ROM dump.
//!
//! Layout from dreamcast.wiki (GDI format): the first line is the track count,
//! then one line per track with its number, start LBA, track type (4 data, 0
//! audio), sector size (2352 raw or 2048), file name and file offset. The
//! Dreamcast boots from the data track's IP.BIN.

use std::fmt;

pub const TRACK_TYPE_AUDIO: u32 = 0;
pub const TRACK_TYPE_DATA: u32 = 4;
pub const SECTOR_SIZE_RAW: u32 = 2352;
pub const SECTOR_SIZE_DATA: u32 = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub number: u32,
    pub lba: u32,
    pub track_type: u32,
    pub sector_size: u32,
    pub file: String,
    pub offset: u64,
}

impl Track {
    pub fn is_data(&self) -> bool {
        self.track_type == TRACK_TYPE_DATA
    }
}

#[derive(Debug)]
pub enum GdiError {
    MissingCount,
    BadCount { actual: String },
    MissingTrack { index: usize },
    BadField { index: usize, field: &'static str },
}

impl fmt::Display for GdiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCount => write!(f, "the GDI file has no track count"),
            Self::BadCount { actual } => {
                write!(f, "the GDI track count {actual:?} is not a number")
            }
            Self::MissingTrack { index } => write!(f, "the GDI file is missing track {index}"),
            Self::BadField { index, field } => {
                write!(f, "the GDI track {index} has no valid {field}")
            }
        }
    }
}

impl std::error::Error for GdiError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gdi {
    pub tracks: Vec<Track>,
}

impl Gdi {
    pub fn parse(src: &str) -> Result<Self, GdiError> {
        let mut lines = src
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'));
        let count_line = lines.next().ok_or(GdiError::MissingCount)?;
        let count: usize = count_line.parse().map_err(|_| GdiError::BadCount {
            actual: count_line.to_string(),
        })?;
        let mut tracks = Vec::with_capacity(count);
        for index in 0..count {
            let line = lines.next().ok_or(GdiError::MissingTrack { index })?;
            let mut fields = line.split_whitespace();
            let mut next = |field: &'static str| -> Result<String, GdiError> {
                fields
                    .next()
                    .map(str::to_string)
                    .ok_or(GdiError::BadField { index, field })
            };
            let number = next("track number")?;
            let lba = next("LBA")?;
            let track_type = next("track type")?;
            let sector_size = next("sector size")?;
            let file = next("file name")?;
            let offset = fields.next().unwrap_or("0");
            let parse = |value: &str| value.parse().ok();
            tracks.push(Track {
                number: parse(&number).ok_or(GdiError::BadField {
                    index,
                    field: "track number",
                })?,
                lba: parse(&lba).ok_or(GdiError::BadField {
                    index,
                    field: "LBA",
                })?,
                track_type: parse(&track_type).ok_or(GdiError::BadField {
                    index,
                    field: "track type",
                })?,
                sector_size: parse(&sector_size).ok_or(GdiError::BadField {
                    index,
                    field: "sector size",
                })?,
                file,
                offset: offset.parse().unwrap_or(0),
            });
        }
        Ok(Self { tracks })
    }

    /// The last data track, where the Dreamcast boot sector lives.
    pub fn data_track(&self) -> Option<&Track> {
        self.tracks.iter().rev().find(|track| track.is_data())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str =
        "3\n1 0 4 2352 track01.bin 0\n2 450 0 2352 track02.raw 0\n3 45000 4 2352 track03.bin 0\n";

    #[test]
    fn reads_the_track_list() {
        let gdi = Gdi::parse(SAMPLE).unwrap();
        assert_eq!(gdi.tracks.len(), 3);
        assert_eq!(gdi.tracks[0].number, 1);
        assert_eq!(gdi.tracks[0].track_type, TRACK_TYPE_DATA);
        assert!(!gdi.tracks[1].is_data());
        assert_eq!(gdi.tracks[1].track_type, TRACK_TYPE_AUDIO);
        assert_eq!(gdi.tracks[2].lba, 45000);
        assert_eq!(gdi.tracks[2].file, "track03.bin");
        assert_eq!(gdi.data_track().unwrap().number, 3);
    }

    #[test]
    fn malformed_lists_are_errors() {
        assert!(matches!(Gdi::parse(""), Err(GdiError::MissingCount)));
        assert!(matches!(Gdi::parse("x"), Err(GdiError::BadCount { .. })));
        assert!(matches!(
            Gdi::parse("2\n1 0 4 2352 a.bin 0\n"),
            Err(GdiError::MissingTrack { .. })
        ));
        assert!(matches!(
            Gdi::parse("1\n1 0 4\n"),
            Err(GdiError::BadField { .. })
        ));
    }
}
