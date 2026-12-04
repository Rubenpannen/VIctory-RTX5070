//! What [`Lower::descriptor_data`] asks of the whole program, answered from indexes made on
//! the first ask: the values read as numbers, the instructions reading each value, the
//! descriptors that take each scalar load as a leaf of their source, and the loads that are a
//! sampler's. Each ask was a scan of every instruction or of every descriptor before; the
//! answers are the same (the tests keep the scans and compare). A file of its own: `lower.rs`
//! stands at the asset policy's 640 KiB a file.
//! (The readers' and numbers' indexes from ProjectLeonida/mandy, after
//! trustno1-coder/VIctory-NVIDIA 7cc0d153, 101Leafy, where one program's translation went
//! "25 s to 2.6 s"; the loads' from ProjectLeonida/mandy 88d0dbf9c, bobcatchris, where the
//! whole archive's translation went from 64 s to 54 s. Neither timed in this tree.)

use std::cell::OnceCell;

use super::Lower;
use crate::fxhash::{FxHashMap, FxHashSet};
use crate::gfx10::Fields;
use crate::ir::{Inst, Value};
use crate::resource::{Role, Site, Source};

/// Per scalar load: (the descriptor's place in `Resources::descriptors`, the instruction
/// using it, the dword the source starts at).
type LoadUses = FxHashMap<Site, Vec<(usize, Site, u8)>>;

/// The indexes, each made on the first call of the function that reads it.
#[derive(Default)]
pub(super) struct Index<'a> {
    numbers: OnceCell<FxHashSet<Value>>,
    /// In program order, an instruction that reads the value twice once.
    readers: OnceCell<FxHashMap<Value, Vec<&'a Inst>>>,
    load_uses: OnceCell<LoadUses>,
    sampler_loads: OnceCell<FxHashSet<Site>>,
}

impl<'a> Lower<'a> {
    /// Whether some instruction reads `v` as a number (or may, through a
    /// join), rather than in a descriptor operand.
    pub(super) fn read_as_number(&self, v: Value) -> bool {
        let numbers = self.index.numbers.get_or_init(|| {
            let mut read = FxHashSet::default();
            for b in &self.x.p.blocks {
                read.extend(b.phis.iter().flat_map(|p| p.args.iter().copied()));
                for i in &b.insts {
                    if matches!(i.fields, Fields::Sop { .. } | Fields::Valu(_)) {
                        read.extend(i.reads.iter().map(|r| r.1));
                    }
                }
            }
            read
        });
        numbers.contains(&v)
    }

    /// Whether some instruction computes with `v` (scalar or vector
    /// arithmetic), rather than only naming it in a descriptor operand,
    /// moving it (at most `depth` moves are followed) or comparing it: a
    /// waterfall loop keeps a descriptor's dwords per lane, reads the first
    /// lane's back and compares the lanes' with them.
    pub(super) fn computed_with(&self, v: Value, depth: u32) -> bool {
        let x = self.x;
        let readers = self.index.readers.get_or_init(|| {
            let mut readers: FxHashMap<Value, Vec<&'a Inst>> = FxHashMap::default();
            for i in x.p.blocks.iter().flat_map(|b| &b.insts) {
                for r in &i.reads {
                    let at = readers.entry(r.1).or_default();
                    if !at.last().is_some_and(|&l| std::ptr::eq(l, i)) {
                        at.push(i);
                    }
                }
            }
            readers
        });
        readers.get(&v).into_iter().flatten().any(|i| {
            let name = i.name();
            let moves = matches!(
                name,
                "s_mov_b32"
                    | "s_mov_b64"
                    | "v_mov_b32"
                    | "v_readfirstlane_b32"
                    | "v_readlane_b32"
                    | "v_writelane_b32"
                    | "v_cndmask_b32"
            );
            match &i.fields {
                Fields::Sop { .. } | Fields::Valu(_) if moves => {
                    depth > 0 && i.writes.iter().any(|w| self.computed_with(w.1, depth - 1))
                }
                Fields::Sop { .. } | Fields::Valu(_) => {
                    !(name.starts_with("v_cmp") || name.starts_with("s_cmp"))
                }
                _ => false,
            }
        })
    }

