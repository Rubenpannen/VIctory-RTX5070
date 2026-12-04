//! Loop branches a host wave takes together (`VICTORY_LOOPS_WAVE`, read in `emit`'s
//! `loops_wave`): which branches those are, and the wave's answer at one of them. A file of
//! its own: `lower.rs` stands at the asset policy's 640 KiB a file.
//! (From VIctory-NVIDIA 64d4931, trustno1-coder, after foxhound 0.2.0-pre.3.)

use std::collections::HashSet;

use super::{
    Atom, Attr, Bin, Bool, Cast, Exit, LaneExit, Lower, NEEDS, Program, Structured, V, Why, flags,
    pred,
};

/// The per-lane branches (by block) that close a loop or leave one, whose wave-wide meaning
/// is known ([`Structured::wave_any`]): the ones a host wave takes together
/// ([`crate::structure::structure_wide_host`]) so that its lanes stay one wave behind the
/// loop. Not the branches the wave takes together already, nor those on scalar conditions,
/// nor those of a loop holding one of the blocks in `skip`: the waterfall loops
/// (`resource::Waterfall`), whose first-lane reads are each lane's own only while the loop
/// goes round per lane (taken per host wave they are not found again, and a first-lane read
/// there is refused where not every lane runs: `firevbufferCS_EntityFireReduceClassification`,
/// 2026-12-03).
pub(crate) fn loop_branches(p: &Program, st: &Structured, skip: &HashSet<usize>) -> HashSet<usize> {
    let n = p.blocks.len();
    let mut rpo = vec![usize::MAX; n];
    for (i, b) in crate::ir::reverse_postorder(&p.blocks)
        .into_iter()
        .enumerate()
    {
        rpo[b] = i;
    }
    let succ = |b: usize| -> Vec<usize> {
        match p.blocks[b].exit {
            Exit::Jump(t) => vec![t],
            Exit::Branch { taken, not_taken } => vec![taken, not_taken],
            _ => Vec::new(),
        }
    };
    let mut out = HashSet::new();
    for latch in (0..n).filter(|&b| rpo[b] != usize::MAX) {
        for head in succ(latch).into_iter().filter(|&h| rpo[h] <= rpo[latch]) {
            // the loop's blocks: the head, and what reaches the latch without passing it
            let mut body = vec![false; n];
            body[head] = true;
            let mut stack = vec![latch];
            while let Some(b) = stack.pop() {
                if body[b] {
                    continue;
                }
                body[b] = true;
                stack.extend(
                    p.blocks[b]
                        .preds
                        .iter()
                        .copied()
                        .filter(|&q| rpo[q] != usize::MAX),
                );
            }
            if skip.iter().any(|&b| body.get(b).copied().unwrap_or(false)) {
                continue;
            }
            for b in (0..n).filter(|&b| body[b]) {
                let Some(&LaneExit::Branch {
                    when,
                    taken,
                    not_taken,
                }) = st.exits.get(b)
                else {
                    continue;
                };
                let leaves = !body[taken] || !body[not_taken] || b == latch;
                let per_lane = !st.wide.contains(&b)
                    && !st
                        .bools
                        .support(when)
                        .iter()
                        .all(|a| matches!(a, Atom::Uniform(_)));
                if leaves && per_lane && st.wave_any.get(b).copied().flatten().is_some() {
                    out.insert(b);
                }
            }
        }
    }
    out
}

/// Puts back what [`super::take_needs`] gave (a lowering tried in between is forgotten).
pub(crate) fn set_needs(needs: Vec<usize>) {
    NEEDS.set(needs);
}

impl Lower<'_> {
    /// The answer at a loop's branch each host wave takes for itself
    /// ([`Structured::host_wide`]; `any`: [`Structured::wave_any`]): the host wave's own. Its
    /// lanes then leave the loop together and are one wave behind it. A host wave whose lanes
    /// are all done goes on while the other half of its console wave still loops: the console
    /// would run the loop's code with those lanes off, which changes nothing of theirs.
    pub(super) fn host_wave_wide(&mut self, when: Bool, any: bool) -> Result<V, Why> {
        let c = self.cur;
        let mine = self.boolean(when, c)?;
        let (i1t, i32t) = (self.s.t.i1, self.s.t.i32);
        self.s.flags |= flags::WAVE_OPS;
        let Some(active) = self.partial_active else {
            let (name, code) = if any {
                ("waveAnyTrue", 113)
            } else {
                ("waveAllTrue", 114)
            };
            return Ok(self.s.op(c, name, Attr::NoUnwind, i1t, code, &[mine]));
        };
        // (Not in VIctory-NVIDIA, which has no such threads: a thread the console did not
        // launch stays for the group's barriers and says nothing here, as where the halves
        // of a console wave exchange in `wave_wide`. What is asked is "some lane speaks
        // against" either way.)
        let set = if any {
            mine
        } else {
            let t = self.s.m.bool(true);
            self.s.m.bin(c, Bin::Xor, mine, t)
        };
        let set = self.s.m.bin(c, Bin::And, set, active);
        let some = self
            .s
            .op(c, "waveAnyTrue", Attr::NoUnwind, i1t, 113, &[set]);
        let some = self.s.m.cast(c, Cast::ZExt, some, i32t);
        let z = self.s.m.i32(0);
        Ok(self
            .s
            .m
            .cmp(c, if any { pred::NE } else { pred::EQ }, some, z))
    }
}
