//! The J3D animation and vertex-format chunks: `btk` texture-SRT, `btp`
//! texture-pattern, `brk` tev-register and `bpk` colour animations,
//! plus the raw rasteriser tables (`fifo`, `vtxfmt`).

//! Pure data readers: nothing here names rendering or game types, and no
//! file here knows what a stage, an actor or a room is. The `bdl4` model
//! tree and the lowering onto a scene graph live with the games that
//! render them.

pub mod bpk;
pub mod brk;
pub mod btk;
pub mod btp;
pub mod ctrl;
pub mod fifo;
pub mod vtxfmt;
