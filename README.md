# console-formats

Readers for console game formats, organised by platform. Pure data parsers:
no rendering or game types, and corruption in the input is an error, never an
out-of-bounds read.

## Layout

- `gc/` — GameCube: disc image + FST (`disc`, via `nod` for RVZ containers),
  Yaz0/RARC/REL archives (`archive`), J3D animation chunks and vertex-format
  tables (`j3d`), J2D pane layouts (`j2d`), DZS stage tables (`dzs`), THP
  movies (`movie`), BTI and GX textures (`bti`, `texture`), and the Dolphin
  FIFO `.dff` container (`dff`).
- Future platforms (`wii/`, …) sit beside `gc/` as their own modules.

## Features

- `ecs` — derive `bevy_ecs::Resource` for `gc::j2d::Screens`. Off by default.

Extracted from ClearSleeper, a GameCube-era game recreation; the parsers were
written against format documentation and decompilation references, cited at
the point of use.
