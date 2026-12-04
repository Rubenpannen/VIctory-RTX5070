//! Three opt-in ways of translating a compute program's shared memory (LDS):
//! `VICTORY_LDS_FIRST_INIT`, `VICTORY_LDS_BOUNDS` and `VICTORY_LDS_LOOP_ATOMICS`. A file of
//! its own: `lower.rs` stands at the asset policy's 640 KiB a file.
//! (From VIctory-NVIDIA 64d4931, trustno1-coder, after foxhound 0.2.0-pre.3.)

use std::collections::HashSet;

use super::{
    Attr, Bin, EXEC, Fields, Lower, Operand, Program, Reg, StageIo, Structured, V, Value, flags,
    lds_order, pred,
};

/// `VICTORY_LDS_FIRST_INIT=1`: the group's first thread always sets up the shared memory
/// ([`Lower::lds_first_init`]); unset or anything else: only if its lane runs there, as the
/// console does and as before. In the shader cache key.
/// (From VIctory-NVIDIA 64d4931, trustno1-coder, after foxhound 0.2.0-pre.3; on by default
/// there.)
fn first_init_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_LDS_FIRST_INIT").is_ok_and(|v| v.trim() == "1"))
}

/// `VICTORY_LDS_BOUNDS=1`: accesses outside a program's own shared memory are done as the
/// console does them, reads give 0 and writes are dropped ([`Lower::lds_dword`]); unset or
/// anything else: every address is taken as inside, as before. In the shader cache key.
/// (From VIctory-NVIDIA 64d4931, trustno1-coder, after foxhound 0.2.0-pre.3; on by default
/// there.)
fn bounds_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_LDS_BOUNDS").is_ok_and(|v| v.trim() == "1"))
}

/// `VICTORY_LDS_LOOP_ATOMICS=1`: LDS atomics in loops go without a meeting of the host waves
/// ([`looped`]); unset or anything else: they meet, as before. In the shader cache key.
/// (From VIctory-NVIDIA 64d4931, trustno1-coder, after foxhound 0.2.0-pre.3; on by default
/// there.)
fn loop_atomics_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_LDS_LOOP_ATOMICS").is_ok_and(|v| v.trim() == "1"))
}

/// With `VICTORY_LDS_LOOP_ATOMICS=1` ([`loop_atomics_on`]), the LDS atomics (block,
/// instruction) in a loop that no plain LDS write or read leads into or stands in
/// ([`super::LdsOrder::looped`]): they get a fence and no meeting of the host waves, with or
/// without [`super::with_pair_meetings`]. Empty otherwise.
///
/// A meeting is a group barrier (or a wait of the two host waves of a console wave for each
/// other), and the host waves take a loop each on its own
/// (`crate::structure::structure_wide_host`, or lane by lane): one that makes fewer rounds
/// stands at the barrier behind the loop while the others stand at the one inside it, the
/// host lets them all go on, and the first reads what the others have not written yet.
/// Seen by VIctory-NVIDIA in `CS_SortRayTiles` (the cloud pass, 256 threads; captures cloud3
/// and cloud4, RTX 4070 SUPER): its counting and its scattering loop take 15 entries a
/// thread, the last threads none; the host waves of those read the bins' counts while the
/// others still counted, the places they worked out overlapped, and of the 1,068 tiles of
/// the sorted class 971 were left (644: 605), the others written over or never moved. A tile
/// that is not in the list gets no ray: a square of clear sky in a cloud, 8 by 4 of the
/// clouds' pixels, until a later frame traces it (seen for a second or two after a cut, when
/// no earlier frame's cloud stands in).
///
/// Without the meeting the atomic's order against the accesses around the loop is kept by
/// their own meetings and the title's barriers: what comes before the loop is asked for here
/// (nothing but atomics, back to a barrier), and what comes behind it meets first, which
/// every thread does only once its loop is done.
pub(super) fn looped(p: &Program, st: &Structured) -> HashSet<(usize, usize)> {
    if !loop_atomics_on() {
        return HashSet::new();
    }
    lds_order(p, st).looped
}

