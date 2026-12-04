//! Three of the title's water programs, changed before they are translated for a host of
//! 32-lane waves: the dark blocks on open water there. Each of the three changes has a
//! switch, on there; here `VICTORY_WATER_ALL_WRITE` is on by default and the other two off. The translator knows nothing of these
//! programs: it hands every compute program to [`rewrite`], which the app registers
//! (`victory_shader::emit::set_program_rewrite`), so a run, `victory shaders`, replay and
//! `translate` rewrite alike. Like the other patches of the title's code, this holds the
//! title's instruction words at the places it changes, compared before changing, and notes on
//! that code; a program that is not as expected is left as it is.
//!
//! What foxhound traced offline in a capture of a boat scene (RTX 4070 SUPER): the water's
//! tiled light (`water_shading:CS_TransmissionVolumetrics_*`, GTA VI 1.0.2.1) writes a grid
//! of 107x60x68 cells, one column per 8x8 tile, that `GenerateTiles` lists in two lists
//! (plain, and with local lights).
//!
//! - `VICTORY_WATER_TILE_APPEND=1`: `GenerateTiles` reserves the list slots for the whole
//!   console wave at once: the first lane adds the wave's count to the list's counter and
//!   every lane takes its slot from that base and its place among the running lanes. On a
//!   host of 32-lane waves the console wave is two host waves, and that hand-over across
//!   them went wrong for some waves: two tiles in one slot, a tile in none. Here each lane
//!   reserves its own slot with an atomic add of one: right at any wave size; only the
//!   order within a list changes, which the tiled programs do not depend on.
//!   (From foxhound 85b56b9, a port of VIctory-NVIDIA 69e7e009, xss3009.)
//! - `VICTORY_WATER_LOCAL_PLAIN=1`: `_Tiled_LocalLights` (`6f225b641c5b0708`), which lights
//!   the tiles with local lights, does not end on a host of 32-lane waves there: its lanes
//!   loop until the translation's round limit stops the program, so those tiles keep no
//!   light at all (35 of 49: the dark block beside a lit boat) and the one dispatch cost
//!   8.5 ms of the card; the cause in the translation was not found. `GenerateTiles` then
//!   puts those tiles in the plain list, where `_Tiled` lights them as any other water tile,
//!   without the local lights' glow in the water's volume. shortcut: that glow is lost.
//!   (This tree's `VICTORY_LOOPS_WAVE` is about lanes leaving such a loop; whether it is that
//!   cause has not been tried.) (From foxhound 85b56b9, readmet3xt-lab.)
//! - `VICTORY_WATER_ALL_WRITE=1`: in `_Tiled` (`5dc3b25986622949`) and `_Tiled_LocalLights`
//!   each tile works out its light per depth slab with wave sums, and the one lane that holds
//!   the tile's farthest depth stores the column's slices; the values stored are the sums
//!   over the wave, the same in every lane. On a host of 32-lane waves that lane's mask
//!   selected none of the lanes in many tiles (384 of the plain program's 3,334). Here the
//!   `s_and_saveexec` that narrows EXEC to that lane becomes `s_mov` of EXEC, so the lanes in
//!   the slab loop all store the same values, each at its own pixel's column: 10 left.
//!   (From foxhound 85b56b9, readmet3xt-lab.)
//!
//! Replayed there: the dark block gone from the frame's scene colour, the frame 55.6 ->
//! 45.9 ms on the card. Neither seen in a run there nor built, run or played here. The three
//! switches are in the shader cache's key (`KEYED` in `victory-gpu`).

/// The container of `GenerateTiles`, its program's length and the hash of its bytes (FNV-1a).
const TILES: [u8; 16] = [
    0xf5, 0xd1, 0x0c, 0xde, 0x74, 0x33, 0x37, 0x82, 0xf3, 0x0f, 0x9b, 0xb5, 0x56, 0xc0, 0x73, 0xd4,
];
const TILES_BYTES: usize = 2112;
const TILES_ID: u64 = 0x377a_8d97_4fb8_631f;

