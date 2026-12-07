//! Image views as the console's code measures them (this fork's tests):
//!
//! - An image descriptor read as numbers tells a null view from a bound
//!   one (`lower.rs` `descriptor_data`): a null view's four size dwords are
//!   0, a bound view's dword 1 is not, whatever its width.
//! - A size query (`image_get_resinfo`) past the view's last level reads
//!   sizes of 0, as on the console (`lower.rs` `image`, operation 72).
//!
//! Synthetic console programs are translated and run on the host GPU and on
//! WARP, as `buffer_tests` runs its own, with textures and a null view in
//! the view heap. This file is not among `crate::sources`, so a change to
//! these tests does not empty the shader cache.

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::HostShader;
use super::buffer_tests::gpu::{build_cs, run_cases_more, s_mov_b32, vop1};
use crate::gfx10::Fields;
use crate::ir;

/// `image_get_resinfo`.
const RESINFO: u8 = 0x0E;
/// `image_store`.
const STORE: u8 = 0x08;
/// The `dim` field of a 2D image.
const DIM_2D: u8 = 1;
/// The `dim` field of a 3D image.
const DIM_3D: u8 = 2;

/// SMEM `s_load_dwordx8 s[dst:dst+7], s[base:base+1], s<soffset>`.
const fn s_load_dwordx8_at(dst: u8, base: u8, soffset: u8) -> [u32; 2] {
    [
        0x3D << 26 | 0x03 << 18 | (dst as u32) << 6 | (base as u32 >> 1),
        (soffset as u32) << 25,
    ]
}

/// MIMG `op vdata, vaddr, s[srsrc:srsrc+7] dmask:dmask dim:dim`.
const fn mimg(op: u8, vdata: u8, vaddr: u8, srsrc: u8, dmask: u8, dim: u8) -> [u32; 2] {
    [
        0x3C << 26 | (op as u32 & 0x7F) << 18 | (dmask as u32 & 0xF) << 8 | (dim as u32 & 7) << 3,
        (srsrc as u32 >> 2 & 0x1F) << 16 | (vdata as u32) << 8 | vaddr as u32,
    ]
}

/// The encoder above against the crate's own decoder.
#[test]
fn the_image_encoder_writes_what_the_decoder_reads() {
    let words = mimg(RESINFO, 2, 1, 12, 0b0100, DIM_2D);
    let code: Vec<u8> = words
        .iter()
        .chain(&[0xBF81_0000])
        .flat_map(|w| w.to_le_bytes())
        .collect();
    let p = ir::build(&code, false, 8).expect("ir::build");
    let inst = &p.blocks[0].insts[0];
    assert_eq!(inst.name(), "image_get_resinfo");
    let Fields::Image {
        dmask,
        dim,
        rsrc,
        data,
        addr,
        ..
    } = &inst.fields
    else {
        panic!("not an image instruction: {:?}", inst.fields);
    };
    assert_eq!((*dmask, *dim), (0b0100, DIM_2D));
    assert_eq!(
        format!("{rsrc:?} {data:?} {addr:?}"),
        "Scalar { code: 12, dwords: 8 } Vector { reg: 2, dwords: 1 } [Vector { reg: 1, dwords: 1 }]"
    );
}

/// The views the tests put in the heap, by slot (a program names one by
/// its byte in the title's heap, 32 a slot, in root constant 3).
///
/// ```text
/// slot 2  5 x 3, levels 5x3 2x1 1x1   width - 1 has its two low bits clear
/// slot 3  8 x 4, one level            width - 1 has them set
/// slot 4  a null view
/// slot 5  1 x 1, one level
/// slot 6  4 x 2, one level, an unordered view (for programs that store)
/// slot 7  4 x 4 x 4, levels 4x4x4 2x2x2 1x1x1, a 3D image
/// ```
const WIDE_5: u32 = 2;
const WIDE_8: u32 = 3;
const NULL: u32 = 4;
const WIDE_1: u32 = 5;
const WRITTEN: u32 = 6;
const DEEP: u32 = 7;

/// (slot, width, height, levels) of the textures.
const TEXTURES: [(u32, u32, u32, u16); 3] =
    [(WIDE_5, 5, 3, 3), (WIDE_8, 8, 4, 1), (WIDE_1, 1, 1, 1)];