impl Lower<'_> {
    /// The dwords of the program's own shared memory when accesses are held to them
    /// (`VICTORY_LDS_BOUNDS=1`, [`bounds_on`]; ours follow the program's), else 0: every
    /// address is taken as inside. So too for the programs the bounds are not for
    /// (`VICTORY_LDS_BOUNDS_EXEMPT`, `super::super::lds_bounds_exempt`).
    pub(super) fn lds_limit(&self) -> u32 {
        if !bounds_on() || super::super::lds_bounds_exempt() {
            return 0;
        }
        match &self.x.native.io {
            StageIo::Cs(cs) => cs.lds_bytes() / 4,
            StageIo::Ms(ms) => ms.lds_bytes.div_ceil(4),
            _ => 0,
        }
    }

    /// The LDS dword at byte address `a + bytes`, and with a `limit` ([`Self::lds_limit`])
    /// whether it is inside the program's shared memory (`None`: not asked; the place is
    /// then taken as inside).
    ///
    /// shortcut: LDS addresses are taken as dword-aligned.
    /// Outside the program's shared memory the console reads 0 and drops writes; group-shared
    /// memory of the host is undefined there (and behind the program's dwords lie ours). A
    /// place outside is given as the last dword inside: reads of it are replaced by 0
    /// ([`Self::lds_read`]), writes left out ([`Self::lds_both`]).
    /// Seen by VIctory-NVIDIA in `CS_SortRayTiles` (the cloud pass's sort of its ray tiles,
    /// 256 threads a group): a counting sort over 256 bins in LDS, the bin a thread clears
    /// and reads addressed by its number in the whole dispatch. Of the 32 groups dispatched
    /// only the first has entries of its own to sort; the 31 others clear and read at up to
    /// 32 KiB behind their 2.5 KiB. (The squares of clear sky that show in clouds for a
    /// second or two after a cut are not this: they were there with and without the bounds.)
    pub(super) fn lds_dword(&mut self, a: V, bytes: u32, limit: u32) -> (V, Option<V>) {
        let c = self.cur;
        let o = self.s.m.i32(bytes);
        let at = self.s.m.bin(c, Bin::Add, a, o);
        let two = self.s.m.i32(2);
        let index = self.s.m.bin(c, Bin::LShr, at, two);
        let lds = self.s.lds();
        if limit == 0 {
            return (self.s.m.element(c, lds, index), None);
        }
        let end = self.s.m.i32(limit);
        let inside = self.s.m.cmp(c, pred::IULT, index, end);
        let last = self.s.m.i32(limit - 1);
        let index = self.s.m.select(c, inside, index, last);
        (self.s.m.element(c, lds, index), Some(inside))
    }

    /// A lane guard and "inside the shared memory" ([`Self::lds_dword`]) together.
    pub(super) fn lds_both(&mut self, guard: Option<V>, inside: Option<V>) -> Option<V> {
        match (guard, inside) {
            (Some(g), Some(i)) => Some(self.s.m.bin(self.cur, Bin::And, g, i)),
            (g, None) => g,
            (None, i) => i,
        }
    }

    /// What a read of `x` gives: 0 outside the shared memory ([`Self::lds_dword`]).
    pub(super) fn lds_read(&mut self, x: V, inside: Option<V>) -> V {
        match inside {
            Some(i) => {
                let zero = self.s.m.i32(0);
                self.s.m.select(self.cur, i, x, zero)
            }
            None => x,
        }
    }

    /// What an atomic that is not done gives back, where `outside` is what a lane `guard`
    /// leaves out keeps: outside the shared memory ([`Self::lds_dword`]) nothing is done, and
    /// a lane that runs gets 0 back, as a read does.
    pub(super) fn lds_missed(&mut self, guard: Option<V>, inside: Option<V>, outside: V) -> V {
        let Some(i) = inside else {
            return outside;
        };
        let zero = self.s.m.i32(0);
        let missed = match guard {
            Some(g) => self.s.m.select(self.cur, g, zero, outside),
            None => zero,
        };
        self.s.m.select(self.cur, i, outside, missed)
    }

    /// A fence of the shared memory with no wait for the group, before an LDS atomic in a
    /// loop ([`looped`]).
    pub(super) fn lds_fence(&mut self) {
        let (fence, void) = (self.s.m.i32(8), self.s.t.void);
        self.s
            .op(self.cur, "barrier", Attr::NoDuplicate, void, 80, &[fence]);
    }

    /// With `VICTORY_LDS_FIRST_INIT=1` ([`first_init_on`]): an LDS write (instruction `i` of
    /// block `b`) that is the thread group's set-up of its shared memory is stored here by
    /// the group's first thread, whether its lane runs or not. Whether it was (the write is
    /// then done).
    ///
    /// Such a write: constants to a constant address, under `v_cmpx_eq_u32 exec, 0, <the
    /// thread's place in its group>`, so by the group's first thread alone.
    ///
    /// The console runs it only if the first thread's lane still runs there: a group whose
    /// first thread has left (its pixel is not water, say) starts from what the group before
    /// it left in LDS, which on the console is the neighbouring tile's sane values and on a
    /// PC card is anything. Seen by VIctory-NVIDIA in
    /// `water_shading:CS_TransmissionVolumetrics_Tiled` (capture water3, RTX 4070 SUPER): it
    /// keeps the tile's least and greatest depth in LDS, set to "none yet" by thread (0,0)
    /// after the lanes off the water have left; of 124 tiles whose first pixel was not water
    /// 71 wrote nothing (dark slabs on the water along the horizon and beside rocks, plants
    /// and hulls), of 3,250 others none. With the switch the first thread always sets it up:
    /// the tile then works from its own depths alone.
    ///
    /// Beside `VICTORY_LDS_INIT_HOIST` ([`super::lds_init_hoists`]), which stores the starting
    /// values of accumulators at the program's start from every thread: that one needs every
    /// LDS write and atomic of the program at a constant address and an accumulating atomic
    /// on the dword; this one takes any constants the first thread stores, where it stores
    /// them. Where both take a write the same constant is stored twice.
    pub(super) fn lds_first_init(
        &mut self,
        b: usize,
        i: usize,
        addr: Option<&Operand>,
        data: &[Operand],
        elements: &[(u32, u32)],
    ) -> bool {
        if !first_init_on() {
            return false;
        }
        let Some((first, constants)) = self.first_thread_init(b, i, addr, data, elements) else {
            return false;
        };
        let at = self.begin_guarded(Some(first));
        for (bytes, x) in constants {
            let (index, x) = (self.s.m.i32(bytes / 4), self.s.m.i32(x));
            let lds = self.s.lds();
            let ptr = self.s.m.element(self.cur, lds, index);
            self.s.m.store(self.cur, ptr, x);
        }
        self.end_guarded(at, &[]);
        true
    }

    /// The first thread's test and (byte address, constant) per dword written, if the write
    /// is the group's set-up ([`Self::lds_first_init`]).
    fn first_thread_init(
        &mut self,
        b: usize,
        i: usize,
        addr: Option<&Operand>,
        data: &[Operand],
        elements: &[(u32, u32)],
    ) -> Option<(V, Vec<(u32, u32)>)> {
        let StageIo::Cs(cs) = self.x.native.io else {
            return None;
        };
        let p = self.x.p;
        let insts = &p.blocks[b].insts;
        // the compare that left EXEC as it is at the write
        let j = (0..i)
            .rev()
            .find(|&j| insts[j].write(Reg::S(EXEC)).is_some())?;
        let Fields::Valu(cmp) = &insts[j].fields else {
            return None;
        };
        if insts[j].name() != "v_cmpx_eq_u32" {
            return None;
        }
        let place = match cmp.src.as_slice() {
            [Operand::Const(128), Operand::Vector { reg, .. }]
            | [Operand::Vector { reg, .. }, Operand::Const(128)] => insts[j].read(Reg::V(*reg))?,
            _ => return None,
        };
        // ... of the thread's place: its x, or x | y (| z), as the program entered with them
        let input = |v: Value| {
            p.inputs.iter().find(|i| i.1 == v).and_then(|i| match i.0 {
                Reg::V(c @ 0..=2) => Some(c),
                _ => None,
            })
        };
        let mut parts: Vec<u8> = Vec::new();
        let mut open = vec![place];
        while let Some(v) = open.pop() {
            if let Some(c) = input(v) {
                parts.push(c);
                continue;
            }
            let made = p
                .blocks
                .iter()
                .flat_map(|blk| &blk.insts)
                .find(|k| k.writes.iter().any(|w| w.1 == v))?;
            let Fields::Valu(or) = &made.fields else {
                return None;
            };
            if made.name() != "v_or_b32" || or.sdwa.is_some() || or.dpp.is_some() {
                return None;
            }
            for op in &or.src {
                let Operand::Vector { reg, .. } = op else {
                    return None;
                };
                open.push(made.read(Reg::V(*reg))?);
            }
            if parts.len() + open.len() > 3 {
                return None;
            }
        }
        // (every dimension of the group that has more than one thread is tested)
        if (0..3u8).any(|c| cs.threads[usize::from(c)] > 1 && !parts.contains(&c)) {
            return None;
        }
        // the address and what is written: constants moved in since the compare
        let constant = |op: &Operand| -> Option<u32> {
            let Operand::Vector { reg, .. } = *op else {
                return None;
            };
            let k = (j + 1..i)
                .rev()
                .find(|&k| insts[k].write(Reg::V(reg)).is_some())?;
            let Fields::Valu(mov) = &insts[k].fields else {
                return None;
            };
            if insts[k].name() != "v_mov_b32" || mov.sdwa.is_some() || mov.dpp.is_some() {
                return None;
            }
            match mov.src.as_slice() {
                [Operand::Const(c)] => crate::resource::inline(*c),
                [Operand::Literal(x)] => Some(*x),
                _ => None,
            }
        };
        let at = constant(addr?)?;
        let mut out = Vec::new();
        for (e, &(off, w)) in elements.iter().enumerate() {
            if w != 1 {
                return None;
            }
            let bytes = at.checked_add(off)?;
            if bytes % 4 != 0 || bytes / 4 >= cs.lds_bytes() / 4 {
                return None;
            }
            out.push((bytes, constant(data.get(e)?)?));
        }
        // the first thread: every coordinate is 0, so its index in the group is
        let flat = if self.console_lanes {
            self.s.flags |= flags::WAVE_OPS;
            self.console_thread()
        } else {
            let (e, i32t) = (self.s.entry, self.s.t.i32);
            self.s.op(
                e,
                "flattenedThreadIdInGroup.i32",
                Attr::ReadNone,
                i32t,
                96,
                &[],
            )
        };
        let (c, zero) = (self.cur, self.s.m.i32(0));
        Some((self.s.m.cmp(c, pred::EQ, flat, zero), out))
    }
}