/// The containers of `_Tiled` and `_Tiled_LocalLights`, and their programs' lengths.
const TILED: [u8; 16] = [
    0x24, 0x12, 0x6c, 0x14, 0xdc, 0x76, 0x19, 0xb0, 0x82, 0xef, 0x57, 0x12, 0x96, 0x03, 0x88, 0x90,
];
const TILED_BYTES: usize = 14528;
const LOCAL_LIGHTS: [u8; 16] = [
    0x70, 0x99, 0xa5, 0x7f, 0xde, 0xd1, 0x42, 0x61, 0x3b, 0x44, 0xf4, 0x10, 0x46, 0x3d, 0x6b, 0xe6,
];
const LOCAL_LIGHTS_BYTES: usize = 22592;

/// (offset, the instruction there, what it becomes): `s_and_saveexec_b64 sD, sM` ->
/// `s_mov_b64 sD, exec`.
const TILED_SITES: [(usize, u32, u32); 3] = [
    (0x2da4, 0xBE86_2406, 0xBE86_047E),
    (0x31c0, 0xBE98_2400, 0xBE98_047E),
    (0x3644, 0xBE98_2400, 0xBE98_047E),
];
const LOCAL_SITES: [(usize, u32, u32); 3] = [
    (0x4d20, 0xBE86_244A, 0xBE86_047E),
    (0x5128, 0xBE98_244A, 0xBE98_047E),
    (0x55a8, 0xBE98_244A, 0xBE98_047E),
];

/// The class test of `GenerateTiles`, `v_cmpx_eq_u32 exec, 0, v10` (the lanes whose tile has
/// no local light take the plain list), and what it becomes, `v_cmpx_eq_u32 exec, v10, v10`:
/// every lane does. The local list's append then runs for no lane and its count stays 0.
const CLASS_TEST: (usize, u32, u32) = (0x6a0, 0x7DA4_1480, 0x7DA4_150A);

fn asked(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v.trim() == "1")
}

fn tile_append() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| asked("VICTORY_WATER_TILE_APPEND"))
}

fn local_plain() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| asked("VICTORY_WATER_LOCAL_PLAIN"))
}

/// On unless `VICTORY_WATER_ALL_WRITE=0` (off by default until 2026-12-03): with it alone
/// the dark blocks on the water were gone in the owner's run of 2026-12-03 20:55 (RTX 5070,
/// 2560x1440, DLSS quality), where `VICTORY_WATER_TILE_APPEND=1` alone (20:48) and
/// `VICTORY_WATER_LOCAL_PLAIN=1` alone (20:52) left them.
fn all_write() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("VICTORY_WATER_ALL_WRITE")
            .ok()
            .is_none_or(|v| v.trim() != "0")
    })
}

/// The translator's hook (`victory_shader::emit::set_program_rewrite`): the machine code
/// `code` of the compute program of the container with `digest`, built for waves of 64
/// lanes if `wave64`, about to be translated for a host whose widest wave is `host_wave`.
/// Changes it where a switch above asks and the program is the one expected.
pub fn rewrite(digest: &[u8; 16], wave64: bool, host_wave: u32, code: &mut [u8]) {
    if host_wave != 32 || !wave64 {
        return;
    }
    rewrite_with(digest, code, tile_append(), local_plain(), all_write());
}

fn word(code: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([code[at], code[at + 1], code[at + 2], code[at + 3]])
}

fn rewrite_with(digest: &[u8; 16], code: &mut [u8], append: bool, plain: bool, all: bool) {
    if *digest == TILES {
        if code.len() != TILES_BYTES {
            return;
        }
        if append {
            append_per_lane(code);
        }
        let (at, was, now) = CLASS_TEST;
        if plain && word(code, at) == was {
            code[at..at + 4].copy_from_slice(&now.to_le_bytes());
        }
        return;
    }
    let (sites, len) = match *digest {
        TILED => (&TILED_SITES, TILED_BYTES),
        LOCAL_LIGHTS => (&LOCAL_SITES, LOCAL_LIGHTS_BYTES),
        _ => return,
    };
    if !all || code.len() != len || sites.iter().any(|&(at, was, _)| word(code, at) != was) {
        return;
    }
    for &(at, _, now) in sites {
        code[at..at + 4].copy_from_slice(&now.to_le_bytes());
    }
}