/// Makes the textures and their views, and the null view ([`TEXTURES`],
/// [`NULL`]); the textures, to be kept until the dispatches are done.
fn views(
    device: &ID3D12Device,
    cpu: D3D12_CPU_DESCRIPTOR_HANDLE,
    step: usize,
) -> Vec<ID3D12Resource> {
    let view = |levels: u16| D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D12_TEX2D_SRV {
                MipLevels: u32::from(levels),
                ..Default::default()
            },
        },
    };
    let at = |slot: u32| D3D12_CPU_DESCRIPTOR_HANDLE {
        ptr: cpu.ptr + slot as usize * step,
    };
    let mut kept = Vec::new();
    for (slot, width, height, levels) in TEXTURES {
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(width),
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: levels,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            ..Default::default()
        };
        let props = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let mut texture: Option<ID3D12Resource> = None;
        // SAFETY: valid descriptions and out pointer; the view is made of a live texture.
        unsafe {
            device
                .CreateCommittedResource(
                    &props,
                    D3D12_HEAP_FLAG_NONE,
                    &desc,
                    D3D12_RESOURCE_STATE_COMMON,
                    None,
                    &mut texture,
                )
                .expect("CreateCommittedResource");
            let texture = texture.expect("a texture");
            device.CreateShaderResourceView(&texture, Some(&view(levels)), at(slot));
            kept.push(texture);
        }
    }
    // SAFETY: a null view needs its description alone.
    unsafe { device.CreateShaderResourceView(None, Some(&view(1)), at(NULL)) };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: 4,
        Height: 2,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let props = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let unordered = D3D12_UNORDERED_ACCESS_VIEW_DESC {
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
        ..Default::default()
    };
    let mut texture: Option<ID3D12Resource> = None;
    // SAFETY: valid descriptions and out pointer; the view is made of a live texture.
    unsafe {
        device
            .CreateCommittedResource(
                &props,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                None,
                &mut texture,
            )
            .expect("CreateCommittedResource");
        let texture = texture.expect("a texture");
        device.CreateUnorderedAccessView(&texture, None, Some(&unordered), at(WRITTEN));
        kept.push(texture);
    }
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE3D,
        Width: 4,
        Height: 4,
        DepthOrArraySize: 4,
        MipLevels: 3,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        ..Default::default()
    };
    let deep = D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE3D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture3D: D3D12_TEX3D_SRV {
                MipLevels: 3,
                ..Default::default()
            },
        },
    };
    let mut texture: Option<ID3D12Resource> = None;
    // SAFETY: valid descriptions and out pointer; the view is made of a live texture.
    unsafe {
        device
            .CreateCommittedResource(
                &props,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut texture,
            )
            .expect("CreateCommittedResource");
        let texture = texture.expect("a texture");
        device.CreateShaderResourceView(&texture, Some(&deep), at(DEEP));
        kept.push(texture);
    }
    kept
}

/// A program with the image descriptor at byte `s3` of the view heap in
/// `s[12:19]` (`s7` = 0, the heap address's high half), then `body`; it
/// stores `v0`.
fn program(body: &[u32]) -> HostShader {
    let mut words = vec![s_mov_b32(7, 0x80)];
    words.extend(s_load_dwordx8_at(12, 6, 3));
    words.extend_from_slice(body);
    build_cs(&words, true)
}

/// `v0` = channel `channel` (width, height, depth, levels) of the size of
/// level `v1` (root constant 0) of the 2D image.
fn size_query(channel: u8) -> HostShader {
    program(&mimg(RESINFO, 0, 1, 12, 1 << channel, DIM_2D))
}

/// [`size_query`] of the 3D image.
fn size_query_3d(channel: u8) -> HostShader {
    program(&mimg(RESINFO, 0, 1, 12, 1 << channel, DIM_3D))
}

/// `v0` = dword `word` of the image's descriptor, read as a number. The
/// size query before it (into `v5`) is what tells the translation that the
/// descriptor is a 2D image's.
fn descriptor_word(word: u8) -> HostShader {
    let mut body = mimg(RESINFO, 5, 1, 12, 1, DIM_2D).to_vec();
    body.push(vop1(0x001, 0, u16::from(12 + word)));
    program(&body)
}

