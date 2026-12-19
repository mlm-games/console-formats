# Test fixtures

Only files whose license notice could be reproduced are vendored here.

## gx2/

- `16x16x16_rgba8_tm7_p32_s852224_{swizzled,deswizzled}.bin`
- `256x256_bc1_tm4_p64_s132352_mips8_{swizzled,deswizzled}.bin`

From the MIT-licensed `wiiu_swizzle` crate 0.3.0
(https://github.com/ScanMountGoat/wiiu_swizzle), Copyright (c) 2024 SMG; the full
notice is in `gx2/LICENSE`. The crate's README says the tiled data came from Cemu
and RenderDoc, so the pairs are GPU-derived mappings rather than a round trip of
one implementation.

## What other libraries ship, by format

- GameCube disc/FST: `nod` has no test data in its package. Dolphin validates
  against the games' own file tables and golden texture hashes, and disc images
  are copyrighted, so none is vendored here.
- RARC/Yaz0, J3D, J2D, DZS, THP, BTI, DFF: the parsers are checked against the
  tww/wwhd decompilation references and synthetic fixtures. Dolphin has golden
  hashes for textures but no distributable inputs.
- U8: no crate with sample archives was found; the tests build archives in
  memory.
- TPL: `bannerbomb-parser` reads TPL but ships no sample files, and `gx-texture`
  has no test data.
- BRRES: the `brres` crate ships `kuribo.brres`, a real 31 KiB file. It is not
  vendored because the package carries no copyright notice and its repository
  has moved, so the MIT notice cannot be reproduced faithfully. Its layout was
  checked by hand against our parser (root at 0x10, group at 0x18, group-relative
  names and data, folders `3DModels(NW4R)`, `Textures(NW4R)`, `AnmChr(NW4R)`).
- BRSTM: the `brstm` crate (MIT, lepelog) ships no test data. VGAudio's
  NintendoWare readers are the reference for the channel deinterleave and the
  DSP-ADPCM decode.
- BFFNT, BFLYT, BFLIM: `bannerbomb-parser` covers BRLYT, BRFNT and TPL but ships
  no sample files. No Wii U layout or font samples were found.
- BFRES, BFSTM, GTX: the GX2 surfaces above are the only distributable data
  found; BFRES and BFSTM samples are copyrighted. VGAudio's NintendoWare
  readers are the reference for the BFSTM channel deinterleave and decode.
- WFS: `wfslib` tests each module (B-trees, allocators, layouts) by building
  structures in memory rather than shipping disk images.
- 3DS NCSD, NCCH, ExeFS, RomFS, CIA: `ctrtool` and `3dstool` have no fixture
  images, and game dumps are copyrighted. The 3dbrew header documentation and
  its worked NCCH example are the validation reference.
- MDL0: the Custom Mario Kart wiki is the layout reference; the `brres` crate
  wraps C++ FFI and ships no MDL0 sample.
- WUD/WUX: the Go `wud` package and the `wux-rs` tool are the layout
  references. Disc images are 23 GB and copyrighted, so the tests build
  synthetic WUX headers and decrypted partition-table and FST sectors.
- N64 ROM: the N64brew wiki documents the header; commercial ROMs are
  copyrighted, so the tests build a synthetic header in all three dump orders.
- N64 textures: libdragon's `mksprite` is the packing reference; the tests
  check each format's expansion with synthetic texels.
- VADPCM/AIFC: `ssb-decomp-re`'s audio codec and libdragon's VADPCM decoder
  are the references; the tests build a synthetic AIFC.
- DSP-ADPCM: VGAudio's `GcAdpcmDecoder` is the reference; the tests decode
  synthetic frames.
- Yay0: `orthrus-ncompress` documents the stream layout; the tests build
  synthetic streams.
- GC memory cards and banners: YAGCD chapters 12 (memory card structure),
  14.1 (BNR) and 17 (tiled image formats) are the layout references,
  cross-checked against Dolphin's `GCMemcard` and mcrecover's gcbanner. No
  card images or banners are vendored; the tests build synthetic ones.
