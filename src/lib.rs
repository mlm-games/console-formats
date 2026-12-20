//! Readers for console game formats, organised by platform.
//!
//! Each platform module owns the on-disc formats of one console family purely
//! as data: [`atari`] is Atari (Lynx cartridges), [`ctr`] is the 3DS (NCSD/NCCH containers, SMDH metadata, CSAR
//! sound archives), [`gc`]
//! is GameCube
//! (disc/FST, RARC/Yaz0 archives, J3D animation chunks, J2D panes, DZS stage
//! tables, THP movies, BTI/GX textures, the Dolphin FIFO `.dff` container and
//! memory card saves),
//! [`mattel`] is Mattel (Intellivision Intellicart images), [`nec`] is NEC (PC Engine HuCards), [`n64`] is Nintendo 64 (ROM header and byte orders, RDP texture formats,
//! VADPCM audio),
//! [`philips`] is CD-i (volume descriptors, directory records), [`pokemini`] is the Pokémon Mini (cartridge headers), [`sega`] is Sega (Mega Drive and 32X cartridge headers), [`snk`] is SNK (Neo Geo Pocket ROMs), [`sony`] is Sony (PARAM.SFO metadata), [`wii`] is Wii,
//! [`wiiu`] is Wii U (WUD/WUX disc images, RPX/RPL executables, NW4F layout
//! files, GX2 textures), [`xbox`] is Xbox and Xbox 360 (XEX2 executables, XDVDFS disc images),
//! and [`common`] holds what more than one family ships (Yaz0/Yay0, SARC,
//! AAMP, DSP audio and its ADPCM codec, the NW4F resource header).
//!
//! Parsers have no rendering or game types.

/// An archive of named entries.
pub trait Archive<'a> {
    /// Why a read can fail.
    type Error;

    /// The bytes stored at a path.
    fn read(&self, path: &str) -> Result<&'a [u8], Self::Error>;

    fn len(&self) -> usize;

    fn is_empty(&self) -> bool;
}

/// An image with dimensions that decodes to RGBA8.
pub trait Texture {
    /// Why a decode can fail.
    type Error;

    fn width(&self) -> usize;

    fn height(&self) -> usize;

    fn decode_rgba(&self) -> Result<Vec<u8>, Self::Error>;
}

pub mod atari;
pub mod common;
pub mod ctr;
pub mod fujitsu;
pub mod gba;
pub mod gc;
pub mod mattel;
pub mod msx;
pub mod n64;
pub mod nec;
pub mod philips;
pub mod pokemini;
pub mod sega;
pub mod snk;
pub mod sony;
pub mod three_do;
pub mod virtualboy;
pub mod wii;
pub mod wiiu;
pub mod xbox;
