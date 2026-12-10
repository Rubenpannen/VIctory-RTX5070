//! This fork's tests of its translator switches (ours, not larp's):
//!
//! - `LARP_SHADER_BARRIER_DEDUP`: back-to-back barriers of a block become
//!   one (`bitcode::Module::dedup_barriers`).
//! - Repeated exchanges between the two host waves of 32 a console wave of
//!   64 runs as (`lower.rs` `exchange_halves` and the cross-wave
//!   `v_readlane_b32`), run on the card: what a change to that exchange
//!   (a second bank, MiniXS's "ping-pong") must keep. On larp's own code
//!   first.
//! - `v_cmp_lg_f32` as one `fcmp one` (this fork took out larp's `olt | ogt`
//!   pair, written for the AMD driver), run on the card and on WARP.
//!
//! This file is not among `crate::sources`, so a change to these tests does
//! not empty the shader cache.

use super::bitcode::Attr;
use super::shader::Shader;

/// `dx.op.barrier`'s mode bits used here: 1 waits for the group, 2 fences
/// the device's UAVs, 8 fences group-shared memory (4, the group's UAVs, is
/// not used).
const SYNC: u32 = 1;
const UAV_GLOBAL: u32 = 2;
const SHARED: u32 = 8;

fn barrier(s: &mut Shader, block: usize, mode: u32) {
    let mode = s.m.i32(mode);
    let void = s.t.void;
    s.op(block, "barrier", Attr::NoDuplicate, void, 80, &[mode]);
}

fn compute() -> Shader {
    let mut s = Shader::new(false);
    s.threads = Some([64, 1, 1]);
    s
}

#[test]
fn barrier_dedup_keeps_one_of_two_back_to_back_barriers() {
    let mut s = compute();
    let e = s.entry;
    barrier(&mut s, e, SYNC | SHARED);
    barrier(&mut s, e, SYNC | SHARED);
    s.m.dedup_barriers();
    assert_eq!(s.m.barrier_modes(e), [Some((SYNC | SHARED) as u64)]);
}

#[test]
fn barrier_dedup_keeps_the_wider_of_two_in_either_order() {
    for (first, second) in [
        (SYNC | SHARED, SYNC | UAV_GLOBAL | SHARED),
        (SYNC | UAV_GLOBAL | SHARED, SYNC | SHARED),
    ] {
        let mut s = compute();
        let e = s.entry;
        barrier(&mut s, e, first);
        barrier(&mut s, e, second);
        s.m.dedup_barriers();
        assert_eq!(
            s.m.barrier_modes(e),
            [Some((SYNC | UAV_GLOBAL | SHARED) as u64)]
        );
    }
}

#[test]
fn barrier_dedup_keeps_two_whose_modes_neither_covers() {
    let mut s = compute();
    let e = s.entry;
    barrier(&mut s, e, SYNC | SHARED);
    barrier(&mut s, e, SYNC | UAV_GLOBAL);
    s.m.dedup_barriers();
    assert_eq!(s.m.barrier_modes(e).len(), 2);
}

#[test]
fn barrier_dedup_keeps_both_around_a_store_and_drops_across_arithmetic() {
    // A buffer store stands between the first two; only arithmetic between
    // the last two.
    let mut s = compute();
    let e = s.entry;
    let (zero, one, four, mask) = (s.m.i32(0), s.m.i32(1), s.m.i32(4), s.m.i8(1));
    let undef = s.m.undef(s.t.i32);
    let uav = s.heap_handle(e, zero, false, false, (11 | 0x1000, 0));
    barrier(&mut s, e, SYNC | SHARED);
    let void = s.t.void;
    s.op(
        e,
        "rawBufferStore.i32",
        Attr::NoUnwind,
        void,
        140,
        &[uav, zero, undef, one, one, one, one, mask, four],
    );
    barrier(&mut s, e, SYNC | SHARED);
    let _ = s.m.bin(e, super::bitcode::Bin::Add, one, zero);
    barrier(&mut s, e, SYNC | SHARED);
    s.m.dedup_barriers();
    assert_eq!(s.m.barrier_modes(e).len(), 2);
}

/// Repeated exchanges between the two host waves of a console wave of 64.
#[cfg(windows)]
mod exchanges {
    use super::super::HostShader;
    use super::super::buffer_tests::gpu::{ONE_AT_A_TIME, device, run_two_views, s_mov_b32, vop1};
    use crate::native::{
        ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource,
    };
    use crate::{io, ir, resource, structure};

