# What of the tree before larp is carried over

This file is this fork's, not larp's. On 2026-12-06 the repository was moved from Darner onto
larp (release `v1.1.12`, commit `0890fd3009923a129944a3ae8eff21adc47c72c7`; the same day larp's
`main` at `56e8ad001364c9a73f36d90db61b56c558f78ed6` was merged on top, and on 2026-12-07
`main` at `17ded0064dbada860b19ea109546745100a0a7b8`, later at
`54c5a3de1be8bd8ff9399e6b21709ff879048694`, at `5807999432e8636aa619180ee2defe1999cb8c0e` and
at `7c24b49b3ecb252393a9cce9dc21b18e5b36b869`;
none changed the two places pieces 1 and 2 are in
(`17ded006` only replaced two lookups in `descriptor_data`, outside the image branch, by tables
made once; `54c5a3de`, `58079994` and `7c24b49b` did not touch the translator); the line numbers below are `v1.1.12`'s). The Darner tree
with our 15 commits on top is at the tag `before-larp`; its own `docs/carried-over.md` there
says what had come over from the first tree (tag `before-darner`), and the numbers 1 to 17 used
below are that file's.

The test for what is carried over (the owner, 2026-12-06): it would be a good addition to larp,
that is a fix, a feature or an improvement larp does not have. The pieces live in this fork
only; no pull request is prepared. Each piece is read in larp's code first, goes in as a commit
of its own, and stays only if it proves itself (`CLAUDE.md`).

## Kept

Pieces 1 and 2 are in the code (2026-12-06); piece 3 waits for its gate.

| # | Piece | From | Where in larp (at `v1.1.12`) | State in larp | Proof before it stays | Status |
|---|---|---|---|---|---|---|
| 1 | An image descriptor tells a null view from a bound one. A bound texture 1, 5, 9... texels wide read as no texture; a null view read as 65,536 wide | `d27344523` at `before-larp`; there from the first tree's `1413c9252` | `crates/larp-shader/src/emit/lower.rs`, `descriptor_data`, image branch (8368 to 8404) | The same code as Darner's before the fix | Tests of the values read, on the card and on WARP; the archive translates to the same lists before and after; larp-shader's own tests still pass; the owner's look | **in.** Tests T1 to T4 in `emit/image_tests.rs`: before the fix a null view read `0xC0000000`, `0xFFFFFFFF`, `0xFFFF0FAC` in dwords 1 to 3 and a texture 1 or 5 wide read 0 in dword 1, on both; after it they pass. The owner's look waits for a warm cache |
| 2 | A size query past the view's last level reads sizes of 0, as on the console. D3D12 leaves them undefined there | `d27344523` at `before-larp`; there from the first tree's `5ddac485d` | same file, the image operation 72 (12744 to 12776) | The same code as Darner's before the fix | As 1 | **in, not word for word.** The Darner fix took the level count from the same query that asks the level past the last; D3D12 leaves the count undefined there too (this PC's card gives the count, WARP gives 0). Here the count is asked at level 0, one more size query for each translated one. Tests T6 to T9: sizes past the last level already read 0 on this card and on WARP before the fix, so that test pins the behaviour here and does not prove the fix; the level count past the last level read 0 on WARP before it and reads the count now. The owner's look waits for a warm cache |
| 3 | A constant buffer view not on 256 bytes is bound, not left null | `f173adadc` at `before-larp`; there from the first tree's `666217794` | `crates/larp-gpu/src/descriptor/host.rs`, `make`, the `View::Constant` arm (3210) | larp leaves the view null and warns once: "constant view: not on 256 bytes on the host, not made". larp handles such views elsewhere (`draw.rs` `table_constants` and `root_view`: read in the heap view by offset, copied, or filled into the list's scratch memory at submission); the null view is what those leave over | Carried over only if that exact warning shows in a run's log on larp. Then the design is put to the owner before any code, and it extends larp's own path | waits for its gate |

1 and 2 change the translator, so the shader cache is emptied once; they go in together. The
pipeline files are named by a hash of the translated code (`crates/larp-gpu/src/pipeline/blobs.rs`),
so only pipelines whose translation really changed are compiled again.

What was checked for both (2026-12-06, nothing of it run in the world):
- larp-shader's own six tests pass before and after; with the nine new ones, 15.
- `larp translate --validate --list` over the whole archive, before and after, validated with
  `C:\Tools\dxc\bin\x64\dxil.dll`: 26,148 programs translated of 26,148 both times, the
  68,171 lines for programs identical, the counts of what the validator refuses identical.
- Not done: no start of the title with the new translator, so the refilled cache and the
  picture are unseen.

Our changes in larp's own files for these two pieces:

| File | Change | Empties the shader cache |
|---|---|---|
| `crates/larp-shader/src/emit/lower.rs` | Pieces 1 and 2 | yes |
| `crates/larp-shader/src/emit/mod.rs` | One `mod` line for `image_tests` | yes |
| `crates/larp-shader/src/emit/buffer_tests.rs` | The harness can run with further views in its heap (`MoreViews`, `run_cases_more`), and three of its helpers are visible to `image_tests` | no: in `aux_sources` since the merge of larp's `6e833784` |
| `crates/larp-shader/src/emit/image_tests.rs` | New, ours: the tests | no: listed in `crate::aux_sources`, which no key holds |
| `crates/larp-shader/src/lib.rs` | `image_tests.rs` added to `aux_sources` (since the merge of larp's `6e833784`) | yes, once |
| `crates/larp-shader/src/emit/by_hash.rs` | The test of `aux_sources`' length counts it (6, not 5) | yes, once |
| `crates/larp-shader/tests/sources.rs` | Its `AUX` list names `emit/image_tests.rs` | no |

Two planned cases have no test. A size query of an unordered view cannot be built with larp's
harness (the translation takes that kind from the container's resource list); its code is
unchanged. And see the open case of piece 2 below.

One thing no test covers: piece 1 sets bit 20 of dword 1 (the lowest bit of the format field)
for every bound view, where the console has the view's real format code. Title code that reads
the format out of dword 1 would see format 1. It was the same on Darner from `d27344523` on and
nothing was seen there in play.

## Changes of our own to larp's code

Not from an earlier tree: made here, at the owner's word.

| File | Change | Empties the shader cache |
|---|---|---|
| `crates/larp-game/src/settings.rs` | The menu's "Frame-rate cap" (`frame_rate`) offers 90 and 120 beside larp's 30, 40 and 60 (owner, 2026-12-07). The value goes into the title's own field as before; `LARP_FRAME_RATE` already took any rate from 1 to 1000. Not seen in play: how the title's game clock behaves above 60 is unknown | no |
| `crates/larp-core/src/logging.rs` | The log lines carry colour codes only when stderr is a console (owner's report, 2026-12-07). larp's launchers pipe stderr into the log file, where the codes showed as `[2m`, `[32m`, `[0m` around every field. A fix, no switch. Checked with `cargo check -p larp-core` only: no exe built, no log seen | no |
| `docs/launchers/3-`, `4-` and `5-Play-*.bat` (six files) | The play launchers set `LARP_D3D12_DRED=1` unless the variable is already set (owner, 2026-12-07, after a GPU hang, `0x887A0006`, whose log could not name the command: device-removed data was off). larp's own default stays `0`; `LARP_D3D12_DRED=0` set before a launcher is started turns it off. Not run yet | no |
| `docs/launchers/3-`, `4-` and `5-Play-*.bat` (six files) | The play launchers write the log as UTF-8 without a byte order mark (owner, 2026-12-10). Windows PowerShell 5.1's `Tee-Object` wrote it as UTF-16 LE, has no encoding option, and broke every line longer than the console's width; the exe's first line of stderr came out as a `NativeCommandError` block. Each line now goes through a `StreamWriter` (flushed at every line, so the log is whole after a crash) and on to the console as plain text, and `[Console]::OutputEncoding` is UTF-8 while the exe runs (put back after it), so text that is not ASCII is read from the exe as UTF-8. The readers (`zip-logs`, `startup-report`, `tools/frame-report`, `tools/queue-report`, `tools/ab.py`) already take UTF-8 and still read older UTF-16 logs. A fix, no switch. Checked from a scratch folder with a stand-in for `larp.exe`: no mark, no NUL bytes, `é→ü` kept, a 417-character line whole, an exit code of 1 passed to the launcher. Not run with the title | no |
| `apps/larp/src/startup_report.rs`, `main.rs` | `larp startup-report` without `--log` takes the newest `*.log` of the `logs` folders it looks in, not only `play.log`: larp's launchers write `larp-<profile>-<time>.log` and nothing writes `play.log` (review of 2026-12-09, after the merge of `6e833784`). A fix, no switch | no |
| `apps/larp/src/ziplogs.rs` | `zip-logs` takes the newest 12 text files of each logs folder, not all of them, and at most the last 32 MiB of any text file (a UTF-16 one keeps its byte order mark): the launchers keep a log of every run and now zip them all after a crash, which read gigabytes and could pass a zip's 4 GiB. Same review. The pipelines folder for the pipeline notes, worked out here as a run does it, is larp's own since `fc8f8a8a` (ours yielded at that merge). A fix, no switch | no |
| `apps/larp/src/hooks.rs`, `crates/larp-gpu/src/fence.rs`, `crates/larp-hle/src/lib.rs` | larp's detour of the title's fence wait (`LARP_OPT_FENCE_WAIT`) settles the submissions in the air before it blocks, as `SetEventOnCompletion` with a null event does (`fence::settle_before_wait`). Same review. Not done: the detour still ignores the title's `mode` argument, whose values are not known here. Not played | no |
| `crates/larp-game/src/settings.rs`, `crates/larp-hle/src/settings.rs` | Taken back at the merge of larp's `fc8f8a8a`: larp names the title's quality levels 4 and 5 "custom" and "special" itself there (`Setting::title_only_choice`), the fix ours made on 2026-12-09 (owner's report: "Default (Game): 4" for volumetrics quality). Ours yielded; the files are larp's again in that place | no |
| `crates/larp-gpu/src/record_stats.rs` | The copy-queue window line's `budget_bytes` is the budget larp keeps to (`Figures::budget`), not the system's own. Same review | no |
| `crates/larp-hle/src/modules/xasync.rs` | `LARP_XASYNC_TIMER=1`: delayed submissions wait on one shared timer thread instead of an OS thread each (owner, 2026-12-09, after a comparison with MiniXS). Taken from MiniXS (github.com/Androtim/MiniXS, `8e223f79`, Androtim, GPL-3.0), put inside larp's `Queue::submit` with larp's per-delay thread kept as the default and as the fallback; termination takes the timer's waiting tasks out with the rest (`drain_pending_tasks`). Unlike MiniXS, the timer thread never runs the title's code: an immediate port's callback, a monitor or a canceled callback is delivered on a thread of its own, so one that blocks holds up no other delay. Speed work, off by default (`SWITCHES.md`). Tests `timer_*` in the file; not played, not measured | no |
| `crates/larp-hle/src/modules/xasync.rs` | `LARP_XASYNC_SPAWN_COUNT=1`: larp's `Pool::submit` also counts the workers it started that have not yet taken the pool's lock, and starts one only when more tasks wait than idle and starting workers together (owner, 2026-12-09, the second part of the same MiniXS piece, `8e223f79`). Off, larp's rule (idle workers only) is unchanged. Not taken from MiniXS: its warning instead of a panic when a worker cannot start. Speed work, off by default (`SWITCHES.md`). Tests `spawn_counting_*` in the file; not played, not measured | no |
| `crates/larp-gpu/src/barriers.rs` | `LARP_BARRIER_LEAN=1`: in `Read::texture`, an entry of the texture the entry before named takes its lookup (place in `copies`, depth with unordered access, twin) instead of `host_side` again; `Read::dedup_kept`, after `widen` and `host_access` in `title_groups`, drops kept global barriers another kept one of the call covers (owner, 2026-12-09, from MiniXS, github.com/Androtim/MiniXS, `cb935e10`, Androtim, GPL-3.0). Changed from MiniXS: calls keeping more than 64 are left alone (the comparison is quadratic), and the cached lookup no longer also holds the raw texture pointer (taken from `copies`). Off, larp's code is unchanged. Speed work, off by default (`SWITCHES.md`). Tests `dedup_*` in the file; the cached lookup has no test of its own (it needs title textures); not played, not measured | no |
| `crates/larp-gpu/src/descriptor/host.rs` | `LARP_SLOT_BITS=1`: `HostHeap::next` holds, beside larp's `Vec<bool>` of taken dynamic slots, the same as bits (`SlotBits`); `HostHeap::dynamic` searches the bits a word at a time (MiniXS's `scan_free_run`, github.com/Androtim/MiniXS, `8e223f79`, Androtim, GPL-3.0), `give_back` frees them with the `Vec<bool>` (owner, 2026-12-09). Changed from MiniXS: the bits do not replace larp's `Vec<bool>` (which larp's `give_back` and its tests read), and the search keeps larp's two ranges (MiniXS's second range also takes a run across the place the search starts), so it finds the slot larp's would. larp's search is left at its indentation inside the new `else`. Off, the bits are not made. Speed work, off by default (`SWITCHES.md`). Tests `slot_bits_*` and `give_back_frees_the_slots_in_the_bits_too` (4,000 random cases against larp's search); not played, not measured | no |
| `crates/larp-hle/src/modules/dstorage.rs`, `dstorage/store.rs` | `LARP_DSTORAGE_HIT_DIRECT=1`: for a `Destination::Buffer` (never `Destination::Title`) the BCPack store is asked through `Wanted::get_or_into`, which reads a hit of at least 64 KiB that fits straight into the destination (head into the thread's scratch, bytes into the destination, CRC checked there) and any other as `Wanted::get` reads it; counting and eviction of a bad record as `get_from` (owner, 2026-12-09, from MiniXS, github.com/Androtim/MiniXS, `2bf3d24d`, Androtim, GPL-3.0). Changed from MiniXS: off by default (MiniXS: on unless `0`), only hits of 64 KiB and up (the direct read takes a second file read where it saves a copy), the head read into the thread's scratch instead of a new `Vec` each hit, larp's `get` path kept whole beside it. Speed work, off by default (`SWITCHES.md`). Tests `direct_hit_*` in `store.rs`; not played, not measured | no |
| `crates/larp-shader/src/emit/bitcode/opt.rs`, `emit/shader.rs`, `emit/mod.rs`, `lib.rs` | `LARP_SHADER_BARRIER_DEDUP=1`: `Module::dedup_barriers`, run in `Shader::finish` after `optimise` (only with the clean-up on), keeps one of two `dx.op.barrier` calls of a block with nothing between them that touches memory, the one whose mode covers the other's (owner, 2026-12-09, the adjacent case of MiniXS's `dedup_barriers`, github.com/Androtim/MiniXS, `1b926481`, Androtim, GPL-3.0). Not taken: MiniXS's read-after-read case, which drops a barrier between two reads of group-shared memory before a return, and its place among the `LARP_SHADER_OPT` bits (which an unset `LARP_SHADER_OPT` turns on): a switch of its own, off by default, in `larp_shader::SWITCHES`. Tests `barrier_dedup_*` in `emit/fork_tests.rs` (ours, in `aux_sources`, with `tests/sources.rs`'s list); larp's GPU buffer tests pass with it on and off. Not played, not measured | **yes** |
| `crates/larp-shader/src/emit/lower.rs`, `emit/mod.rs`, `lib.rs` | `LARP_SHADER_WIDE_LOADS=1`: `memory_smem` reads an `s_load_dwordx8` or `x16` of title memory through `memory_wide_load`: one `memory` lookup of the first dword's page and loads of four dwords from it where all lie on that page, else larp's groups of four as before (owner, 2026-12-09, after MiniXS's `memory_group` of up to 16 dwords, github.com/Androtim/MiniXS, `4997a464`, Androtim, GPL-3.0). Changed from MiniXS: the crossing case is larp's own code, not a loop of single dwords; no `even_low_bits` proof of alignment (larp has none). larp's `page_boundaries` suite (x8 and x16 at nine places around two page boundaries, on the card) passes with it on and off, and the new path was seen to run. Not played, not measured | **yes** |
| `crates/larp-shader/src/emit/buffer_tests.rs` | Test code only: `ONE_AT_A_TIME`, `device` and `run_two_views` are `pub(in crate::emit)`, for this fork's test of repeated exchanges between the two host waves of a console wave of 64 (`emit/fork_tests.rs`, `exchanges`; owner, 2026-12-10, before porting MiniXS's two-bank exchange). The test runs a loop of 256 rounds, each a cross-wave `v_readlane_b32` and a lane mask read as data, in groups of 64, 128 and 1024 threads, 20 dispatches each, on the card, and checks every thread of the first 128. It passes on larp's code (four times); with the trailing barrier of both exchanges taken out (the race a wrong bank would make) it fails at once. Both files are in `aux_sources` | no |
| `crates/larp-shader/src/emit/by_hash.rs` | Test code only: larp's test `scoped_and_core_sources_are_disjoint_and_unparsed_rules_stay_empty` counts 7 files in `aux_sources`, this fork's `emit/fork_tests.rs` among them (2026-12-10; it failed from `2acc0f121` on). The file is in `sources()` | yes |
| `crates/larp-gpu/src/pipeline/manifest.rs` | This fork's five runtime switches (`LARP_SLOT_BITS`, `LARP_BARRIER_LEAN`, `LARP_DSTORAGE_HIT_DIRECT`, `LARP_XASYNC_TIMER`, `LARP_XASYNC_SPAWN_COUNT`) join `RUNTIME_ONLY`, so setting one no longer starts a new warm manifest: none reaches a pipeline's description, and an A/B of one of them otherwise started every run that changed it without the manifest (owner, 2026-12-10, after a look at larp's PRs 5003 and 5011, which do the same for larp's own switches). Our two `LARP_SHADER_*` switches change translations and stay in the identity. A fix, no switch. Test `fork_runtime_switches_keep_the_warm_manifest` | no |
| `crates/larp-shader/src/emit/lower.rs`, `emit/bitcode.rs` | Taken out, not added (owner, 2026-12-10: "remove any linux/AMD code that is not gated"): `v_cmp_lg_f32` and `_f16` lower to one `fcmp one` again, not `olt \| ogt`. larp wrote the pair because the AMD D3D12 driver runs `one` as unordered; by larp's own comment NVIDIA's and WARP's do not. `pred::ONE` loses its `allow(dead_code)`. A fix of this fork's own, no switch. Test `lg_compare` in `emit/fork_tests.rs` (ours, in `aux_sources`): every pair of ten values, NaNs, infinities and signed zeros among them, on the card and on WARP. Not played | **yes** |
| `crates/larp-shader/src/emit/lower.rs` | Taken out: `size_view_handle`, larp's `d5656ef33` (a buffer's size query on a handle of its own, not uniform, so that AMD's `amdxc64` does not crash compiling it). The size query takes the handle its loads take, as before that commit (owner, 2026-12-10). No switch. No test measures a buffer on the card: what speaks for it is that larp ran this form on NVIDIA cards before that commit, and that `larp translate --validate` over the title's 26,148 programs gives each the outcome it had (the run does not say how many translations changed). Not played | **yes** |
| `crates/larp-shader/src/emit/bitcode.rs` | Taken out: the writer's folding of an empty latch (a block that only branches back to its loop header) into its one predecessor, which larp does because "the AMD driver hangs on divergent loops otherwise" (owner, 2026-12-10). Blocks are written as the module has them; `single_latches` is kept (larp's CFG clean-up counts on it). It was in larp from the first import, so larp never ran on an NVIDIA card without it: **unproven in play**, and the one of these to take back first if a program hangs the card. No switch. The tests of `emit/bitcode.rs`, `emit/lower.rs` and the card tests (`buffer_tests`, this fork's exchange loop among them) pass, 108 of the crate's 151; the translate run above is unchanged | **yes** |
| `crates/larp-hle/src/modules/xmem.rs`, `apps/larp/src/run.rs` | Taken out: the 512 MiB of address space reserved below 4 GiB before the host device is made (`reserve_low4g_cushion`, its release and the retry in `XMemVirtualAlloc`), larp's `151d91fa9` for AMD's `amdxc64.dll` on an RX 9070 XT (owner, 2026-12-10). That commit's report of a failed 32-bit allocation (`log_low4g_map`) is kept. No switch. Not played: should the title's 32-bit allocation at start ever fail here, this is what to put back | no |
| `crates/larp-gpu/src/shadow.rs`, `heaps.rs`, `pipeline/manifest.rs` | larp's pull request 5119 (merge `11989c4e0`), placing buffer objects' uploaded copies in the card heaps, came in behind this fork's `LARP_UPLOADED_PLACED`, and is **taken out again** at the owner's word of 2026-12-10 ("Keep 3662's"): larp's pull request 3662's `LARP_COPIES_PLACED` places the same copies in zeroed, never-reused slabs, and one way is kept, not two. Gone: the switch, `uploaded_buffer`, `in_place_of_unfilled` and the lookup's swap, their tests and the test-only lock they needed; `uploaded_copy` is 3662's again. `piece_len` (larp's) stays | no |
| `crates/larp-gpu/src/dlssfg.rs`, `host.rs` | Taken out, not added (owner, 2026-12-10: "filter out AMD GPU / Linux code", said of the merge of larp's `712074ef`): the pacer for 2x frame generation on a single graphics queue, larp's `ef2e77cca` and its follow-up `e5c495ea9` (`LARP_FG_MIDFRAME`; on by default only under Wine, for drivers such as RADV with one graphics queue, off on Windows unless set to `1`), with its row in `docs/environment-variables.md`. Both commits are reverted whole; larp's `278c8452a`, which serialises the GRAPHICS queue's submissions and DLSS frame generation's Present (an `nvwgf2umx.dll` crash) and came after them, is kept. Unlike the removals above this code was gated; the owner asked for it out all the same. No switch. Not played: on Windows with the variable unset nothing changes. `dlssfg.rs` changes often in larp, so later merges may conflict here: take larp's lines and leave the pacer out | no |
| `crates/larp-shader/tests/ssr_pre_passes.rs` | larp's pull request 4059's test also checks that both ray pre-passes stay in `STRIPPED_GONE`, as `tests/tiled_shadows.rs` does (kadiratesdev's review). Test code only, outside the cache's key. Commit `b51d2aa6d` | no |
| `crates/larp-shader/src/emit/buffer_tests.rs`, `emit/lower.rs` | larp's pull request 3825: its card test's "tie" added a whole step of the half and landed on the next half; it adds half a step now (`- 26`), so the card is checked on real ties to even. In `lower.rs` a stale reference to #2575 and two blank lines go (jfm1894). Commit `84981ff1a` | **yes** |
| `crates/larp-gpu/src/draw.rs`, `indirect.rs` | larp's pull request 1663: after the counted split's `ExecuteIndirect` the group base is set back to 0 (vanya890's open request); `native_large_dispatch_on_gpu` fails instead of passing when the runtime reports no `Max1DDispatchSize`; "in parts", not "in two parts". The native way is unproven here: a test binary loads Windows' own runtime, which reports no limit. Commit `ea67acdc6` | no |
| `crates/larp-gpu/src/pipeline/samplers.rs`, `pipeline/manifest.rs`, `.env.example` | larp's pull request 2910 merged over larp's `GENERATION` (#2206): `places_in` takes the primed length; the pull request's tests are written for the five-argument form. `LARP_ANISO_16` stays in the warm manifest's identity, now checked by `runtime_knobs_never_name_a_description_input`, and goes into `.env.example`. Commits `92ec1b3f2`, `c493a0252` | no |
| `crates/larp-gpu/src/heaps.rs`, `pipeline/manifest.rs`, `SWITCHES.md`, `.env.example` | larp's pull request 3571: its 60 s hold of empty heaps of system memory is behind `LARP_PC_HEAP_HOLD`, off; added, as its review asked: at most 3 empty heaps a kind and release of the extra ones when RAM is below `LARP_HOST_RAM_FLOOR_MB`. Its `MAKE_LOCK` goes in as a fix. Its halving of the upload arenas and of `texevents`' bound is not taken (never measured apart; 3662 sizes by the 32 MiB arena). Written on larp's `Free` (#4363). Merge `af80bcb1b` | no |
| `crates/larp-gpu/src/heaps.rs`, `shadow.rs`, `cardmem.rs`, `texheap.rs`, `pipeline/manifest.rs`, `.env.example` | larp's pull request 3662 with cuda-cat's fixes: an emptied upload heap goes by 3662's `keeps_empty` with `LARP_UPLOAD_AHEAD` and its thread, else by 3571's rule; the worker's upload heap takes 3571's `MAKE_LOCK`; a buffer object's copy is placed by `LARP_COPIES_PLACED` first, else by `LARP_UPLOADED_PLACED` (5119), never both, and 5119's swap of an unfilled piece applies to its own pieces only (5119's way, with that test-only lock, is since taken out). Added: a test of admits from many threads (the review asked for it) and a test-only lock for the device tests that place card-heap pieces, which took each other's pieces side by side. Merge `b1f3f412d` | no |
| `linux/`, `docs/linux.md`, `flake.nix`, `flake.lock`, `devenv.*`, `.envrc`, `.gitattributes`, `.gitignore`, `.github/workflows/ci.yml`, `docs/controls-and-input.md` | Taken out, not added (owner, 2026-12-11: "filter out any AMD gpu and Linux related code since this repo only focusses on Nvidia GPU's and Windows", said of the merge of larp's `ee93df2d`): the Linux scripts, Nix flake and devenv files and `docs/linux.md` of larp's pull request 5806 (`b3d0afe6`), their `.gitattributes` and `.gitignore` lines, the CI jobs `linux-scripts` and `wine-tests` (5811, `b5120d81`, and after), and the docs' section on sharing mods under Proton (`5160667b`). The PR guard's labels for those paths stay (they only name paths). No switch | no |
| `crates/larp-gpu/src/copyheaps.rs`, `cardmem.rs`, `host.rs`, `regions.rs`, `lib.rs`, `docs/environment-variables.md` | Taken out, not added (same word): larp's packing of small host copies four to a 256 KiB heap on AMD cards under 10 GB (`7890226c`, its Wine rule `9334f419` and its bound `30e64cba`), with `LARP_PACK_COPIES` and its row. On an NVIDIA card it was off unless set. No switch | no |
| `crates/larp-gpu/src/host.rs` | Taken out, not added (same word): the Wine hint `321ac4f3` added to the warning that native 16-bit shader operations are missing (`native_16bit_missing`). The refusal messages' Wine hints (`WINE_SHADER_CAPS`, `WINE_TIER`) were in this fork before the merge and stay, as at the merges before | no |
| `crates/larp-gpu/src/hwinfo.rs`, `crates/larp-hle/src/settings/recommend.rs`, larp's docs | Kept at the merge of `ee93df2d`, though they name AMD cards and Proton: larp's recommended settings of release v1.3.1 classify the PC they run on (vendor, card family, Windows, Wine or Steam Deck) and say nothing on this PC's NVIDIA card but its own rows; taking the AMD rows out would rewrite larp's table and its tests, and conflict at every merge. Likewise larp's player docs (troubleshooting, frame generation, recommended settings) keep their AMD, Radeon and Proton text: documentation, no code. FSR (`fsr.rs`, `ffx.rs`) runs on NVIDIA too and stays; the translator's RDNA2 references are the console's GPU it emulates | no |
| `crates/larp-gpu/src/pipeline/blobs.rs`, `staging.rs`, `host.rs`, `slfg.rs` | Taken out, not added (same word), each Wine-only: vkd3d-proton's own shader cache kept with `LARP_PIPELINE_BLOBS=0` (`edfac308`), staging arenas in ReBAR memory (`27deb6d0`), an NVIDIA card DXVK reports with AMD's vendor id (`c64d77b3`, `is_amd` is the vendor id again) and the once-only Streamline log line for dxvk-nvapi (half of pull request 4409, `c682b660`; its kept-input fix, `kept_limit`, is kept). None ran on native Windows. No switch | no |
| `crates/larp-gpu/src/shadow.rs`, `heaps.rs`, `host.rs` | larp merged pull request 5119 itself (`8e8c8aaf`, squashed). It is taken out again, as on 2026-12-10 (owner: "Keep 3662's"): `shadow.rs` is this fork's with larp's memory line fields (`commit_fields`), and 5119's parts of `heaps.rs` and `host.rs` (`zeros`, `zero_pieces`, the uploaded copies' tail) are reversed. No switch | no |
| `crates/larp-gpu/src/indirect.rs`, `draw.rs`, `byteviews.rs`, `passes.rs`, `pipeline/host.rs` | larp's pull request 1663 (merge `cd53dfece`) and this fork's `ea67acdc6` yield to larp's own fix of the same stale tiles, pull request 716 (`48b2e3d1`, four parts of 65,535 groups: 262,140, past native 4K's 259,200). `indirect.rs` is larp's; the native record, the 17 parts, `options22` and the `split_signature` go. No switch | no |
| `apps/larp/build.rs`, `build_support/shader_defines.rs`, `tests/shader_defines.rs`, six `shaders/replace/*.hlsl`, `shaders/replace/README.md` | larp's pull request 995 (merge `610bd12f9`) yields to larp's own way of the same: each replacement that uses `LARP_RT_COUNTS` is compiled both ways, the counted one into `rt-counts/`, which only a diagnostics build reads. The files are larp's; `shader_defines` goes. A release and a diag build now share `target\shader-replace` without compiling it again. No switch | no |
| `crates/larp-gpu/src/barriers.rs` | `LARP_BARRIER_LEAN`'s dropping of covered global barriers (`Read::dedup_kept`, its tests) yields to larp's `Read::coalesce_globals` (`17cbb1e7`), which does it always; the switch keeps its cached texture lookup | no |
| `crates/larp-gpu/src/descriptor/host.rs` | `LARP_SLOT_BITS` follows larp's new search (`a06698e2`, pull request 5930: a free run across the place the search starts is found too). The bit search's second range ends `n - 1` past that place, `free_bit_run` is its new name (larp's is `free_run`), and `slot_bits_find_what_larps_search_finds` compares with larp's `free_run` | no |
| `crates/larp-gpu/src/heaps.rs` | Pull requests 3571 and 3662 (this fork's) joined with larp's 4620 (`f6c29944`): out of memory pauses a kind's growth for 1 s and admits one retry, another failure ends it (`HeapCreation`, in place of `refused`). The retry is opened only under `MAKE_LOCK`, after the second look found no room, so it is always ended; a heap made ahead never pauses or ends the kind (`refused_ahead`). `request` takes `try_take_locked`'s fit. Not done: `make_upload_ahead` does not ask `HeapCreation`, so with `LARP_UPLOAD_AHEAD` on (off by default) its thread may try a heap during the 1 s pause. Test `only_a_takes_refusal_ends_the_kind` | no |
| `crates/larp-gpu/src/pipeline/samplers.rs` | Pull request 2910 ported onto larp's `List` (pull request 3431, `46f4dd76`, two more title samplers): `List::prime_seeded` places `TITLE_ANISO16` after `TITLE` with `LARP_ANISO_16`, `seeded` says how many it was to place. The 16x forms are at places 27..30 now, not 25..28: a run with the switch compiles their pipelines once more. Test `a_refusal_among_the_16x_forms_keeps_the_places_before_it` | no |
| `crates/larp-hle/src/modules/gameinput.rs`, `gameinput/playstation.rs` | larp's reading of every XInput slot first (pull request 2087, `ab5927c5`) replaces this fork's `Poll` (`063ce7bb`); this fork's auto-mode rule (`a6c95f99`: PlayStation HID pads only while XInput lists none, so a remapper's pad is not read twice) goes on top through `reads_hid`, which larp's test-only `slots` now calls too | no |
| `crates/larp-shader/src/emit/buffer_tests.rs` | `run` takes larp's four arguments again and this fork's views go through `run_more`, so larp's new tests call it as written. 3825's card test stays beside larp's `a5_f32_to_f16_rtne_and_rtz_keep_the_console_bits_on_gpu` | no |
| `crates/larp-gpu/src/relay_priority.rs` (new), `host.rs`, `lib.rs`, `pipeline/manifest.rs` | `LARP_RELAY_PRIORITY` (`games`, `above`; off unless set): `lander` and `relay_worker` raise their own thread for as long as it runs (owner, 2026-12-11, after a comparison with skuza-oss/vodka). Taken from skuza-oss/vodka (github.com/skuza-oss/vodka, `boost_mmcss_games` in `crates/larp-gpu/src/host.rs`, at `8c65543`); vodka chooses by the CPU's thread count and has it on, here the switch chooses. The switch is in `RUNTIME_ONLY` | no |
| `crates/larp-gpu/src/list/thin.rs` | With `LARP_DEFER_LISTS` (larp's pull request 3863): a recording holds a reference to each object its calls name (the pipeline of a reset and of `SetPipelineState`, the objects of copies, resolves, queries and `ExecuteIndirect`, the resources of legacy and enhanced barriers, the heaps of `SetDescriptorHeaps`), taken through the object's own `AddRef` at the call and given back through its own `Release` once the recording is translated, let go of or dropped. A fix, without a switch: the title may let go of an object after recording a call that names it, while a thread of ours translates the call later (vodka met access violations in the NVIDIA driver on its `larp-list` threads with the title minimized). Not held: the resources in the view records of targets and clears, which a slot may still name after the title let go of them. References are given back on a translating thread between recordings, or on the title's thread at a list's reset, never where they are done with: there a title thread may be inside a submission or a list's release, under locks a freed object's release would take. And `LARP_DEFER_STEAL` (off): a submission moves its lists to the front of the queue and translates those not taken. Both from skuza-oss/vodka (github.com/skuza-oss/vodka, `crates/larp-gpu/src/list/thin.rs`, at `8c65543`), where the references are given back at once and the stealing is always on | no |
| `crates/larp-gpu/src/queues.rs`, `allocators.rs`, `barriers.rs`, `host.rs`, `list.rs`, `list/thin.rs`, `draw.rs`, `pipeline/manifest.rs` | `LARP_ASYNC_COMPUTE` (off unless set): the compute host queue is a compute queue (`queues::compute_type`, replacing larp's `COMPUTE_TYPE`), with an allocator kind `allocators::COMPUTE`; a `HostList` knows its type (`compute`), made so for a title compute list (`Host::new_title_list`, `list.rs` `fresh_list`, `spare_list`, `boxed`; `list/thin.rs` `back_list` reuses a held list only with a host list of the type its kind asks), its prelude and list behind (`prelude_list`, `open_side`); `IDLE`, the small lists (`SMALL_COMPUTE_LISTS`, `sync_list`) and the compare's lists (`pair_of`, `own_pair_of`) hand out a list of the type asked for, and while every list is direct the one they handed out before. `barriers::record` rewrites barriers on a compute list (`compute_sync`, `compute_global`, `compute_layout`, `compute_texture`), and `HostList::stated` keeps the rewritten layout; `own_use`, `card_constants_at` and `prelude` name no graphics state there; `twin_out` leaves out its draw there and `draw::State::set_again` its `OMSetRenderTargets`; `send_lists` and `send_groups` stop at a list of the other type (`check_types`). Taken from skuza-oss/vodka (github.com/skuza-oss/vodka, `fb9c548` and the fixes of its 0.5.3, `79a6612`, at `8c65543`); the legality tables are new (vodka's name wrong bits), and vodka's typed pools stop at its first list, its `fresh_list` and `spare_list` handing compute lists to the graphics queue and back. The rewrite is checked against the debug layer by `barriers::tests::the_debug_layer_takes_the_compute_rewrite` (ignored, needs Graphics Tools). The switch is in `RUNTIME_ONLY` | no |
| `crates/larp-gpu/src/host/sendprep.rs` (new), `host.rs`, `queue.rs`, `list.rs`, `pipeline/manifest.rs` | `LARP_SEND_AS_PREPARED=report` (off unless set; `_PARTS`, `_MIN_WEIGHT`): a large submission sent ahead is cut on paper into 2-3 dependency-closed groups and timed, behaviour unchanged (owner, 2026-12-11, after a comparison with skuza-oss/vodka). Taken from skuza-oss/vodka (github.com/skuza-oss/vodka, `crates/larp-gpu/src/host/sendprep.rs` and its hooks in `host.rs` and `queue.rs`, at `8c65543`), report mode only: vodka's live mode (each group sent once prepared, `execute_late_group`, the submission lock carried across groups, its checks after sending) is left out, so `submit` and `execute_late` keep larp's signatures and the plan is made without the submission lock (a slightly earlier snapshot of the flights' writes). larp has no counterpart: its `send_groups` cuts one prepared submission at bottom-of-pipe writes, and its `blocked_by` checks a submission against the flights in the air using that submission's own card plan (`planned`), so the plan's summaries, which also check the other way (a later preparation writing what an earlier list reads), are vodka's. `list.rs` gains `has_setup_sync`, the title list's pipeline syncs before its host side is taken (larp's `Repeat.syncs` is marked only then). The switches are in `RUNTIME_ONLY` | no |

## larp's open pull requests merged here

On 2026-12-10, at the owner's word ("merge the low risk PRs"), after a review of larp's open
pull requests for fixes, speed and tooling (none for Linux or AMD; six judged high risk were
declined: 3813, 4297, 3858, 3859, 4119, 4920). Each is merged at its head, not merged in larp
then; each head's base is in our history, so only the pull request's own commits came. Of the
first nine none changes a file of `larp-shader`, `shader_cache.rs` or a Cargo file: the shader
cache is kept. Of those after them (5119, since taken out again, then six at the owner's word with their reviews' open
points settled here), 3825 changes `emit/lower.rs` and empties the shader cache, and 4059's
rules by hash have two programs translated again. (1257 and 1327, merged the same day, are
under "Package versions".)

| Pull request | Head | Merge | What it does | Conflict |
|---|---|---|---|---|
| 5307 | `c816277cf89fc23b2bb3fba33ac99eb438987654` | `ac08d4459` | `tools/queue-report` rejoins log lines Tee-Object broke | none |
| 5011 | `e9cc3bc7d9474d56d74fc6e5eb77c30d1b42617f` | `c3e49322c` | `LARP_INPUT_SCRIPT` keeps the warm manifest | `manifest.rs`, with this fork's five runtime switches: both kept |
| 5003 | `7f94c38ac514c6709154709ec12d1187fdb8b58f` | `a8b5adacd` | `LARP_DSP_REVERB`, `LARP_SUBRENDER_WORKERS` keep the warm manifest | `manifest.rs`, as 5011: all kept (27 names) |
| 4909 | `b99f14e25647630dd7c072c02a97c2bcdd43e27a` | `1d893f950` | The frame line's copy time in nanoseconds, overlapping wide refreshes at their own wall time | none |
| 4927 | `5f32ba377c7abf1cd4766a9961522e5553e78b64` | `d30c73dff` | BVH prebuild hook with nothing bound returns; an empty packed-index buffer is sized empty | none |
| 995 | `598e26599cd8238dc529455108a2a27e47b07dc0` | `610bd12f9` | Ray counting in six replacements only with `LARP_RT_COUNTS` (diag builds) | none |
| 2079 | `bfbbc062e849ccd786bfdd180acfd14a098344b3` | `285a30587` | `LARP_AB` flips perf flags within one run; `tools/ab.py` | docs row beside `LARP_HEAP_COALESCE`: both kept |
| 664 | `33c2cf9eb60e1e4ece715351c4759508d6032dc4` | `cfde0f1cd` | `tools/measure` scripts (`Measure-Scene`, `Invoke-AB`, `Compare-Runs`) | none |
| 3863 | `679812f438ff0a25a680f303b2b041881a2869cc` | `a0b697b70` | `LARP_DEFER_LISTS` (`0` by default, `1`, `auto`): list calls translated on larp's threads | none |
| 5119 | `a7f9d15f04803d9cbea1b2a0acac23e7bc07fe55` | `11989c4e0` | Buffer objects' uploaded copies placed in the layer's card heaps, behind this fork's `LARP_UPLOADED_PLACED`; taken out again the same day in favour of 3662's way (owner: "Keep 3662's") | none |
| 4059 | `e96038563a784c67b5c9c6a8acb60553b6949fac` | `3ab827537` | The screen-space reflections' two ray pre-passes wave-wide on a host of 32-lane waves: no 4x4 squares on car paint and glass. Two programs translated again. The wave-wide form these two take is not shown here (no log says which form a program got) | none |
| 3825 | `c362fe0566c5c8af350789b1de3df218870a22c1` | `0df152a44` | f32 to f16 to nearest even by one rounded `fadd` instead of on the bits; **empties the shader cache** (`lower.rs`) | none |
| 1663 | `d1cff9c47fce57b27ced6912d3cf3eb8cd3137a7` | `cd53dfece` | Indirect dispatches past 131,070 groups (native 4K) run as one native record or up to 17 parts: FinalGather's lighting no longer stale in tiles. At 2560x1440 two parts sufficed already | none |
| 2910 | `9bd4f57548f52e7383368343b74b0e4459988a2d` | `92ec1b3f2` | `LARP_ANISO_16` (off): every anisotropic sampler at 16x | `pipeline/host.rs` (larp's `IS_AMD` kept beside it), `pipeline/samplers.rs` (larp's `GENERATION` kept) |
| 3571 | `929487d886734feccdd5162be83476e0a978804e` | `af80bcb1b` | One maker of a 128 MiB heap at a time a kind; the hold of empty heaps behind this fork's `LARP_PC_HEAP_HOLD` (off), with a cap and a RAM check | `heaps.rs` (larp's `Free`) |
| 3662 | `fc19e4b83f1d7916b95fd87025f0a2cf8b61c1ea` and cuda-cat's `d5ea8f9d50408921d339fe35b8e22c79043a8cba` | `b1f3f412d` | Upload memory made ahead and copies placed: `LARP_UPLOAD_SINGLEFLIGHT`, `LARP_UPLOAD_AHEAD`, `LARP_COPIES_PLACED`, all off | `cardmem.rs`, `heaps.rs`, `perf_flags.rs`, `shadow.rs`, `docs/environment-variables.md`: joined with 3571, 5119 and larp's `Free` |

At the merge of larp's `ee93df2d` (2026-12-11) larp had merged six of these itself, squashed:
5307 (`fd255240`), 5011 (`443a1fa7`), 5003 (`f882d559`), 4909 (`d471e943`), 4927 (`de4ae5b4`) and
5119 (`8e8c8aaf`). Their code is larp's from there on (5119 is taken out again: "Changes of our
own"). 1663 and 995 yielded to larp's own solutions (pull request 716, and the `rt-counts/`
variant), 2910 is ported onto larp's sampler list, and 3571 and 3662 are joined with larp's 4620.

## Package versions

On 2026-12-06 the packages in larp's `Cargo.toml` were raised to their newest releases, at the
owner's word: the `windows`, `windows-core` and `windows-sys` crates from 0.62.2 and 0.61.2 to
0.101.0, and anyhow (1.0.105), clap (4.6.10), blake3 (1.8.9), memchr (2.8.4), zlib-rs (0.6.9)
and opus-pure (0.2.6) by a patch release each; `Cargo.lock` follows. The same was done in the
Darner tree (`62e26cf19` at `before-larp`). larp has the `windows` bump open as its pull request 1257.
On 2026-12-10 that pull request was merged here at the owner's word (its head
`abd50c11176960a8f54ff506677f83ae44a784cb`, not merged in larp then): in `playstation.rs` and
`share.rs` its lines replace ours, which did the same; the workspace drops `windows-core` as it
does (no crate names it); `rust-version` is 1.98; and its fix of PlayStation pads in auto mode
(`gameinput.rs`, read only while XInput lists none) and its `.gitignore` lines came with it.
The same day larp's open pull request 1327 was merged too (head
`8a18e5d355004358c021672a118467364fae1759`): `larp.exe` takes the `LARP_*` variables of a
`.env` file in the folder it is started in, with the new package `dotenvy` 0.15.7 (its newest
release); `.env` is ignored by git, above this fork's block.
On 2026-12-11 `walkdir` was raised from 2.5.1 to 3.1.0 at the owner's word. Version 3 is a
rewrite that opens each entry relative to its parent directory's handle (no longer by path),
with its own `Metadata` and `FileType` types and no limit on open directory handles by
default. The three walks of `larp.exe` (`census.rs`, `shader.rs`, `translate.rs`) call only
`path()`, `file_type().is_file()` and `metadata().len()`, which version 3 keeps, so no code
changed. It now depends on `windows-sys` 0.101 (already in the workspace) instead of
`winapi-util`.

The new `windows` crates need seven lines of larp's code changed, each doing the same as before:

- `crates/larp-hle/src/modules/gameinput/playstation.rs`: a `BOOLEAN` is a `u8`, no longer a
  `bool`. The four `HidD_*` results are compared with 0.
- `crates/larp-hle/src/settings/share.rs`: `HRESULT::from_win32(code)` is gone;
  `WIN32_ERROR(code).to_hresult()` makes the same value.
- `crates/larp-hle/src/modules/dstorage.rs` (since the merge of larp's `447b9cb1`,
  2026-12-08): `IncursSeekPenalty` of `DEVICE_SEEK_PENALTY_DESCRIPTOR` is a `BOOLEAN`, so a
  `u8` here; larp's new code hands it on as a `bool` and did not compile. It is compared
  with 0.
- `crates/larp-loader/src/console_insn/insertq_thunk.rs` (since the merge of larp's
  `fc8f8a8a`, 2026-12-10): `RtlAddFunctionTable` returns a `BOOLEAN`; larp's new code reads it
  as a `bool` and did not compile. It is compared with 0. At the merge of larp's `712074ef`
  larp moved the call into a method of the thunk pages' own type; the comparison is made there.

Left where they were:

- `tracy-client` 0.19.0 and `tracy-client-sys` 0.30.1 (0.19.1 and 0.31.0 exist): larp pins both
  exactly (`=`), as a profiler's client is pinned to its viewer's protocol; the `tracy` feature
  is off in every build made here.
- `generator` 0.8.11 (0.8.13 exists): the newer one needs Rust 1.95, and the workspace said
  1.88 (`rust-version`), which cargo keeps to. Since pull request 1257 it says 1.98, so it can
  be raised; not done yet.
- The lock file of the separate `tools/audio-tests` workspace (one package there is a patch
  release behind): that workspace refuses to build on Windows, so a change to it cannot be
  checked on this PC.

`Cargo.toml` and `Cargo.lock` now differ from larp's: when larp changes them, the merge is
settled by taking larp's lines and raising the versions again.

## Clippy

larp does not run clippy. Since 2026-12-06 (owner's word) both
`cargo clippy --workspace --all-targets --locked -- -D warnings` and the same with
`--all-features` pass here; the clean-up touched 54 of larp's files and is meant to change no
behaviour. What a merge of larp needs to know:

- **A conflict in one of those files is settled by taking larp's lines and running both clippy
  commands again.** A new finding in larp's code gets the smallest change, or an
  `#[allow(...)]` at the item where the fix would change larp's design. What each merge did is
  in its commit message.
- Most of the changes are one-line rewrites: `is_multiple_of` for `x % n == 0`, casts, borrows
  and returns that did nothing, `sort_by_key` with `Reverse`, `checked_div`, an `entry` in
  `larp-gpu` `texevents.rs`, transmutes given their types (`apps/larp` `host_name.rs`; in
  `header.rs` through an alias `Proc` beside larp's `Get` and `GetHost`).
- Nested `if`s stay as larp wrote them, under
  `#[expect(clippy::collapsible_if, reason = "...")]` at their functions: `expect` makes clippy
  say when larp has joined one itself, and the attribute then goes.
- Two `allow`s keep larp's code because clippy's fix was wrong: `count` in `larp-gpu` `rt.rs`
  (`needless_return`: the `return` is needed with `diagnostics`, and the lint fires only
  without it) and `ask_generator` in `larp-gpu` `dlssfg.rs` (its `match` turns a number outside
  1 to 4 into 0, which `unwrap_or_default` would let through).
- The other `allow`s stand where a fix would change larp's design: functions of eight or more
  arguments, the pointer-reading exported functions of `dlss.rs`, test modules that are not last
  in their file, `drop` of a guard that is one only with `tracy`, large `Err` types,
  `Rc<Arc<_>>`, `Vec<Box<_>>`, an enum variant named after its enum, a negated float comparison
  that must also catch NaN, a transmute in a macro, a field kept for its drop, `erasing_op` in
  the test `patch_rewrites_load_within_reach` (`larp-loader` `tls.rs`) and `if_same_then_else`
  in `side` (`larp-gpu` `barriers.rs`).

## Held back, with the condition that brings each in

| Piece | Why held | Where it stands, where to start | Brought in when |
|---|---|---|---|
| The title's `VirtualProtect` through the write watch (`f173adadc`) | The same class of fault exists in larp, but ours was never seen to act, adds a lock on every call, and needs a new kernel32 export in `larp-hle` | `crates/darner-gpu/src/watch.rs` `title_memory_protecting` and `crates/darner-hle/src/modules/xmem.rs` at `before-larp` | A diag run with a temporary count (not committed) shows a protection change over a guarded block |
| The phone camera's photo (`f173adadc`) | larp's copy-back is another design (`copyback/buffers.rs`); ours does not apply, it would be new work. larp's issue 1120 reports black gallery photos | `crates/darner-gpu/src/resource.rs` `linear_target_kind` and `texback.rs` at `before-larp` | The owner takes a photo on larp and it is black, and asks for it |
| The first tree's fixes that never reached Darner (2, 6, 8, 11, 12, 14 to 17) | Not checked against larp's code | The table in `docs/carried-over.md` at `before-larp`. The first step is the pass below | A later pass, one at a time |
| The first translate pass: `larp translate --validate --list` over the whole archive | It lists what larp's translator refuses, which is what the fixes of the row above are set against. Step 5 of the move runs the command anyway | The pass was run on 2026-12-06 (the lists are in `assets\larp-step5\`, never committed). Nothing is refused by the translator's front: 26,148 of 26,148 translate. Left over: 195 programs whose resources are not tracked ("an address in an SGPR that is no root parameter"), 7 compute programs not emitted (5 "a descriptor read only as data", 2 "a wave sum of 16-bit floats where not every lane runs"), and 152 that the validator refuses. Next: set each of those against the fix that handled it in the first tree | The owner asks for the pass over the old fixes |
| Darner's own pieces that larp lacks: the frame recorder and `replay`, `DARNER_EXACT64`, the out-of-bounds LDS handling, the water and ambient light without rays, `bench.ps1` and the play launcher | The owner, 2026-12-06: ours now, Darner's later. Not checked against larp's code | The Darner tree at `before-larp` | The owner asks for the pass |
| A measuring script for larp, `bench.ps1`'s counterpart | Without it every comparison is played and summarised by hand, and two measurements are comparable only by luck | larp reads `LARP_INPUT_SCRIPT=<file>` (timed pad presses, `crates/larp-hle/src/modules/gameinput/script.rs`). Wanted: one script that starts `larp.exe` with an input script into the world (not through the release's launcher, which removes every `LARP_*`), discards a warm-up start, runs two minutes, and summarises the frame lines of the log with one written method (median, 1 % low, card memory). The old one is `scripts\bench.ps1` at `before-larp`. If larp merges its pull request 664 (`tools/measure`), use that instead. Since the merge of 2026-12-07 the tree has half of it: `tools/measure/analyze.py` (larp's 1645), which reads what 664's `Measure-Scene.ps1` and PresentMon write and reports on one run; the scripts that make the run are not in larp yet | An input script that reaches the world exists |
| Open case of piece 2: a size query's channel that the texture kind lacks (the height of a 1D texture), asked past the last level | Piece 2 leaves it reading 1; the console's value there is not known, so a test can only pin what the code does | `lower.rs`, operation 72, the `present` table. Start: find a title program that asks it (the `--list` output), then read what the console compiler's code does with the result | Piece 2 is in |
| Open case of piece 3: the title rewrites a constant buffer's memory after its view was made | If piece 3 bound a copy made when the view is made, the copy would go stale and shaders would read old constants, with no message. Our Darner fix relied on `shadow::exact`, which larp does not have | Only matters if piece 3's gate opens. Its design must say how the bytes stay current (larp's `table_constants` fills at submission, which has no such fault) and come with a test | Piece 3's gate opens |
| A second size query that can pass the last level: `lower.rs:13149` | The same class of fault as piece 2: a filtered sample done as texel reads asks `getDimensions` at a rounded level of detail with no clamp to the view's levels | Not from our tree. The right answer is a clamp to the last level, not zeros. Read on 2026-12-06: it is the gather at a named level on a 2D image (`image_gather4_l`, also with an offset), which larp does as four texel reads at that level (the title's depth pyramid is read this way). The level is the title's own, rounded, with no clamp; past the last level the host reads zeros where the console would read the last level's texels. Whether any program asks such a level cannot be told from the translator. Any fix changes the translator | A program is found that asks a level past the last, and the owner asks for it |

## Left at the tag `before-larp`

Not a good addition to larp, or larp has it:

- No counterpart in larp: `DARNER_AMBIENT_REFLECT`, `DARNER_TEXTURE_STORE` (measured, kept off;
  larp has its kept-mips store and DirectStorage cache), `DARNER_CARD_ROOM_FOR_TARGETS_*`,
  `DARNER_MEMDIFF`, `DARNER_DRAW_STATS`, `DARNER_TEXTURE_MISS`, the launcher defaults.
- Unproven switches that would empty every cache: `DARNER_D16_BITS`, `DARNER_TYPED_STORE_BASE`.
- larp has it or has it open: `DARNER_INT_NATIVE` (larp's open pull request 758 does more), the
  `windows` crates at 0.101 (1257), a measuring script (664), PIX (`LARP_PIX`), frame capture
  (`LARP_CAPTURE`), stall notes (`LARP_STALL_S`, `LARP_STACKS`), CI.
- The clippy fixes of `2603806f0`: nine of their eleven files do not exist in larp, and larp
  does not run clippy.
- Tooling and docs of the Darner time: the three Rust skills (the `beautiful-rust` plugin
  supplies the same), `skills-lock.json`, `SWITCHES.md` (made again with the first switch of
  ours), `docs/switch-values.md`, `docs/upstream-cnf-comparison.md`, `docs/replay.md`,
  `docs/dlss.md`, `docs/asset-policy.md`, the xtask deletion (larp has no xtask).
- What went away with Darner because larp has none of it: the light estimates without rays,
  software ray tracing and any switch that turns ray tracing off, the frame recorder, the
  pipeline library with `warm` and `preload`, `darner play` and its settings, `darner.toml`,
  the F1 and F3 panels (larp: F10 the menu, F9 the panel).

On 2026-12-11 larp's `main` at `2447376c3800e553599b5b6ec4f2ad8c5fa2e3d9` (26 commits past `ee93df2d`) was merged on
top, joining the two merges of that day made on two PCs. The merge of `ee93df2d` stands as made (filtered, 5119 out, 1663
yielded); the other PC's merge of `2447376c` (`4b3308499`: unfiltered, 5119 in, 1663 kept) is in the history only and none
of its resolutions is in the tree. The 26 commits merged without conflict and nothing of them is filtered: `3adbf3907`
(the data folder's default on Unix) and `7aca5240e` (the translator's tests link off Windows) are small and do nothing
here. Clippy in them: `bcpack.rs` (two doc comments), `shadow.rs` (a `vec!` in a test), `runtime.rs` (a mask) and an
allow on `pipeline/make.rs`' `run_budgeted_wait`.