/// `VICTORY_WATER_TILE_APPEND`: the two appends of `GenerateTiles`, a slot per lane. Only on
/// the program whose bytes hash to [`TILES_ID`].
fn append_per_lane(code: &mut [u8]) {
    let fingerprint = code.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    if fingerprint != TILES_ID {
        return;
    }
    // The incoming EXEC masks already select the two disjoint classes. Those masks and the
    // counters are kept, but one slot is reserved per lane. The `v_mov_b32` there has the
    // inline constant 0 as its source; its low bit makes it the inline constant 1. Every
    // address, atomic and wait of the program is kept, as are its branch targets and the
    // reversal of the index.
    let mut unit_move = [code[0x6c4], code[0x6c5], code[0x6c6], code[0x6c7]];
    unit_move[0] |= 1;
    let nop = [code[0x6d8], code[0x6d9], code[0x6da], code[0x6db]];
    inline_append(
        code,
        0x6a8..0x704,
        unit_move,
        nop,
        &[0x6dc..0x6e4, 0x6f0..0x6f4],
    );
    inline_append(
        code,
        0x70c..0x774,
        unit_move,
        nop,
        &[0x740..0x748, 0x74c..0x754, 0x75c..0x760, 0x770..0x774],
    );
}

fn inline_append(
    code: &mut [u8],
    body: std::ops::Range<usize>,
    unit_move: [u8; 4],
    nop: [u8; 4],
    kept: &[std::ops::Range<usize>],
) {
    let mut append = Vec::with_capacity(body.len());
    append.extend_from_slice(&unit_move);
    for range in kept {
        append.extend_from_slice(&code[range.clone()]);
    }
    let written = append.len();
    let body = &mut code[body];
    body[..written].copy_from_slice(&append);
    for slot in body[written..].chunks_exact_mut(4) {
        slot.copy_from_slice(&nop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program of our own making with the expected words at the sites (none of the
    /// title's code but those words).
    fn tiled(len: usize, sites: &[(usize, u32, u32)]) -> Vec<u8> {
        let mut code = vec![0u8; len];
        for &(at, was, _) in sites {
            code[at..at + 4].copy_from_slice(&was.to_le_bytes());
        }
        code
    }

    #[test]
    fn the_light_programs_are_changed_only_as_asked_and_only_where_expected() {
        let mut code = tiled(TILED_BYTES, &TILED_SITES);
        let as_built = code.clone();
        rewrite_with(&TILED, &mut code, true, true, false);
        assert_eq!(code, as_built, "not asked for");
        rewrite_with(&TILED, &mut code, false, false, true);
        assert!(
            TILED_SITES
                .iter()
                .all(|&(at, _, now)| word(&code, at) == now)
        );
        // Another program of the same container's name: one word is not the expected one.
        let mut other = tiled(LOCAL_LIGHTS_BYTES, &LOCAL_SITES);
        other[LOCAL_SITES[1].0] ^= 1;
        let before = other.clone();
        rewrite_with(&LOCAL_LIGHTS, &mut other, false, false, true);
        assert_eq!(other, before, "left as it is");
        // A container that is none of the three.
        let mut any = vec![7u8; 64];
        rewrite_with(&[9; 16], &mut any, true, true, true);
        assert_eq!(any, vec![7u8; 64]);
    }

    #[test]
    fn the_class_test_is_changed_alone_where_the_append_is_another_program() {
        let mut code = vec![0u8; TILES_BYTES];
        let (at, was, now) = CLASS_TEST;
        code[at..at + 4].copy_from_slice(&was.to_le_bytes());
        // Not the program whose bytes the append knows: the append leaves it.
        rewrite_with(&TILES, &mut code, true, false, false);
        assert_eq!(word(&code, at), was);
        rewrite_with(&TILES, &mut code, true, true, false);
        assert_eq!(word(&code, at), now);
        assert!(
            code.iter()
                .enumerate()
                .all(|(i, &b)| (at..at + 4).contains(&i) || b == 0)
        );
    }
}
