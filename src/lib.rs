//! Readers for console game formats, organised by platform.
//!
//! Each platform module owns the on-disc formats of one console family purely
//! as data: [`ctr`] is the 3DS (NCSD/NCCH containers), [`gc`] is GameCube
//! (disc/FST, RARC/Yaz0 archives, J3D animation chunks, J2D panes, DZS stage
//! tables, THP movies, BTI/GX textures, and the Dolphin FIFO `.dff` container),
//! [`wii`] is Wii, [`wiiu`] is Wii U
//! (NW4F layout files, GX2 textures), and [`common`] holds what more than one
//! family ships (Yaz0, SARC, AAMP, the NW4F resource header).
//!
//! Parsers have no rendering or game types.

pub mod common;
pub mod ctr;
pub mod gc;
pub mod wii;
pub mod wiiu;