    /// Rounds of the loop.
    const ROUNDS: u32 = 256;
    /// Dispatches of each program: a race between the host waves shows
    /// only in some.
    const RUNS: usize = 20;

    const S_ENDPGM: u32 = 0xBF81_0000;
    const VCC_HI: u32 = 107;

    /// An inline integer constant (0..=64) as a source.
    const fn int(n: u32) -> u32 {
        128 + n
    }

    const fn vgpr(n: u32) -> u32 {
        256 + n
    }

    /// SOP2 `op sdst, ssrc0, ssrc1`.
    const fn sop2(op: u32, sdst: u32, ssrc0: u32, ssrc1: u32) -> u32 {
        0x8000_0000 | op << 23 | sdst << 16 | ssrc1 << 8 | ssrc0
    }

    /// VOP2 `op vdst, src0, vsrc1`.
    const fn vop2(op: u32, vdst: u32, src0: u32, vsrc1: u32) -> u32 {
        op << 25 | vdst << 17 | vsrc1 << 9 | src0
    }

    /// The program after the table's first view is loaded into `s[8:11]`
    /// (bytes 0..256 of the buffer); `v0` is the thread. It loads the
    /// second view (bytes 256..512) into `s[12:15]`, then runs `ROUNDS`
    /// rounds `i`, each:
    ///
    /// - `v6 = v0 + i`; `v5 += v_readlane_b32(v6, (37 i + 5) & 63)`: a lane
    ///   of the thread's own console wave, often in its other host wave;
    /// - `vcc` = the lanes of the console wave below `(13 i + 7) & 63`;
    ///   `v8 ^= vcc_hi`: the upper host wave's half of that mask.
    ///
    /// Then each thread `t` stores `v5 + v8` at byte `4 t` of the buffer.
    fn program() -> Vec<u32> {
        let mut w = vec![
            // s_mov_b32 s13, 32; s_load_dwordx4 s[12:15], s[4:5], s13
            s_mov_b32(13, int(32) as u8),
            0x3D << 26 | 0x02 << 18 | 12 << 6 | 4 >> 1,
            13 << 25,
            // v5 = 0, v8 = 0, s30 = 0; v9 = v0 & 63 (the lane in its console wave)
            vop1(0x001, 5, int(0) as u16),
            vop1(0x001, 8, int(0) as u16),
            s_mov_b32(30, int(0) as u8),
            vop2(0x1B, 9, int(63), 0),
        ];
        let top = w.len();
        w.extend([
            // v6 = s30 + v0
            vop2(0x25, 6, 30, 0),
            // s34 = (s30 * 37 + 5) & 63
            sop2(0x26, 34, 30, int(37)),
            sop2(0x00, 34, 34, int(5)),
            sop2(0x0E, 34, 34, int(63)),
            // v_readlane_b32 s31, v6, s34 (VOP3)
            0xD400_0000 | 0x360 << 16 | 31,
            vgpr(6) | 34 << 9,
            // v5 = s31 + v5
            vop2(0x25, 5, 31, 5),
            // s33 = (s30 * 13 + 7) & 63
            sop2(0x26, 33, 30, int(13)),
            sop2(0x00, 33, 33, int(7)),
            sop2(0x0E, 33, 33, int(63)),
            // v_cmp_gt_u32 vcc, s33, v9 (v9 < s33)
            0x7C00_0000 | 0xC4 << 17 | 9 << 9 | 33,
            // v7 = vcc_hi; v8 = v7 ^ v8
            vop1(0x001, 7, VCC_HI as u16),
            vop2(0x1D, 8, vgpr(7), 8),
            // s30 += 1; s_cmp_lt_u32 s30, ROUNDS (a literal)
            sop2(0x00, 30, 30, int(1)),
            0xBF00_0000 | 0x0A << 16 | 255 << 8 | 30,
            ROUNDS,
        ]);
        // s_cbranch_scc1 to the top: dwords from the next instruction
        let back = top as i32 - (w.len() as i32 + 1);
        w.push(0xBF80_0000 | 0x05 << 16 | (back as u32 & 0xFFFF));
        w.extend([
            // v10 = v5 + v8
            vop2(0x25, 10, vgpr(5), 8),
            // v1 = v0 << 2; v2 = v1 - 256 (a literal)
            vop2(0x1A, 1, int(2), 0),
            vop2(0x25, 2, 255, 1),
            0xFFFF_FF00,
            // buffer_store_dword v10, v1, s[8:11], 0 offen (threads 0..63;
            // the others' bytes are past the view: dropped)
            0x38 << 26 | 0x1C << 18 | 1 << 12,
            0x80 << 24 | (8 >> 2) << 16 | 10 << 8 | 1,
            // buffer_store_dword v10, v2, s[12:15], 0 offen (threads 64..127)
            0x38 << 26 | 0x1C << 18 | 1 << 12,
            0x80 << 24 | (12 >> 2) << 16 | 10 << 8 | 2,
        ]);
        w
    }

