# console-formats

Readers for console game formats, organised by platform. Pure data parsers:
no rendering or game types, and corruption in the input is an error, never an
out-of-bounds read.

## Layout

- `ctr/` — 3DS: the NCSD cartridge image (`ncsd`) and NCCH content
  containers (`ncch`), header and region metadata, SMDH icons and titles
  (`smdh`), and CSAR sound archives (`csar`).
- `fujitsu/` — Fujitsu: FM Towns D77 floppy images (`d77`).
- `gba/` — Game Boy Advance: 4bpp/8bpp tile graphics with BGR555
  palettes (`tile`). Cartridge headers live in the `gba_cart` crate.
- `gc/` — GameCube: disc image + FST (`disc`, via `nod` for RVZ containers),
  Yaz0/RARC/REL archives (`archive`), J3D animation chunks and vertex-format
  tables (`j3d`), J2D pane layouts (`j2d`), DZS stage tables (`dzs`), THP
  movies (`movie`), BTI and GX textures (`bti`, `texture`), and the Dolphin
  FIFO `.dff` container (`dff`), memory card saves (`memcard`), disc banners (`banner`), and tiled
  RGB5A3/CI8 images (`image`).
- `n64/` — Nintendo 64: VADPCM audio in AIFC containers (`audio`), the ROM
  header and its three dump byte orders (`rom`), and the RDP texture formats
  expanded to RGBA8 (`tex`).
- `mattel/` — Mattel: Intellivision Intellicart ROM images (`intellivision`).
- `msx/` — MSX: cartridge ROM headers (`cartridge`).
- `nec/` — NEC: PC Engine HuCard images (`hucard`).
- `philips/` — CD-i: volume descriptors and directory records (`cdi`).
- `pokemini/` — Pokémon Mini: cartridge headers (`cartridge`).
- `sega/` — Sega: Mega Drive and 32X cartridge headers (`megadrive`), Dreamcast GDI
track lists (`gdi`) and IP.BIN bootstrap headers (`ipbin`).
- `snk/` — SNK: Neo Geo Pocket ROM headers (`ngp`).
- `sony/` — Sony: PARAM.SFO metadata (`param_sfo`).
- `virtualboy/` — Virtual Boy: cartridge headers (`cartridge`).
- `wii/` — Wii: the U8 archive (`arc`), TPL textures (`tpl`), BRRES
  resources with their index groups and TEX0 textures (`brres`), and BRSTM
  streamed audio (`brstm`).
- `wiiu/` — Wii U: WUD/WUX disc images (`wud`, `wux`), BFFNT fonts
  (`bffnt`), BFLIM textures (`bflim`), NW4F
  layout files (`bflyt`), the BFRES index groups and embedded files (`bfres`),
  BFSTM streamed audio (`bfstm`), GTX textures over the GX2 descriptor (`gtx`,
  `gx2`), and the WFS filesystem (`wfs`: volume header, directory walk, file
  layouts), and RPX/RPL executables (`rpx`).
- `atari/` — Atari: Jaguar cartridge images (`jaguar`), Lynx cartridge
  headers (`lynx`).
- `three_do/` — 3DO: the Opera disc filesystem (`opera`).
- `xbox/` — Xbox and Xbox 360: XEX2 executables (`xex`), XDVDFS disc
  images (`xdvdfs`).
- `common/` — formats more than one family ships: Yaz0/Yay0, SARC, AAMP, DSP
  audio with its ADPCM codec (`dsp`), the NW4F resource header, and
  bounds-checked byte reads.

## Features

- `ecs` — derive `bevy_ecs::Resource` for `gc::j2d::Screens`. Off by default.

Extracted from ClearSleeper, a GameCube-era game recreation; the parsers were
written against format documentation and decompilation references, cited at
the point of use.
