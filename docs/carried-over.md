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
| `crates/larp-shader/src/emit/buffer_tests.rs` | The harness can run with further views in its heap (`MoreViews`, `run_cases_more`), and three of its helpers are visible to `image_tests` | yes |
| `crates/larp-shader/src/emit/image_tests.rs` | New, ours: the tests | no: listed in `crate::aux_sources`, which no key holds |
| `crates/larp-shader/src/lib.rs` | `image_tests.rs` added to `aux_sources` (since the merge of larp's `6e833784`) | yes, once |
| `crates/larp-shader/src/emit/by_hash.rs` | The test of `aux_sources`' length counts it (6, not 5) | yes, once |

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
| `apps/larp/src/startup_report.rs`, `main.rs` | `larp startup-report` without `--log` takes the newest `*.log` of the `logs` folders it looks in, not only `play.log`: larp's launchers write `larp-<profile>-<time>.log` and nothing writes `play.log` (review of 2026-12-09, after the merge of `6e833784`). A fix, no switch | no |
| `apps/larp/src/ziplogs.rs` | `zip-logs` takes the newest 12 text files of each logs folder, not all of them, and at most the last 32 MiB of any text file (a UTF-16 one keeps its byte order mark): the launchers keep a log of every run and now zip them all after a crash, which read gigabytes and could pass a zip's 4 GiB. The pipelines folder for the pipeline notes is worked out as a run does (`larp_core::config::pipelines_override`: the variable's quotes stripped, then `pipeline_cache_dir` of the settings file). Same review. A fix, no switch | no |
| `apps/larp/src/hooks.rs`, `crates/larp-gpu/src/fence.rs`, `crates/larp-hle/src/lib.rs` | larp's detour of the title's fence wait (`LARP_OPT_FENCE_WAIT`) settles the submissions in the air before it blocks, as `SetEventOnCompletion` with a null event does (`fence::settle_before_wait`). Same review. Not done: the detour still ignores the title's `mode` argument, whose values are not known here. Not played | no |
| `crates/larp-game/src/settings.rs`, `crates/larp-hle/src/settings.rs` | The menu names the title's quality levels 4 and 5, which it does not offer, "custom" and "special" (the title's enum table 0x146D70D18), where it showed a bare number: "Default (Game): 4" for volumetrics quality, which the title holds at Custom (owner's report, 2026-12-09). The names are shown only, never set or read from the file. A fix, no switch. Not played | no |
| `crates/larp-gpu/src/record_stats.rs` | The copy-queue window line's `budget_bytes` is the budget larp keeps to (`Figures::budget`), not the system's own. Same review | no |

## Package versions

On 2026-12-06 the packages in larp's `Cargo.toml` were raised to their newest releases, at the
owner's word: the `windows`, `windows-core` and `windows-sys` crates from 0.62.2 and 0.61.2 to
0.101.0, and anyhow (1.0.105), clap (4.6.10), blake3 (1.8.9), memchr (2.8.4), zlib-rs (0.6.9)
and opus-pure (0.2.6) by a patch release each; `Cargo.lock` follows. The same was done in the
Darner tree (`62e26cf19` at `before-larp`). larp has the `windows` bump open as its pull request 1257.

The new `windows` crates need seven lines of larp's code changed, each doing the same as before:

- `crates/larp-hle/src/modules/gameinput/playstation.rs`: a `BOOLEAN` is a `u8`, no longer a
  `bool`. The four `HidD_*` results are compared with 0.
- `crates/larp-hle/src/settings/share.rs`: `HRESULT::from_win32(code)` is gone;
  `WIN32_ERROR(code).to_hresult()` makes the same value.
- `crates/larp-hle/src/modules/dstorage.rs` (since the merge of larp's `447b9cb1`,
  2026-12-08): `IncursSeekPenalty` of `DEVICE_SEEK_PENALTY_DESCRIPTOR` is a `BOOLEAN`, so a
  `u8` here; larp's new code hands it on as a `bool` and did not compile. It is compared
  with 0.

Left where they were:

- `tracy-client` 0.19.0 and `tracy-client-sys` 0.30.1 (0.19.1 and 0.31.0 exist): larp pins both
  exactly (`=`), as a profiler's client is pinned to its viewer's protocol; the `tracy` feature
  is off in every build made here.
- `generator` 0.8.11 (0.8.13 exists): the newer one needs Rust 1.95, and the workspace says
  1.88 (`rust-version`), which cargo keeps to.
- The lock file of the separate `tools/audio-tests` workspace (one package there is a patch
  release behind): that workspace refuses to build on Windows, so a change to it cannot be
  checked on this PC.

`Cargo.toml` and `Cargo.lock` now differ from larp's: when larp changes them, the merge is
settled by taking larp's lines and raising the versions again.

## Clippy

On 2026-12-06, at the owner's word, the 108 warnings that
`cargo clippy --workspace --all-targets` gave in larp's own code (with and without
`--all-features`; larp does not run clippy) were dealt with, in 54 of larp's files. Both
commands now pass with `-- -D warnings`. Nothing is meant to behave differently.