    /// What thread `t` stores: the sum of the lanes read, plus the XOR of
    /// the upper halves of the masks.
    fn expected(t: u32) -> u32 {
        let wave = t / 64;
        let read = (0..ROUNDS).fold(0u32, |sum, i| {
            sum.wrapping_add(wave * 64 + ((i * 37 + 5) & 63) + i)
        });
        let masks = (0..ROUNDS).fold(0u32, |x, i| {
            let below = (i * 13 + 7) & 63;
            x ^ if below > 32 {
                (1 << (below - 32)) - 1
            } else {
                0
            }
        });
        read.wrapping_add(masks)
    }

    /// The program as a wave64 console program of `threads` threads with two
    /// raw buffer views in its table (as `buffer_tests`' `build_two_view_cs`
    /// makes its own, for `run_two_views`), translated as `emit` translates
    /// it and validated where `dxil.dll` is.
    fn build(threads: u32) -> HostShader {
        let mut words = vec![s_mov_b32(5, 0x80)];
        // s_load_dwordx4 s[8:11], s[4:5], 0
        words.extend([0x3D << 26 | 0x02 << 18 | 8 << 6 | 4 >> 1, 125 << 25]);
        words.extend(program());
        words.push(S_ENDPGM);
        let used = |at: u32| UsedResource {
            kind: ResourceType::Uav,
            root: RootType::Table,
            table_offset_dwords: at,
            lower_bound: at / 8,
            stride: 0,
            dwords: 4,
            user_data: 4,
            slot: 1,
        };
        let native = NativeProgram {
            stage: HwStage::Cs,
            wave64: true,
            vgprs: 16,
            layout: vec![
                RootParam {
                    root: RootType::Constants,
                    table_offset_dwords: 0,
                    sgprs: 4,
                    base_register: 0,
                    user_data: 0,
                    slot: 0,
                },
                RootParam {
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    sgprs: 1,
                    base_register: 0,
                    user_data: 4,
                    slot: 1,
                },
            ],
            used: vec![used(0), used(8)],
            io: StageIo::Cs(ComputeIo {
                rsrc2: 5 << 1,
                threads: [threads, 1, 1],
            }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        };
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
        let st = structure::structure(&p).expect("structure");
        let res =
            resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
        let io = io::raise(&p, &native).expect("io::raise");
        let c = crate::dxbc::Container {
            digest: [0; 16],
            version: (0, 0),
            size: 0,
            parts: Vec::new(),
            raw: &[],
        };
        // A host whose waves are of 32 lanes, as NVIDIA's: the console wave
        // of 64 runs as two host waves, which exchange.
        let was = super::super::lower::TEST_HOST_WAVE32.replace(Some(true));
        let shader = super::super::emit(&c, &native, &p, &st, &io, &res);
        super::super::lower::TEST_HOST_WAVE32.set(was);
        let shader = shader.expect("emit");
        let path = super::super::validator::Validator::default_path();
        if let Ok(mut v) = super::super::validator::Validator::load(path.as_deref()) {
            let mut copy = shader.dxil.clone();
            v.validate(&mut copy).expect("DXIL validation failed");
        }
        shader
    }

    #[test]
    fn the_exchange_program_decodes_as_written() {
        let mut words = program();
        words.push(S_ENDPGM);
        let code: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let names: Vec<_> = crate::gfx10::decode(&code)
            .expect("decode")
            .iter()
            .map(|i| i.name().unwrap_or("?"))
            .collect();
        assert_eq!(
            names,
            [
                "s_mov_b32",
                "s_load_dwordx4",
                "v_mov_b32",
                "v_mov_b32",
                "s_mov_b32",
                "v_and_b32",
                "v_add_nc_u32",
                "s_mul_i32",
                "s_add_u32",
                "s_and_b32",
                "v_readlane_b32",
                "v_add_nc_u32",
                "s_mul_i32",
                "s_add_u32",
                "s_and_b32",
                "v_cmp_gt_u32",
                "v_mov_b32",
                "v_xor_b32",
                "s_add_u32",
                "s_cmp_lt_u32",
                "s_cbranch_scc1",
                "v_add_nc_u32",
                "v_lshlrev_b32",
                "v_add_nc_u32",
                "buffer_store_dword",
                "buffer_store_dword",
                "s_endpgm",
            ]
        );
    }

    /// One console wave (64 threads: two host waves of 32 on a wave32 card),
    /// two (128) and sixteen (1024, whose host waves drift apart on the
    /// card more than two do), each dispatched `RUNS` times on the card:
    /// every thread of the first 128 stores what the console would (the
    /// others' bytes are past the two views).
    #[test]
    fn repeated_exchanges_between_host_waves_give_every_lane_its_value() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let host = device(false).unwrap_or_else(|e| panic!("no hardware device: {e}"));
        for threads in [64, 128, 1024] {
            let shader = build(threads);
            for run in 0..RUNS {
                let out = run_two_views(&host, &shader)
                    .unwrap_or_else(|e| panic!("{threads} threads: {e}"));
                let wrong: Vec<_> = (0..threads.min(128))
                    .filter(|&t| out[t as usize] != expected(t))
                    .map(|t| (t, out[t as usize], expected(t)))
                    .collect();
                assert!(
                    wrong.is_empty(),
                    "{threads} threads, run {run}: (thread, got, want) {wrong:?}"
                );
            }
        }
    }
}

