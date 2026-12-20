use console_formats::atari::{jaguar::Image as JaguarImage, lynx::Header as LynxHeader};
use console_formats::common::{
    aamp::Aamp, audio, dsp::Dsp, nw4f::ResourceFile, sarc::Sarc, yay0, yaz0,
};
use console_formats::ctr::{
    cia::Cia, csar::Csar, exefs::Exefs, ncch::Ncch, ncsd::Ncsd, romfs::RomFs, smdh::Smdh,
};
use console_formats::fujitsu::d77::Image as D77Image;
use console_formats::gba::tile::{self, Bpp};
use console_formats::gc::{
    banner::Banner,
    image::{self, Format},
    memcard::{DirectoryEntry, Gci},
};
use console_formats::mattel::intellivision::Image as Intellicart;
use console_formats::msx::cartridge::Header as MsxHeader;
use console_formats::n64::{
    audio::Aifc,
    rom::{RomHeader, check_code},
    tex,
};
use console_formats::nec::hucard::Rom as HuCard;
use console_formats::philips::cdi::{DirectoryRecord as CdiRecord, VolumeDescriptor as CdiVolume};
use console_formats::pokemini::cartridge::Cartridge as PokemonMiniCartridge;
use console_formats::sega::{gdi::Gdi, ipbin::IpBin, megadrive::Header as MegaDriveHeader};
use console_formats::snk::ngp::Header as NgpHeader;
use console_formats::sony::param_sfo::ParamSfo;
use console_formats::three_do::opera::Disc as ThreeDoDisc;
use console_formats::virtualboy::cartridge::Header as VirtualBoyHeader;
use console_formats::wii::{
    arc::U8,
    brres::{Brres, mdl0::Mdl0, tex0::Tex0},
    brstm::Brstm,
    tpl::Tpl,
};
use console_formats::wiiu::{
    bffnt::Bffnt,
    bflim::Bflim,
    bflyt::Bflyt,
    bfres::Bfres,
    bfstm::Bfstm,
    gtx::Gtx,
    gx2::TextureDescriptor,
    rpx::Rpx,
    wfs::Wfs,
    wud::{DiscHeader, Fst, PartitionTable},
    wux::Wux,
};
use console_formats::xbox::{xdvdfs::Xdvdfs, xex::Xex};

fn next(state: &mut u64) -> u64 {
    let mut value = *state;
    value ^= value << 13;
    value ^= value >> 7;
    value ^= value << 17;
    *state = value;
    value
}

fn feed(data: &[u8]) {
    let _ = Aamp::parse(data);
    let _ = ResourceFile::parse(data);
    let _ = Sarc::parse(data);
    let _ = audio::dsp_adpcm_decode(data, &[]);
    let _ = Dsp::parse(data);
    if data.len() >= 8 {
        let size = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
        if size <= 1 << 20 {
            let _ = yay0::decode(data);
            let _ = yaz0::decode(data);
        }
    }
    let _ = Cia::parse(data);
    let _ = Exefs::parse(data);
    let _ = Ncch::parse(data);
    let _ = Ncsd::parse(data);
    let _ = RomFs::parse(data);
    let _ = Smdh::parse(data);
    let _ = Csar::parse(data);
    let _ = DirectoryEntry::parse(data);
    let _ = Gci::parse(data);
    let _ = Banner::parse(data);
    let _ = image::decode(Format::Rgb5a3, 4, 4, data, &[]);
    let _ = image::decode(Format::Ci8, 8, 4, data, &[]);
    let _ = D77Image::parse(data);
    let _ = tile::decode(data, Bpp::Four, &[], 2, 2);
    let _ = tile::decode(data, Bpp::Eight, &[], 2, 2);
    let _ = Aifc::parse(data);
    let _ = RomHeader::parse(data);
    let _ = check_code(data);
    let _ = tex::decode(tex::TexFmt::Rgba16, 8, 8, data, &[]);
    let _ = U8::parse(data);
    let _ = Brres::parse(data);
    let _ = Mdl0::parse(data, true);
    let _ = Mdl0::parse(data, false);
    let _ = Tex0::parse(data, true);
    let _ = Tex0::parse(data, false);
    let _ = Brstm::parse(data);
    let _ = Tpl::parse(data);
    let _ = Bffnt::parse(data);
    let _ = Bflim::parse(data);
    let _ = Bflyt::parse(data);
    let _ = Bfres::parse(data);
    let _ = Bfstm::parse(data);
    let _ = Gtx::parse(data);
    let _ = TextureDescriptor::parse(data, 0);
    let _ = Wfs::parse(data);
    let _ = Rpx::parse(data);
    let _ = ParamSfo::parse(data);
    let _ = ThreeDoDisc::parse(data);
    let _ = Xex::parse(data);
    let _ = VirtualBoyHeader::parse(data);
    let _ = Xdvdfs::parse(data);
    let _ = LynxHeader::parse(data);
    let _ = JaguarImage::parse(data);
    let _ = NgpHeader::parse(data);
    let _ = HuCard::parse(data);
    let _ = MsxHeader::parse(data);
    let _ = Intellicart::parse(data);
    let _ = MegaDriveHeader::parse(data);
    let _ = IpBin::parse(data);
    let _ = Gdi::parse(&String::from_utf8_lossy(data));
    let _ = PokemonMiniCartridge::parse(data);
    let _ = CdiVolume::parse(data);
    let _ = CdiRecord::parse(data);
    let _ = DiscHeader::parse(data);
    let _ = PartitionTable::parse(data);
    let _ = Fst::parse(data);
    let _ = Wux::parse(data);
}

#[test]
fn parsers_never_panic_on_arbitrary_bytes() {
    let mut state = 0x1234_5678_9ABC_DEF0_u64;
    for _ in 0..2000 {
        let len = (next(&mut state) % 512) as usize;
        let mut data = Vec::with_capacity(len);
        for _ in 0..len {
            data.push(next(&mut state) as u8);
        }
        feed(&data);
    }
    let magics: [&[u8; 4]; 26] = [
        b"Yaz0", b"Yay0", b"SARC", b"AAMP", b"bres", b"RSTM", b"FFNT", b"FLIM", b"FLYT", b"FRES",
        b"FSTM", b"Gfx2", b"IVFC", b"NCSD", b"NCCH", b"TEX0", b"EXFS", b"WUX0", b"FST\0", b"FORM",
        b"SMDH", b"CSAR", b"\x7FELF", b"\0PSF", b"LYNX", b"\x01ZZZ",
    ];
    for magic in magics {
        let mut data = magic.to_vec();
        for _ in 0..1024 {
            data.push(next(&mut state) as u8);
        }
        feed(&data);
        let mut mutated = data;
        let at = (next(&mut state) as usize) % mutated.len();
        mutated[at] ^= 0xFF;
        feed(&mutated);
    }
}