- 37 were rewritten by clippy itself (`cargo clippy --fix`): `x % n == 0` written as
  `is_multiple_of` (11), and casts, borrows, returns and the like that did nothing.
- 20 nested `if`s that clippy had joined are larp's own lines again since 2026-12-07, under
  `#[allow(clippy::collapsible_if)]` at their 18 functions: the joined form left the bodies
  indented as before and the brace on the condition's line, 20 places a merge of larp could
  conflict in for nothing.
- One of clippy's own rewrites changed what the code does and is taken back (2026-12-07,
  found in a review): the `return` it removed from `count` in `larp-gpu` `rt.rs` is needed in
  builds with `diagnostics`, where a program of the table would otherwise be counted among
  the declared ones too. It stands under `#[allow(clippy::needless_return)]`.
- 19 were rewritten by hand, each to the same effect: six `sort_by` with the operands swapped
  into `sort_by_key` with `Reverse`; four hexadecimal literals regrouped; two divisions guarded
  by a test for 0 into `checked_div`; a map looked up and then inserted into, into its entry
  (`larp-gpu` `texevents.rs`; clippy's own two fixes collided there); two transmutes given
  their types (`apps/larp` `host_name.rs`); an `if` with two equal arms joined
  (`gameinput/mouse.rs`); and five single lines. A twentieth, `ask_generator` in `larp-gpu`
  `dlssfg.rs`, is larp's `match` again since 2026-12-07 under an `#[allow(...)]`:
  `unwrap_or_default` let a number outside 1 to 4 through, which the `match` turns into 0.
- 31 are left as the code was, under an `#[allow(...)]` at the item, because the fix would
  change larp's design and not only a line: functions of eight to ten arguments (11), the
  five places in four exported `dlss.rs` functions that read through a pointer argument, test
  modules that are not last in their file (3), `drop` of a value that is a guard only with
  the `tracy` feature (3), a large `Err` type (2), `Rc<Arc<_>>` (2), `Vec<Box<_>>`, an enum
  variant named after its enum, a negated float comparison that also has to catch a value
  that is no number, a transmute inside a macro whose target type differs at each use, and a
  struct field kept only for what dropping it does.

Six of the files are among the sources the shader cache's key holds (the translator's
`emit/lower.rs`, `made.rs`, `mod.rs`, `shader.rs` and `sites.rs`, and `larp-gpu`'s
`shader_cache.rs`), so the shader cache is emptied. Every later merge of larp can conflict in these 54 files; a conflict is settled
by taking larp's lines and running clippy again.

The merge of larp's `main` on 2026-12-07 was settled that way. Three conflicts (`apps/larp`
`host_name.rs`, `larp-gpu` `finals.rs` and `host.rs`) took larp's lines. larp had renamed the
struct field to `_renamed` itself, so its allow is gone. Six new findings in larp's new code
were then settled: `can_coalesce_span` (nine arguments, `heapfeed.rs`) and a test module that is
not last in `gameinput.rs` under an allow; `or_default()` in `draw.rs`; `runs` for `&runs[..]`
in `host.rs`; byte strings for three slices of byte characters in tests (`gameinput.rs`,
`settings/menu.rs`); and the PlayStation reader's `pads()` (`gameinput/playstation.rs`), which
larp's own change to `pads_into` left used only by an ignored pad test, compiled only for
tests together with its re-export. None of these files is in the shader cache's key.

The second merge of that day (`54c5a3de`) had three conflicts. In `apps/larp` `ziplogs.rs` larp
rewrote the block our clippy line was in; larp's lines were taken and its nested `if` joined
again. In
`gameinput/playstation.rs` larp moved `pads()` into the pad tests itself, so our `cfg(test)`
fix gave way to larp's. In `Cargo.toml` larp's new `mimalloc` (0.1.52, the newest, as is its
`libmimalloc-sys` 0.1.49) was added beside our raised `opus-pure`. One new clippy finding in
larp's new code was settled: a `return` that did nothing in the test helper `alone`
(`larp-gpu` `host.rs`).