/// `v_cmp_lg_f32` lowers to one `fcmp one` (ordered and not equal). larp
/// lowered it as `olt | ogt` for the AMD D3D12 driver, which runs `one` as
/// unordered; this fork runs on an NVIDIA card and emits the one compare.
/// Run on the card and on WARP over NaNs, infinities and signed zeros (no
/// subnormals: a host may take them as zeros, whatever the compare).
#[cfg(windows)]
mod lg_compare {
    use super::super::buffer_tests::gpu::{build_cs, run_cases_more, vop1};

    const VALUES: [u32; 10] = [
        0x0000_0000, // +0.0
        0x8000_0000, // -0.0
        0x3F80_0000, // 1.0
        0xBF80_0000, // -1.0
        0x3F00_0000, // 0.5
        0x4000_0000, // 2.0
        0x7F80_0000, // +infinity
        0xFF80_0000, // -infinity
        0x7FC0_0000, // +qNaN
        0xFFC0_0001, // -qNaN
    ];

    /// `v0` = 1 where `v1` is less or greater than `v2`, else 0.
    const BODY: [u32; 3] = [
        // v_cmp_lg_f32 vcc, v1, v2
        0x7C00_0000 | 0x05 << 17 | 2 << 9 | 257,
        // v_mov_b32 v3, 1
        vop1(0x001, 3, 129),
        // v_cndmask_b32 v0, 0, v3
        0x01 << 25 | 3 << 9 | 128,
    ];

    #[test]
    fn the_lg_program_decodes_as_written() {
        // s_endpgm closes it, as the builder does.
        let code: Vec<u8> = BODY
            .iter()
            .chain(&[0xBF81_0000])
            .flat_map(|w| w.to_le_bytes())
            .collect();
        let names: Vec<_> = crate::gfx10::decode(&code)
            .expect("decode")
            .iter()
            .map(|i| i.name().unwrap_or("?"))
            .collect();
        assert_eq!(
            names,
            ["v_cmp_lg_f32", "v_mov_b32", "v_cndmask_b32", "s_endpgm"]
        );
    }

    #[test]
    fn lg_is_ordered_and_not_equal_on_the_card_and_on_warp() {
        let shader = build_cs(&BODY, false);
        let cases: Vec<[u32; 4]> = VALUES
            .iter()
            .flat_map(|&a| VALUES.iter().map(move |&b| [a, b, 0, 0]))
            .collect();
        run_cases_more(
            &shader,
            &cases,
            None,
            &|_, _, _| Vec::new(),
            |label, [a, b, ..], got| {
                let (x, y) = (f32::from_bits(a), f32::from_bits(b));
                // Less or greater: false when either is a NaN, and for equal values.
                let want = u32::from(matches!(
                    x.partial_cmp(&y),
                    Some(std::cmp::Ordering::Less | std::cmp::Ordering::Greater)
                ));
                assert_eq!(got, want, "{label}: v_cmp_lg_f32 {a:#010x}, {b:#010x}");
            },
        );
    }
}