/// [`descriptor_word`] of an image the program stores to (`v[4:7]` at the
/// texel `v2`, `v3`, root constants 1 and 2): the store is what tells the
/// translation that the view is an unordered one, of one level.
fn descriptor_word_of_a_written_image(word: u8) -> HostShader {
    let mut body = mimg(STORE, 4, 2, 12, 0xF, DIM_2D).to_vec();
    body.push(vop1(0x001, 0, u16::from(12 + word)));
    program(&body)
}

/// Runs `shader` once per `(slot, level)` on the hardware adapter and on
/// WARP; a line per result that is not `want(slot, level)`. A run in which
/// neither ran proves nothing (the harness leaves out an adapter that is not
/// there), so it fails.
fn wrong(
    what: &str,
    shader: &HostShader,
    at: &[(u32, u32)],
    want: impl Fn(u32, u32) -> u32,
) -> Vec<String> {
    let cases: Vec<[u32; 4]> = at
        .iter()
        .map(|&(slot, level)| [level, 0, 0, 32 * slot])
        .collect();
    let mut wrong = Vec::new();
    let mut ran = false;
    run_cases_more(
        shader,
        &cases,
        None,
        &views,
        |backend, [level, _, _, byte], got| {
            ran = true;
            let slot = byte / 32;
            let want = want(slot, level);
            if got != want {
                wrong.push(format!(
                    "{backend}: {what}, slot {slot}, level {level}: {got:#010x}, want {want:#010x}"
                ));
            }
        },
    );
    assert!(ran, "{what}: neither the card nor WARP ran");
    wrong
}

/// The descriptor dwords a bound 2D view of `width` x `height` with
/// `levels` levels reads as (dwords 1 to 4):
///
/// ```text
/// dword 1   31..30 width - 1, bits 1..0      20 the mark of a bound view
/// dword 2   29..14 height - 1                13..0 width - 1, bits 15..2
/// dword 3   31..28 type (9: 2D)   19..16 last level   11..0 0xFAC, the identity swizzle
/// dword 4   depth or layers - 1
/// ```
fn bound(width: u32, height: u32, levels: u32) -> [u32; 4] {
    [
        (width - 1) << 30 | 1 << 20,
        (width - 1) >> 2 & 0x3FFF | (height - 1) << 14,
        0xFAC | 9 << 28 | (levels - 1) << 16,
        0,
    ]
}

/// T1: a null view's dwords 1 to 4 read 0, as the console's null
/// descriptor does: code that tests dword 1 for "no texture" finds none.
#[test]
fn a_null_image_view_reads_as_a_descriptor_of_zeros() {
    let mut all = Vec::new();
    for word in 1..=4u8 {
        all.extend(wrong(
            &format!("dword {word}"),
            &descriptor_word(word),
            &[(NULL, 0)],
            |_, _| 0,
        ));
    }
    assert!(all.is_empty(), "{}", all.join("\n"));
}

/// T2: a bound view whose width - 1 has its two low bits clear (1, 5, 9...
/// texels wide) still reads a dword 1 that is not 0.
#[test]
fn a_bound_image_one_or_five_texels_wide_does_not_read_as_null() {
    let mut all = Vec::new();
    for (slot, width, height, levels) in [(WIDE_5, 5, 3, 3), (WIDE_1, 1, 1, 1)] {
        let want = bound(width, height, levels)[0];
        assert_ne!(want, 0);
        all.extend(wrong(
            "dword 1",
            &descriptor_word(1),
            &[(slot, 0)],
            |_, _| want,
        ));
    }
    assert!(all.is_empty(), "{}", all.join("\n"));
}

/// T3: every bound view's dwords 1 to 4 hold its width, height, last level
/// and depth where the console's descriptor holds them.
#[test]
fn a_bound_image_descriptor_holds_its_sizes() {
    let mut all = Vec::new();
    for word in 1..=4u8 {
        let shader = descriptor_word(word);
        for (slot, width, height, levels) in TEXTURES {
            let want = bound(width, height, u32::from(levels))[usize::from(word) - 1];
            all.extend(wrong(
                &format!("dword {word}"),
                &shader,
                &[(slot, 0)],
                |_, _| want,
            ));
        }
    }
    assert!(all.is_empty(), "{}", all.join("\n"));
}

