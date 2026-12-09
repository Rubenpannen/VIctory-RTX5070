//! This fork's tests of its translator switches (ours, not larp's):
//!
//! - `LARP_SHADER_BARRIER_DEDUP`: back-to-back barriers of a block become
//!   one (`bitcode::Module::dedup_barriers`).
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