    /// The resource descriptors that take the scalar load `of` as a leaf of their source, as
    /// (the instruction using the descriptor, the dword of the load it starts at), in the
    /// order of `Resources::descriptors` and one per descriptor (its first leaf that is the
    /// load).
    pub(super) fn load_uses(&self, of: Site) -> impl Iterator<Item = (Site, u8)> + '_ {
        let all = self.index.load_uses.get_or_init(|| {
            let mut all = LoadUses::default();
            for (n, d) in self.x.res.descriptors.iter().enumerate() {
                if d.role != Role::Resource {
                    continue;
                }
                d.source.for_each_leaf(&mut |leaf| {
                    if let Source::Loaded { load, first } = *leaf {
                        let at = all.entry(load).or_default();
                        if at.last().is_none_or(|u| u.0 != n) {
                            at.push((n, d.site, first));
                        }
                    }
                });
            }
            all
        });
        all.get(&of).into_iter().flatten().map(|u| (u.1, u.2))
    }

    /// Whether the scalar load `load` is (a leaf of) a sampler's source: what
    /// [`Self::descriptor_data`] leaves alone as no view's.
    pub(super) fn is_sampler_load(&self, load: Site) -> bool {
        self.index
            .sampler_loads
            .get_or_init(|| {
                let mut loads = FxHashSet::default();
                for d in self
                    .x
                    .res
                    .descriptors
                    .iter()
                    .filter(|d| d.role == Role::Sampler)
                {
                    d.source.for_each_leaf(&mut |leaf| {
                        if let Source::Loaded { load, .. } = *leaf {
                            loads.insert(load);
                        }
                    });
                }
                loads
            })
            .contains(&load)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{texture_and_uav_tables, texture_tables};
    use super::super::{Lower, Parts};
    use crate::native::{ComputeIo, HwStage, NativeProgram, RootParam, StageIo, UsedResource};
    use crate::{io, ir, resource, structure};

    const S_ENDPGM: u32 = 0xBF81_0000;

    /// [`Lower::read_as_number`] and [`Lower::computed_with`] answer from the
    /// indexes they make on their first call (`numbers`, `readers`) as the scans of the whole
    /// program they replace did (kept here as they were), for every value of a hand-made program
    /// and of four of `resource::tests`' waterfall loops, at every depth up to the one
    /// `descriptor_data` asks for (6). In the hand-made program a value moved twice and then
    /// added is computed with from two moves on, a value only a join reads is a number, and one
    /// nothing reads is neither; in a waterfall loop a descriptor's dword moved into a VGPR,
    /// picked per lane, read back from the first lane and compared is a number nothing computes
    /// with. (After trustno1-coder/VIctory-NVIDIA 7cc0d153, GPL-3.0-or-later, which has no test
    /// of it.)
    #[test]
    fn the_indexes_of_readers_answer_as_the_scans_did() {
        use crate::gfx10::Fields;
        use crate::ir::{Program, Reg, Value};
        use crate::resource::tests::{
            WATERFALL_FETCHED_WAVE32, WATERFALL_JOINED_MIXED_WAVE32, WATERFALL_JOINED_WAVE32,
            WATERFALL_PICKED_WAVE32,
        };
        use std::collections::{BTreeSet, HashMap};

        // `read_as_number` and `computed_with` before the indexes.
        fn number_by_scan(p: &Program, v: Value) -> bool {
            p.blocks.iter().any(|b| {
                b.phis.iter().any(|phi| phi.args.contains(&v))
                    || b.insts.iter().any(|i| {
                        matches!(i.fields, Fields::Sop { .. } | Fields::Valu(_))
                            && i.reads.iter().any(|r| r.1 == v)
                    })
            })
        }
        fn computed_by_scan(p: &Program, v: Value, depth: u32) -> bool {
            p.blocks.iter().flat_map(|b| &b.insts).any(|i| {
                if !i.reads.iter().any(|r| r.1 == v) {
                    return false;
                }
                let name = i.name();
                let moves = matches!(
                    name,
                    "s_mov_b32"
                        | "s_mov_b64"
                        | "v_mov_b32"
                        | "v_readfirstlane_b32"
                        | "v_readlane_b32"
                        | "v_writelane_b32"
                        | "v_cndmask_b32"
                );
                match &i.fields {
                    Fields::Sop { .. } | Fields::Valu(_) if moves => {
                        depth > 0 && i.writes.iter().any(|w| computed_by_scan(p, w.1, depth - 1))
                    }
                    Fields::Sop { .. } | Fields::Valu(_) => {
                        !(name.starts_with("v_cmp") || name.starts_with("s_cmp"))
                    }
                    _ => false,
                }
            })
        }
        // The value the first `name` that writes `s<reg>` gives it.
        fn written(p: &Program, name: &str, reg: u8) -> Value {
            p.blocks
                .iter()
                .flat_map(|b| &b.insts)
                .filter(|i| i.name() == name)
                .find_map(|i| i.write(Reg::S(reg)))
                .unwrap()
        }
        // `words` as `lower_wave` lowers a wave32 program, held by a lowering that has not
        // begun: every value's answers from the indexes and from the scans, which agree and
        // are not all alike; then `check`.
        fn agree(
            words: &[u32],
            layout: Vec<RootParam>,
            used: Vec<UsedResource>,
            check: impl FnOnce(&Program, &Lower<'_>),
        ) {
            let sgprs: u32 = layout.iter().map(|p| p.sgprs).sum();
            let native = NativeProgram {
                stage: HwStage::Cs,
                wave64: false,
                vgprs: 256,
                layout,
                used,
                io: StageIo::Cs(ComputeIo {
                    rsrc2: 1 << 15 | sgprs.max(2) << 1,
                    threads: [1, 1, 1],
                }),
                code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
            };
            let p = ir::build(&native.code, false, 256).unwrap();
            let st = structure::structure(&p).unwrap();
            let res = resource::track(&p, &native.layout, native.stage, Some(&st)).unwrap();
            let raised = io::raise(&p, &native).unwrap();
            let parts = Parts {
                native: &native,
                p: &p,
                st: &st,
                io: &raised,
                res: &res,
                inputs: vec![],
                outputs: vec![],
                prims: vec![],
                mesh_stride: 0,
            };
            let bad = HashMap::new();
            let l = Lower::new(&parts, &bad);
            let mut values = BTreeSet::new();
            values.extend(p.inputs.iter().map(|r| r.1));
            for b in &p.blocks {
                for phi in &b.phis {
                    values.insert(phi.value);
                    values.extend(phi.args.iter().copied());
                }
                for i in &b.insts {
                    values.extend(i.reads.iter().chain(&i.writes).map(|r| r.1));
                }
            }
            let mut answers = BTreeSet::new();
            for &v in &values {
                let number = l.read_as_number(v);
                assert_eq!(number, number_by_scan(&p, v), "{v:?} read as a number");
                answers.insert(("number", number));
                for depth in 0..=6 {
                    let computed = l.computed_with(v, depth);
                    assert_eq!(
                        computed,
                        computed_by_scan(&p, v, depth),
                        "{v:?}, {depth} moves"
                    );
                    answers.insert(("computed", computed));
                }
            }
            assert_eq!(answers.len(), 4, "{answers:?}");
            check(&p, &l);
        }

        let chain = [
            0xBE84_0380, // s_mov_b32 s4, 0
            0xBE85_0304, // s_mov_b32 s5, s4
            0xBE86_0305, // s_mov_b32 s6, s5
            0x8007_0606, // s_add_u32 s7, s6, s6
            0xBF06_8007, // s_cmp_eq_u32 s7, 0
            0xBF85_0001, // s_cbranch_scc1 -> the join
            0xBE87_0381, // s_mov_b32 s7, 1
            0xBE88_0307, // the join: s_mov_b32 s8, s7
            S_ENDPGM,
        ];
        agree(&chain, vec![], vec![], |p, l| {
            let s4 = written(p, "s_mov_b32", 4);
            for depth in 0..=6 {
                assert_eq!(l.computed_with(s4, depth), depth >= 2, "s4, {depth} moves");
            }
            let one = written(p, "s_mov_b32", 7);
            assert!(
                l.read_as_number(one) && !l.computed_with(one, 6),
                "the 1 the join reads"
            );
            let s8 = written(p, "s_mov_b32", 8);
            assert!(
                !l.read_as_number(s8) && !l.computed_with(s8, 6),
                "s8, read by nothing"
            );
        });
        let (layout, used) = texture_tables();
        agree(WATERFALL_PICKED_WAVE32, layout, used, |p, l| {
            let dword = written(p, "s_load_dwordx8", 24);
            assert!(l.read_as_number(dword) && !l.computed_with(dword, 6), "s24");
        });
        for (words, (layout, used)) in [
            (WATERFALL_FETCHED_WAVE32, texture_tables()),
            (WATERFALL_JOINED_WAVE32, texture_and_uav_tables()),
            (WATERFALL_JOINED_MIXED_WAVE32, texture_and_uav_tables()),
        ] {
            agree(words, layout, used, |_, _| {});
        }
    }

    /// [`Lower::load_uses`] and [`Lower::is_sampler_load`] answer from the
    /// indexes they make on their first call as the scans of every descriptor they replace did
    /// (kept here as they were): for the loads and descriptor sites of four of
    /// `resource::tests`' waterfall loops, and for descriptors made up to hold every kind of
    /// source: a load that two leaves of one descriptor name (its first leaf is the use), one
    /// that two descriptors name (in the order of the descriptors), a sampler's load (not a
    /// use), and leaves of the kinds that are no load's dwords.
    #[test]
    fn the_index_of_load_uses_answers_as_the_scan_did() {
        use crate::ir::{Program, Value};
        use crate::resource::tests::{
            WATERFALL_FETCHED_WAVE32, WATERFALL_JOINED_MIXED_WAVE32, WATERFALL_JOINED_WAVE32,
            WATERFALL_PICKED_WAVE32,
        };
        use crate::resource::{Descriptor, Resources, Role, Site, Source};
        use std::collections::HashMap;

        // `load_uses` and `is_sampler_load` before the indexes.
        fn uses_by_scan(res: &Resources, of: Site) -> Vec<(Site, u8)> {
            res.descriptors
                .iter()
                .filter(|d| d.role == Role::Resource)
                .filter_map(|d| {
                    d.source.leaves().into_iter().find_map(|l| match *l {
                        Source::Loaded { load, first } if load == of => Some((d.site, first)),
                        _ => None,
                    })
                })
                .collect()
        }
        fn sampler_by_scan(res: &Resources, site: Site) -> bool {
            res.descriptors.iter().any(|d| {
                d.role == Role::Sampler
                    && d.source
                        .leaves()
                        .into_iter()
                        .any(|l| matches!(*l, Source::Loaded { load, .. } if load == site))
            })
        }
        // `words` as `lower_wave` lowers a wave32 program, with the descriptors `more` makes up
        // after the program's own, held by a lowering that has not begun: `check`.
        fn held(
            words: &[u32],
            layout: Vec<RootParam>,
            used: Vec<UsedResource>,
            more: impl FnOnce(&Program) -> Vec<Descriptor>,
            check: impl FnOnce(&Program, &Resources, &Lower<'_>),
        ) {
            let sgprs: u32 = layout.iter().map(|p| p.sgprs).sum();
            let native = NativeProgram {
                stage: HwStage::Cs,
                wave64: false,
                vgprs: 256,
                layout,
                used,
                io: StageIo::Cs(ComputeIo {
                    rsrc2: 1 << 15 | sgprs.max(2) << 1,
                    threads: [1, 1, 1],
                }),
                code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
            };
            let p = ir::build(&native.code, false, 256).unwrap();
            let st = structure::structure(&p).unwrap();
            let mut res = resource::track(&p, &native.layout, native.stage, Some(&st)).unwrap();
            let raised = io::raise(&p, &native).unwrap();
            let made_up = more(&p);
            res.descriptors.extend(made_up);
            let parts = Parts {
                native: &native,
                p: &p,
                st: &st,
                io: &raised,
                res: &res,
                inputs: vec![],
                outputs: vec![],
                prims: vec![],
                mesh_stride: 0,
            };
            let bad = HashMap::new();
            let l = Lower::new(&parts, &bad);
            check(&p, &res, &l);
        }

        // The waterfall loops: every site, as a load and as a use.
        let mut with_uses = 0;
        let mut samplers = 0;
        for (words, (layout, used)) in [
            (WATERFALL_PICKED_WAVE32, texture_tables()),
            (WATERFALL_FETCHED_WAVE32, texture_tables()),
            (WATERFALL_JOINED_WAVE32, texture_and_uav_tables()),
            (WATERFALL_JOINED_MIXED_WAVE32, texture_and_uav_tables()),
        ] {
            held(
                words,
                layout,
                used,
                |_| vec![],
                |p, res, l| {
                    for (b, block) in p.blocks.iter().enumerate() {
                        for i in 0..block.insts.len() {
                            let site = (b, i);
                            let uses: Vec<_> = l.load_uses(site).collect();
                            assert_eq!(
                                uses,
                                uses_by_scan(res, site),
                                "uses of the load at {site:?}"
                            );
                            assert_eq!(
                                l.is_sampler_load(site),
                                sampler_by_scan(res, site),
                                "{site:?} a sampler's load"
                            );
                            with_uses += usize::from(!uses.is_empty());
                            samplers += usize::from(l.is_sampler_load(site));
                        }
                    }
                },
            );
        }
        assert!(
            with_uses > 0 && samplers > 0,
            "{with_uses} loads used, {samplers} samplers'"
        );

        // Descriptors made up: three loads, and a value for the sources that name one.
        let (l1, l2, l3, l4) = ((0, 1), (0, 2), (0, 3), (0, 4));
        let words = [0xBE84_0380, S_ENDPGM]; // s_mov_b32 s4, 0
        let more = |_: &Program| {
            let v = Value(0);
            let load = |load: Site, first: u8| Source::Loaded { load, first };
            let at = |n: usize| (1, n);
            let resource = |n: usize, source: Source| Descriptor {
                site: at(n),
                role: Role::Resource,
                source,
            };
            let sampler = |n: usize, source: Source| Descriptor {
                site: at(n),
                role: Role::Sampler,
                source,
            };
            vec![
                resource(0, load(l1, 0)),
                // Names l1 twice (the first, dword 2, is the use), l2 once, a constant and a
                // load of l4 that is no descriptor's dwords.
                resource(
                    1,
                    Source::Phi {
                        block: 0,
                        args: vec![
                            load(l1, 2),
                            Source::Select {
                                scc: v,
                                args: vec![load(l2, 0), load(l1, 4), Source::Constant(vec![1])],
                            },
                            Source::Fetched { load: l4, first: 0 },
                        ],
                    },
                ),
                // A lane mask and a join of lanes, one edge no lane takes.
                resource(
                    2,
                    Source::Lanes {
                        mask: v,
                        args: vec![
                            Source::Fetched { load: l1, first: 0 },
                            Source::LanePhi {
                                block: 0,
                                args: vec![None, Some(load(l2, 1))],
                            },
                        ],
                    },
                ),
                sampler(3, load(l3, 0)),
                sampler(
                    4,
                    Source::Phi {
                        block: 0,
                        args: vec![load(l1, 0), load(l3, 2)],
                    },
                ),
            ]
        };
        held(&words, vec![], vec![], more, |_, res, l| {
            let at = |n: usize| (1, n);
            let uses = |of: Site| l.load_uses(of).collect::<Vec<_>>();
            assert_eq!(uses(l1), [(at(0), 0), (at(1), 2)]);
            assert_eq!(uses(l2), [(at(1), 0), (at(2), 1)]);
            assert_eq!(uses(l3), []);
            assert_eq!(uses(l4), []);
            assert_eq!(uses((0, 5)), []);
            assert!(l.is_sampler_load(l1) && l.is_sampler_load(l3));
            assert!(!l.is_sampler_load(l2) && !l.is_sampler_load(l4));
            for site in [l1, l2, l3, l4, (0, 5), (7, 7)] {
                assert_eq!(uses(site), uses_by_scan(res, site), "{site:?}");
                assert_eq!(
                    l.is_sampler_load(site),
                    sampler_by_scan(res, site),
                    "{site:?}"
                );
            }
        });
    }
}