/// T6: a size query inside the view's levels reads that level's size.
#[test]
fn a_size_query_inside_the_levels_reads_the_levels_size() {
    let sizes = [[5, 3], [2, 1], [1, 1]];
    let mut all = Vec::new();
    for channel in 0..2u8 {
        let at = [
            (WIDE_5, 0),
            (WIDE_5, 1),
            (WIDE_5, 2),
            (WIDE_8, 0),
            (WIDE_1, 0),
        ];
        all.extend(wrong(
            &format!("channel {channel}"),
            &size_query(channel),
            &at,
            |slot, level| match slot {
                WIDE_5 => sizes[level as usize][usize::from(channel)],
                WIDE_8 => [8, 4][usize::from(channel)],
                _ => 1,
            },
        ));
    }
    assert!(all.is_empty(), "{}", all.join("\n"));
}

/// T7: a size query past the view's last level reads a width and a height
/// of 0, as on the console; D3D12 leaves them undefined there. So does one
/// of a null view, which has no level.
#[test]
fn a_size_query_past_the_last_level_reads_sizes_of_zero() {
    let at = [
        (WIDE_5, 3),
        (WIDE_5, 4),
        (WIDE_5, 15),
        (WIDE_5, 1000),
        (WIDE_8, 1),
        (WIDE_1, 1),
        (NULL, 0),
        (NULL, 1),
    ];
    let mut all = Vec::new();
    for channel in 0..2u8 {
        all.extend(wrong(
            &format!("channel {channel}"),
            &size_query(channel),
            &at,
            |_, _| 0,
        ));
    }
    assert!(all.is_empty(), "{}", all.join("\n"));
}

/// T8: the level count a size query reads is the view's at any level asked,
/// past the last too.
#[test]
fn a_size_query_reads_the_level_count_at_any_level() {
    let at = [
        (WIDE_5, 0),
        (WIDE_5, 2),
        (WIDE_5, 3),
        (WIDE_5, 1000),
        (WIDE_8, 0),
        (WIDE_8, 7),
        (NULL, 0),
    ];
    let all = wrong("levels", &size_query(3), &at, |slot, _| match slot {
        WIDE_5 => 3,
        WIDE_8 => 1,
        _ => 0,
    });
    assert!(all.is_empty(), "{}", all.join("\n"));
}

/// T9: the depth of a 2D image, which D3D12's query leaves out, reads 1 at
/// any level. Past the last level this is what the translation does today,
/// not what the console is known to read there.
#[test]
fn a_size_query_reads_a_depth_of_one_for_a_2d_image() {
    let at = [(WIDE_5, 0), (WIDE_5, 3), (NULL, 0)];
    let all = wrong("depth", &size_query(2), &at, |_, _| 1);
    assert!(all.is_empty(), "{}", all.join("\n"));
}

/// T10: a 3D image's size query reads width, height and depth of the level
/// asked, 0 for all three past the last level, and the level count at any.
#[test]
fn a_size_query_of_a_3d_image_reads_its_depth_and_zeros_past_the_last_level() {
    let at = [(DEEP, 0), (DEEP, 1), (DEEP, 2), (DEEP, 3), (DEEP, 1000)];
    let mut all = Vec::new();
    for channel in 0..4u8 {
        all.extend(wrong(
            &format!("channel {channel}"),
            &size_query_3d(channel),
            &at,
            |_, level| match (channel, level) {
                (3, _) => 3,
                (_, 0..=2) => 4 >> level,
                _ => 0,
            },
        ));
    }
    assert!(
        all.is_empty(),
        "{}",
        all.join(
            "
"
        )
    );
}

/// T4: an image the program stores to reads as a bound view of one level.
///
/// (No test here has a size query of an unordered view: the translation
/// takes that kind from the container's resource list, which the harness's
/// programs give for the table's buffer alone. Its code is unchanged.)
#[test]
fn a_written_image_descriptor_holds_its_sizes_and_one_level() {
    let mut all = Vec::new();
    for word in 1..=4u8 {
        let want = bound(4, 2, 1)[usize::from(word) - 1];
        let shader = descriptor_word_of_a_written_image(word);
        all.extend(wrong(
            &format!("dword {word}"),
            &shader,
            &[(WRITTEN, 0)],
            |_, _| want,
        ));
    }
    assert!(
        all.is_empty(),
        "{}",
        all.join(
            "
"
        )
    );
}
