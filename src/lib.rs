//! Readers for console game formats, organised by platform.
//!
//! Each platform module owns the on-disc formats of one console family purely
//! as data: [`gc`] is GameCube (disc/FST, RARC/Yaz0 archives, J3D animation
//! chunks, J2D panes, DZS stage tables, THP movies, BTI/GX textures, and
//! the Dolphin FIFO `.dff` container). Later platforms sit beside it
//! (`wii`, and so on) without touching the `gc` readers.
//!
//! Parsers have no rendering or game types.

pub mod gc;