The third merge of that day (`58079994`, two commits of larp's in `larp-gpu` only) had no
conflict.

The fourth merge of that day (`7c24b49b`, 11 commits of larp's) had no conflict either. Ten of
its 22 files are among the 54 of the clean-up; larp's changes and ours lay in different lines of
each. Both clippy commands gave no new finding.

After the merge commit `543890bae` one new finding in larp's new code was settled: the test
`patch_rewrites_load_within_reach` (`larp-loader` `tls.rs`) writes the first thunk's address
as `thunks + 0 * THUNK_SIZE`, which clippy refuses as always zero. larp's line stays, under
`#[allow(clippy::erasing_op)]` at the test. The file is not in the shader cache's key.

After the merge commit `9ceba31d5` one new finding in larp's new code was settled (found in a
review, 2026-12-07): `side` in `larp-gpu` `barriers.rs` has an `if` whose first two arms both
give `SYNC_ALL`, which clippy refuses as identical blocks. larp's lines stay, under
`#[allow(clippy::if_same_then_else)]` at the function. In the same change the
`collapsible_if` allows became `#[expect(clippy::collapsible_if, reason = "...")]`, so that
clippy says when larp has joined an `if` itself and ours can go: it said so at once for
`sanitize_text` in `apps/larp` `ziplogs.rs`, which larp had rewritten, and the attribute
there is removed (17 functions carry one now). The allow at `count` in `rt.rs` stays an
allow, with its reason at the line: its lint fires only without `diagnostics`. None of
these files is in the shader cache's key.

The merge of 2026-12-08 (`cb5d7f63`, 11 commits of larp's) had one conflict: in `larp-gpu`
`copyback/readbacks.rs` larp rewrote `closing` and `check`, where two of our `is_multiple_of`
lines were; larp's lines were taken. Three new findings in larp's new code were then settled:
`seq % 2 != 0` written as `!seq.is_multiple_of(2)` in `compare_seqlocked` (the same file); a
`let` that was only returned in the test helper `test_readback` (`readbacks/tests.rs`); and a
`clone()` of a `Copy` hash in `apps/larp` `run.rs`. None of these files is in the shader
cache's key; larp's own taking back of `LARP_HOST_FLOAT` in that merge changed the translator
and empties the cache.

The second merge of 2026-12-08 (`06c7b857`, 30 commits of larp's) had two conflicts, both
where an attribute or a line of ours stood in code larp rewrote, and larp's lines were taken:
in `apps/larp` `mods.rs` larp put `load_folders` in front of `load_mods`, which keeps its
nested ifs and its `#[expect(clippy::collapsible_if)]`; in `larp-hle` `gameinput/mouse.rs`
larp replaced the closure `bound_trigger` in `mnk_pad`, whose two branches we had joined, by
the function `trigger_for_seat`. One new finding was then settled, in that function: its two
branches that both give 1.0 are joined with `||`, as in the closure before. Neither file is
in the shader cache's key, and the merge changed no translator file.

The same merge brought larp's test `sources_holds_every_source_but_the_data_entries_once`
(`larp-shader` `tests/sources.rs`, larp's `dc8fb7bd8`), which wants every file under `src/` in
`larp_shader::sources`. Our `emit/image_tests.rs` is left out of that list on purpose (editing
a test of ours must not empty the shader cache), so the test failed. It now knows this fork's
test files by name (`FORK_TESTS`) and checks that they stay unlisted. The test file is not in
the shader cache's key.

The merge of larp's `6e833784` (2026-12-09, 79 commits of larp's) took that back: larp now
splits the crate's files into three lists, `sources` (every translation's key),
`scoped_sources` (the key of the programs that reach them) and `aux_sources` (no key: files the
translation never runs, its tests among them), and its new test `tests/sources_completeness.rs`
wants every file in one of them. `FORK_TESTS` yields to larp's list: `emit/image_tests.rs` is in
`aux_sources` (`lib.rs`), the count in larp's test of that list (`by_hash.rs`) is 6, and
`tests/sources.rs` names it in `AUX`. Editing it still does not empty the shader cache. The same
merge moved `commit_check` from `emit/sites.rs` to `emit/sites/plan.rs` with the `contains` of
our clippy change already in it (conflict taken as larp's), and added larp's `is_log_text` and
pipeline notes beside `add_logs` in `apps/larp/src/ziplogs.rs` (conflict: both kept, our
`#[expect]` stays on `add_logs`). It gave three new clippy findings, all in larp's new
`apps/larp/src/header.rs` (`missing_transmute_annotations`, the Wine lookups): an alias `Proc`
for what `GetProcAddress` gives, beside larp's `Get` and `GetHost`, names the transmutes' source
type. The file is not in the shader cache's key.

The merge of larp's `447b9cb1` (2026-12-08, 3 commits of larp's) had no conflict and gave no
new clippy finding. One line of larp's new code did not compile against our `windows` crates
and is changed ("Package versions" above, `dstorage.rs`).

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
