use console_formats::wiiu::gx2::{TextureDescriptor, deswizzle};

const SWIZZLED_3D: &[u8] =
    include_bytes!("fixtures/gx2/16x16x16_rgba8_tm7_p32_s852224_swizzled.bin");
const DESWIZZLED_3D: &[u8] =
    include_bytes!("fixtures/gx2/16x16x16_rgba8_tm7_p32_s852224_deswizzled.bin");
const SWIZZLED_MIPS: &[u8] =
    include_bytes!("fixtures/gx2/256x256_bc1_tm4_p64_s132352_mips8_swizzled.bin");
const DESWIZZLED_MIPS: &[u8] =
    include_bytes!("fixtures/gx2/256x256_bc1_tm4_p64_s132352_mips8_deswizzled.bin");
const MIP_OFFSETS: [u32; 13] = [
    32768, 9472, 11520, 12032, 12544, 13056, 13568, 0, 0, 0, 0, 0, 0,
];

fn descriptor(fields: &[(usize, u32)]) -> TextureDescriptor {
    let mut src = vec![0_u8; 0x9C];
    for &(at, value) in fields {
        src[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }
    TextureDescriptor::parse(&src, 0).unwrap()
}

#[test]
fn deswizzles_a_3d_rgba8_surface() {
    let descriptor = descriptor(&[
        (0x00, 2),
        (0x04, 16),
        (0x08, 16),
        (0x0C, 16),
        (0x10, 1),
        (0x14, 0x1A),
        (0x1C, 1),
        (0x30, 7),
        (0x34, 852224),
        (0x38, 2048),
        (0x3C, 32),
    ]);
    assert_eq!(
        deswizzle(&descriptor, SWIZZLED_3D, &[]).unwrap(),
        DESWIZZLED_3D
    );
}

#[test]
fn deswizzles_bc1_mipmaps() {
    let mut fields = vec![
        (0x00, 1),
        (0x04, 256),
        (0x08, 256),
        (0x0C, 1),
        (0x10, 8),
        (0x14, 0x31),
        (0x1C, 1),
        (0x30, 4),
        (0x34, 132352),
        (0x38, 4096),
        (0x3C, 64),
    ];
    for (index, value) in MIP_OFFSETS.iter().enumerate() {
        fields.push((0x40 + index * 4, *value));
    }
    let descriptor = descriptor(&fields);
    assert_eq!(
        deswizzle(&descriptor, SWIZZLED_MIPS, &SWIZZLED_MIPS[32768..]).unwrap(),
        DESWIZZLED_MIPS
    );
}
