# What is carried over onto Darner, and what is not

This repo's tree before the re-base is at the `before-darner` tag; Darner is at `75441c1b5`.
The rule: no second solution. Where Darner has a counterpart for something of ours, ours is not
ported beside it; what ours handles that Darner's does not goes into Darner's own code, under
Darner's names.

The verdicts below come from reading both trees on 2026-12-05. Nothing was built or run for them.
"Checked" means I read the place in Darner myself after the first reading; the rest is one
reading and is to be confirmed at the code when the change is made.

## Fixes of ours that Darner lacks

"Darner's bug" is yes where Darner's own behaviour is wrong, so the fix is worth sending
upstream; no where ours is an improvement only. Ordered by how likely it is to be seen in play.

| # | Fix | Our commit | Where it goes in Darner | Without it | Darner's bug |
|---|---|---|---|---|---|
| 1 | An image descriptor tells a null view from a bound one | 1413c9252 | `darner-shader` `emit/descriptor_data.rs`, image arm | A bound texture 1, 5, 9... texels wide reads as no texture; a null view reads as 65,536 wide | yes |
| 2 | Typed buffer stores of 1 to 3 channels, at an offset, and `_d16_hi` | 1413c9252, 2d63748ff | `darner-shader` `emit/lower.rs`, buffer store arm | Such programs are refused and their draws and dispatches dropped | yes |
| 3 | Reflections on eyes and window panes held to a multiple of the light around | 059c037df | `darner-gpu` `ambient.rs` `role()`, and a pass behind the two temporal resolves | Without ray tracing, eyes and glass show the open sky indoors (Darner's own way, `DARNER_AMBIENT_SPECULAR`, is off unless set) | yes |
| 4 | The phone camera's photo is copied back into title memory | 2bb5d34ab, 903b6b616 | `darner-gpu` `texback.rs` `kinds()` and `wanted()` | Gallery photos are saved black (not seen in play yet) | yes |
| 5 | A constant buffer view not on 256 bytes, in heap and table slots | 666217794 | `darner-gpu` `descriptor/host.rs` `make_twinned` | Shaders read zeros. `DARNER_CBV_ALIGN=1` in the launcher aligns the title's pool, so only the cases left are hit | yes |
| 6 | A killed lane goes on with its live quad (`s_wqm`): glass sparkle | e982674b7 | `darner-shader` `structure.rs`, where `scc_lane` is set | The lane leaves alone while its quad goes on. Partly hidden there by the guarded quad read and the NaN clamp | yes |
| 7 | The title's `VirtualProtect` goes through the write watch (checked) | 341027317, 2d63748ff, cf7882cdf | `darner-hle` `modules/xmem.rs` `title_virtual_protect`, with a counterpart in `darner-gpu` `watch.rs` | A protection change reopens a guarded block unseen: the block stays clean in the books and the card reads old data | yes |
| 8 | The prelude upload check counts only writes of lists already submitted | 3df37b5ea | `darner-gpu` `texture.rs` `PreludeUpload::finish_refresh` | A list that uploads a texture and then copies part into it loses its upload. Order of calls not confirmed | yes, if confirmed |
| 9 | A size query past the last level reads 0 | 5ddac485d | `darner-shader` `emit/lower.rs`, image op 72 | Undefined on the host, 0 on the console | yes |
| 10 | The water's tiled light kept, without the dark blocks (`WATER_ALL_WRITE`) | a30d56861 | beside `darner-shader` `emit/water_tile_append.rs` | Darner leaves both programs out (`water_light_left_out`): no blocks, but no depth light either | no |
| 11 | A copy done on the card at its place puts the buffers back in the common state | 40f904bfc | `darner-gpu` `host/place.rs` `place_copy`, `place_source` | Buffers stay in COPY_DEST or COPY_SOURCE. Mostly harmless on NVIDIA | yes, low |
| 12 | An atomic add of a negated value is a compare-exchange loop too | 1413c9252 | `darner-shader` `emit/lower.rs`, LDS atomic arm | NVIDIA refuses the pipeline; its dispatch is dropped. Whether the title has such a program is not known | yes, latent |
| 13 | `rdpru` patched to `rdtsc; nop` at its first fault | eabb04333, 2d63748ff | `darner-loader` `console_insn.rs` `emulate` | Speed only, and only on a CPU without `rdpru`; this PC's has it | no |
| 14 | Stub room taken only once the jump is stored; at most 32 `clzero` regions | cf7882cdf, 3df37b5ea | `darner-loader` `console_insn.rs` `put_stub`, `patch_clzero`, `near()` | A patch that loses a race leaks its stub room | no |
| 15 | A skipped region that holds only a mask OR is dropped | fb076ed65 | `darner-shader` `ir.rs` `without_skips` | The skip is kept: slower, not wrong | no |
| 16 | `v_mad`/`v_mac_legacy` fused with flushed sources; `v_cvt_{u,i}16_f16` tests NaN by its bits | fb076ed65 | `darner-shader` `emit/lower.rs` | Rounding differs slightly | no |
| 17 | The DXIL validator: newest SDK by number, an empty value ignored | 09fde4f71 | `darner-shader` `emit/validator.rs` `default_path` | An empty `DARNER_DXIL` is not ignored | no |

Two corrections to what was said before this reading:

- **`v_cmpx` is not a bug in Darner** (checked). Its decoder keeps the destination field, but
  `ir.rs` and every later stage treat a compare into EXEC as writing nothing else. Nothing to
  port, nothing to send.
- `VICTORY_MASKED_PATCH` has nothing to do with `rdpru`: it is a card-copy page patch, off here.

Status, 2026-12-05:

- Fixes 1 and 9 are in (d27344523). Each was read in Darner's code first: it had neither.
- Fixes 4, 5 and 7 are in (f173adadc), each inside Darner's own mechanism: the photo's kind in
  its copy-back list, a copy of its own bytes for a constant view off 256 bytes, and its
  `VirtualProtect` handler through the write watch. In the bench runs none of the three was seen
  to act on the picture (no photo taken, no protection change over guarded memory).
- Fix 6 (the live quad) is not ported: the owner has not seen glass sparkle on Darner.
- Fix 2 is not needed for this title: a pass over every shader of its archive (below) finds none
  refused for a partial typed buffer store. It stays a fault of Darner's for other titles.
- Fix 3 has a counterpart in Darner after all, from the other end: `DARNER_AMBIENT_SPECULAR`
  (with `_BOUND` and `_FILL`) works at the miss program, before the resolves, and the launcher
  leaves it off because its stand-in reflections "took garbage colours". The owner asked for the
  old cap all the same, for the resolves folded exactly (next section). It is in as
  `DARNER_AMBIENT_REFLECT=<multiple>`, off unless set: a role of its own in `darner-gpu`
  `ambient.rs` (`Role::Reflect`, the pass `cap_reflections`), found by `draw.rs` at the two
  places the resolves write, after direct and indirect dispatches. The owner's look,
  2026-12-05, same scene, this PC: with `DARNER_EXACT64=1` alone glasses and screens are washed
  out (as Darner's notes say of the Alpha resolve folded); with `DARNER_AMBIENT_REFLECT=1`
  beside it they look normal. Not a fault of Darner's code as it stands (it leaves that resolve
  out); it is what lets all 20 programs be folded without ray tracing.

## What each translator refuses of the title's shaders

`darner shaders` and the old tree's `victory shaders`, each over the whole archive (25,985
containers), on this PC (32-lane waves), 2026-12-05:

| Tree | Translated | No program in the container | Real programs refused |
|---|---|---|---|
| The old tree (`before-darner`) | 25,790 | 195 | 0 |
| Darner, no switch set | 25,772 | 195 | 18 |
| Darner, `DARNER_EXACT64=1` | 25,789 | 195 | 1 |

- Darner's 18: seventeen console wave64 compute programs with "no wave32 lowering", all of them
  on its list of 20 reflection and screen-probe programs that get no wave-wide, folded or
  approximate form (`WIDE_SKIP_DEFAULT` in `darner-shader` `emit/lower/analysis.rs`: in the
  wave-wide form they wrote garbage colour into glossy surfaces), and one refused for "a lane
  mask holding lanes elsewhere read as data" (`dbdbf36298727135`, not looked at). Their
  dispatches are dropped. The launcher folds two of them exactly without ray tracing and all
  with it (`DARNER_EXACT64` in `apps/darner/src/play.rs`); it leaves `34992f2b65a789a5`
  (`CS_TemporalResolve1_Alpha`) out without ray tracing because, folded, "it washed out the
  phone's screen and glass".
- The old tree ran all of them, in the wave-wide forms Darner turned away from.
- With `DARNER_EXACT64=1` (every one folded exactly) two bench runs had medians of 32.4 and
  32.9 ms a frame (the baseline's three: 31.8, 38.2 and 32.7), with no program dropped in play.
  In the band of 4,500 to 7,000 draws they had about 54 ms against the baseline's 43 to 45, on
  three frame lines a run: not enough to call a cost.

## Fixes of ours that Darner has

Read in Darner's code: the decode of an emulated instruction from bytes read once; the pipeline
put off for want of memory waking its waiters and being retried; the replay dropping the
not-resident heap flag; beaches shaded black (a mesh record runs as (n,1,1)); the ocean's height
map; the interface below 4K (another way: `native_1440p.rs`); atomic subtraction as a loop on
any card; the BC7 dictionary and rotation; the pipeline cache's rename race; the gray stand-ins
and read-back box. Three it has behind a switch that is off: early depth for glass
(`DARNER_EARLY_DEPTH`, which its launcher sets), the green probe specks
(`DARNER_AMBIENT_CHROMA_SCRUB`), the SSE4a patch (`DARNER_PATCH_SSE4A`, off on purpose).

Taken as present from where they came from (foxhound and VIctory-NVIDIA), not read one by one:
the memory, DLSS and keep-awake fixes of 1f6358fca, b48e98b39, eabb04333, 341027317, fdf10682c,
fa2066810, 40561f85f, 69f51443e, 967affeaf and 302d8e512.

## Not decided yet

About eleven fixes could not be placed by reading: the rest of 5ddac485d (a queue used after it
was freed, the compare's wrap, half views for face mouths, the texture retry, integer typed
views, target format variants), painted textures, the flip requeue, integer null views,
`plane_before_draw`, and the texture pass's order (fbf03aa5e). The wave64-on-32 forms cannot be
compared by reading at all: Darner has its own machinery, and the baseline runs decide.

## Package versions

On 2026-12-05 the packages in Darner's `Cargo.toml` were raised to the newest releases: the
`windows`, `windows-core` and `windows-sys` crates from 0.62.2 and 0.61.2 to 0.101.0, and
anyhow, clap, toml, blake3, zlib-rs and opus-pure by a patch release each. Not a bug of
Darner's; nothing to send. The new `windows` crates need these changes in Darner's code, which
do the same as before:

- `darner-gpu` `host/awake.rs` and `replay/gpu.rs`: `HRESULT::from_win32(code)` is gone;
  `WIN32_ERROR(code).to_hresult()` makes the same value.
- `darner-gpu` `pipeline/library.rs`: `HSTRING` no longer has `to_string`; `to_string_lossy`
  is the same conversion.
- `darner-hle` `modules/gameinput/{generic,playstation,stadia}.rs` and `modules/xasync.rs`: a
  `BOOLEAN` is a `u8`, no longer a `bool`. The `HidD_*` results and `IsRange` are compared
  with 0, and the wait callback takes a `u8`.

These lines, and the version lines in `Cargo.toml` and `Cargo.lock`, differ from Darner's until
Darner raises its own versions: expect conflicts there at a merge of `darner/main`.

At the merge of Darner's `main` at `ded06d9aa` (2026-12-06) the one conflict from this was the
version lines in `Cargo.toml`. Darner's code added since the first merge (11,833 lines) compiles
against the raised crates unchanged. After each later merge, `cargo check -p darner --features
diagnostics` shows whether that still holds.

## The merge of 2026-12-06

These are faults of Darner's own tree at `ded06d9aa`, for upstream. All but the first are
fixed here, so these lines differ from Darner's until Darner fixes them: expect small conflicts
there at a merge of `darner/main`.

- **`cargo xtask policy` fails on Darner's own tree**: `crates/darner-gpu/d3d12ma/D3D12MemAlloc.cpp`
  and `shim.cpp` have a file type that is not on the allowlist (and `D3D12MemAlloc.h` too, on
  Darner's list, which has no `h`). Seen while the check still existed here; this fork deleted
  the `xtask` crate the same day (owner's decision, `docs/asset-policy.md`). Darner's bug: yes.
- **Both clippy commands with `-D warnings` failed on Darner's code: 25 findings in eleven
  files**, eight of them the compiler's own warnings in every build. Fixed here, each with the
  smallest change that does the same as before (Darner's bug: yes, all):
  - nine needless `&` at calls of `compute_queue::to_queue`: `darner-gpu` `alias_rt.rs`,
    `host.rs`, `tiles.rs`, `host/upq.rs` and five in `pagebuf.rs`;
  - seven function items cast straight to an integer, now by way of `*const ()`: `darner-gpu`
    `memhook.rs`;
  - two nested `if`s made one: `darner-loader` `subthreads/relocate.rs` (the bodies keep their
    old indentation, so that only those lines differ);
  - two `%` tests written as `is_multiple_of`: `darner-hle` `pager.rs`;
  - `texgive::freed` is `pub(super)`, not `pub(crate)`: its argument type `Slice` is private
    to `xmem`, and `xmem` is its only caller (`darner-hle` `modules/xmem/texgive.rs`).
  Four are silenced with an `#[allow]` at the item and a comment, because a real fix would
  move or reshape Darner's code: the eight arguments of `Own::record` (`darner-gpu`
  `host/send.rs`), the items after the test module in `darner-gpu` `texdiscard.rs` and in
  `texgive.rs`, and one `fold` in `texgive.rs` `give_up` that clippy wants as `.all()`. That
  last one must stay a `fold`: `.all()` stops at the first refusal, and `reset` has to run on
  every view.
- **A debug build with `diagnostics` could not start**: "thread 'main' has overflowed its
  stack" at every start of `target\debug\darner.exe`, so 12 tests failed in the diagnostics
  run of the suite (all of `apps/darner` `tests/cache_paths.rs`, `census.rs` and
  `picked_folders.rs`). Unoptimised, clap's derived `Cli::augment_subcommands` has a frame of
  549 KB and `replay::Options::augment_args` inside it one of 458 KB, together the whole 1 MB
  of the first thread. `apps/darner/build.rs` now links binaries built at opt-level 0 with a
  4 MB stack; the diag and release builds are optimised and keep Windows' 1 MB. Darner's bug:
  yes (not built on Darner's own tree to confirm; the files involved are the same there).
- **A stale test**: `darner-gpu` `compose::tests::bgrx_plane_selects_a_typed_view` (compiled
  only with `diagnostics`) expected `B8G8R8X8_UNORM_SRGB` to keep its format, while
  `compose::view` reads every sRGB plane as plain UNORM, by its own doc comment and for all
  three sRGB formats. The test's expected value is corrected; the code is untouched. Darner's
  bug: yes, in the test. If the code was meant to keep sRGB instead, that is a picture change
  and was not made.

With these, every test of CI's two test commands passes here: about 3,570 with default
features and about 3,650 with all features, about 120 ignored in each (measurements, and tests
that need a card, a window or title data), none of them newly ignored by this fork. The two
full runs were made before the stack fix and the test correction; the 13 tests those are for
were run again after them, the whole suite was not.

## Our switches

One line for each of the 127 names only this repo's tree read, without their old `VICTORY_`
prefix, by what becomes of them. Paths are in Darner's tree. A `?` marks a verdict the reading
could not confirm in code.

### Tier 1: carried over as additions (6)

| Switch | Nearest thing in Darner | What ours adds |
|---|---|---|
| `DRAW_STATS` | `cardmeter.rs`, `DARNER_CARD_METER_PIXELS` (per pipeline, summed) | A line per indirect draw, picked by name, with its arguments and mesh counts |
| `TEXTURE_MISS` | The sums of the texture pass and of the flips (`SERVED`, `LATE` and `FLIPPED` in `descriptor/host.rs`, `HEAP_TEXTURE_SLOTS` in `draw.rs`); `popwatch.rs` compares presented pictures and names no slot | The file of textures shown late or not at all, a line a slot |
| `MARK_KEY` | `capture.rs` (F9 captures a frame) | A numbered mark in the log. F7 is Darner's hard texture flush, so the mark takes another key |
| `MEMDIFF` | none | The whole tool. F8 and F9 are taken in Darner, so it takes other keys |
| `PIX` | `marks.rs`, `DARNER_COPY_MARKS` (events around copies only) | Loading the PIX capturer, a capture at a mark, markers per pipeline |
| `STALL_STACKS` | `stall.rs` (CPU per thread, no stacks) and the walker in `darner-loader` `stacks.rs` (on a timer) | A stall-triggered caller of Darner's own walker, repeated, busiest thread first |

Status, 2026-12-05:

- `MARK_KEY` is in as `DARNER_MARK_KEY`, on F10 (`crates/darner-gpu/src/host/mark.rs`). Its
  picture is asked of Darner's `screenshot` module, so it is full size and the module reads
  nothing back itself.
- `PIX` is in as `DARNER_PIX` (`crates/darner-gpu/src/host/pix.rs`), with its three hooks.
- `STALL_STACKS` is in as `DARNER_STALL_STACKS`, inside Darner's `darner-loader` `stacks.rs`;
  it takes the time since the last frame from Darner's own stall clock (`darner-gpu`
  `stall.rs`), so `DARNER_STALL_REPORT=0` turns it off too.
- `MEMDIFF` is in as `DARNER_MEMDIFF`, on F5 and F11 (`crates/darner-loader/src/memdiff.rs`).
- The CI workflow is back unchanged; it names no crates.
- `DRAW_STATS` is in as `DARNER_DRAW_STATS` (`crates/darner-gpu/src/drawstats.rs`), around the
  indirect draw executed at its call; a draw held back to be joined is not counted. A run with
  the vegetation's mesh shader named wrote 71,468 lines over 2,608 frames, all `ok`.
- `TEXTURE_MISS` is in as `DARNER_TEXTURE_MISS=<ms>` (`crates/darner-gpu/src/texmiss.rs`, whose
  header has the columns). Each line is written where Darner counts the event: beside the
  pass's slot outcomes in `draw.rs`, and in `descriptor/host.rs` at `note_served`, at the flips
  (`texture_slots_flip`) and at `texture_slot_gone`.
  - Not carried: the old `texlate.rs` (the log's sums of the same waits). Darner has those
    sums, in frames: `SERVED`, `LATE`, `FLIPPED`.
  - Darner's queue entry holds the frame a slot was written in and no time, and its flips no
    time either. The module keeps the time of each frame's first pass and when each flip was
    last asked, so `waited_ms` of an `up_to_date` or `waiting` line is to a frame, and empty
    where the frame is not known. Darner's queue also counts a slot whose memory comes as
    written anew then (its own count of slots served after their memory was found not there
    stayed 0 in these runs), so the module keeps when a slot was first found held up, and
    `waited_ms` is since then where that is longer.
  - Carried, all of the old events: `up_to_date`, `shown_new`, `shown_sharper`, `not_shown`,
    `made_null`, `waiting`, `waiting_all`; and all of the old reasons: `away`, `no_more`,
    `no_room`, `neutral`, `turn`.
  - Dropped: none of them. `made_null` cannot happen as Darner is run here (the slot gets the
    neutral texture instead, `DARNER_GONE_NEUTRAL`, Darner's default), and `no_room` only
    when the park is full too (the launcher's `DARNER_TEX_PARK=1` holds no slot back before).
  - New, for states the old tree did not have: the events `made_neutral`, `shown_moved`
    (`DARNER_TEX_PARK=2`) and `made_again` (below), and the reasons `park_pass`, `small` (`DARNER_SMALL_WHEN_FULL`),
    `over_line`, `parked`, `tiny` (texture residency) and `stand_in` (`DARNER_NO_NEUTRAL`).
    The first two of these reasons make a line however short the wait; the others are only
    noted on the slot's next line.
  - Slot eviction (`DARNER_SLOT_EVICT`, set by the launcher) lets the copy of a texture go for
    room and makes its slots null. With the launcher's settings only slots that draws read
    through a table are taken (`DARNER_SAMPLED_EVICT=0`: none that shaders pick by index). A
    slot so made null gets a `made_again` line when its texture is made again, with how long
    it was null: a short time is a texture let go while in use (added after the port, at the
    owner's word that the picture goes before memory). Darner counts the same by texture in
    its own line. A slot whose texture is not asked for again has no line. Not exercised by
    a run yet: slot eviction let nothing go in the three runs below, nor in a fourth of the
    build with this event in it (it started cleanly; a median of 37.3 ms a frame, with two
    translator fixes not yet committed in the same build).
  - Three runs with `DARNER_TEXTURE_MISS=1000` (bench, 120 s): medians of 28.4, 33.3 and
    32.8 ms a frame (the baseline's: 31.8 to 38.2). The third, of the code as it is, wrote
    129,393 lines (16 MB): `up_to_date` 109,130, `shown_new` 11,343, `waiting` 8,850,
    `waiting_all` 38, `made_neutral` 28, `not_shown` 4. Seen as reasons: `turn`, `away`,
    `over_line`, `parked`, `neutral`, `no_more`. Not seen in these runs: `made_null`,
    `shown_sharper` (2 in the second run), `shown_moved`, `no_room`, `park_pass`, `small`,
    `tiny`, `stand_in`. The file's turns agree with Darner's own count in the log (the same
    largest, 88; a smaller sum, as turns of one frame make no line).
  - As in the old tree, a slot that waited two frames or more for its turn gets its line
    whatever the milliseconds asked for (92,372 of the third run's lines have `turn`), and
    `not_shown` goes through the milliseconds (4 lines, where Darner's log counts 13,959).

### Tier 2: carried over behind a switch, off (8; six in, two not needed)

| Switch | Nearest thing in Darner | What is carried |
|---|---|---|
| `TEXTURE_STORE` | none | The store of texture levels on disk |
| `BLOCK_DRAIN` | `resource.rs` sparse-block compaction (`DARNER_COMPACT_SPARSE`, on) and the texture park | Only what ours does besides: copies that slots still show are made again in another block |
| `CARD_ROOM_FOR_TARGETS_AFTER_MB` | `resource.rs` `targets_room_kept`: any 64 MiB of growth brings the whole reserve back | The settled record and the 512 MiB threshold, as a case of Darner's rule |
| `CARD_ROOM_FOR_TARGETS_MADE_MB` | the same; "made" is fixed at a quarter of the reserve | The level as a setting |
| `WATER_ALL_WRITE` | `pipeline/make.rs` `water_light_left_out` (both programs dropped unless `DARNER_WATER_LIGHT=1`), folded first when run | Only if the baseline shows blocks with the light on |
| `INT_NATIVE` | `emit/lower.rs`: compare and select, shifts | The DXIL integer min, max and bit-field operations |
| `D16_BITS` | `emit/lower.rs`, a marked shortcut | d16 loads through integer views keep their 16 bits |
| `TYPED_STORE_BASE` | `emit/lower.rs` drops the offset unguarded | The guard, with fix 2 above (partial typed stores) |

Status, 2026-12-06:

- `TEXTURE_STORE` is in as `DARNER_TEXTURE_STORE` (`crates/darner-gpu/src/texstore.rs`, whose
  header says what it keeps and when it makes a copy whole), off unless set.
  - Darner has nothing like it: its `PreludeUpload` was ported without the store's prefill,
    the park keeps whole copies for the current run only, and `SMALL_WHEN_FULL` and
    `TEXTURE_QUALITY` make copies smaller.
  - Kept: a staging buffer read whole from level 0 by one of the four ways that read every
    page (not the write-watched, partly mapped or first-fill ways, which put zeros where a page
    is away), of a copy that begins at level 0, unless a slot shaders pick by index views the
    texture from a smaller level.
  - Made whole: only a copy that would begin at the level its views show, not one made small,
    cut for the quality setting, made level by level or parked, and only while the card has
    room. It is made as any whole copy, so the pool, the park and the card's books count all
    its bytes.
  - Its larger levels are copied in by the list of its first upload (on the prelude's way
    too, recorded in that list). Its slots show them once that list's submission has run
    (`levels_changed_after`).
  - Hooks: `texture.rs` (`keep_whole` in four branches of the refresh, the prefill in
    `upload_from`), `resource.rs` (`stored_levels`, at `hosted_with`), `descriptor/host.rs`
    (the view), `host.rs` (its line).
  - Beyond the old tree: the shape comes from the console layout (on both sides), the queue to
    the store's thread is capped at 512 MB, and the line gives the time spent in look-ups.
  - Five bench runs (120 s), `DARNER_TEXTURE_MISS=1000` in each:

    | Run | Median ms | Card MB (mean) | Peak private | Made whole | Replaced by more levels | `up_to_date` of 1 s or more |
    |---|---|---|---|---|---|---|
    | Store, first (fills it) | 33.1 | 10,364 | 32.7 GB | 1,865 | 8,515 | 19,987 |
    | Store, second | 31.9 | 10,442 | 30.4 GB | 2,759 | 6,097 | 30,987 |
    | Store, third | 33.9 | 10,350 | 30.9 GB | 2,971 | 6,094 | 30,008 |
    | No store | 34.6 | 10,410 | 28.8 GB | - | 9,584 | 18,245 |
    | No store | 33.1 | 10,175 | 28.8 GB | - | 9,130 | 21,365 |

  - All five medians lie within the baseline's spread (31.8 to 38.2); the store moves none.
    Card memory moves by no more than the runs differ. Peak private memory is 1.6 to 2.1 GB
    higher (the levels held in memory).
  - It is shown: the third store run made 6,526 views from level 0 for the 2,971 copies made
    whole (counted where the view is rewritten). Darner's own count of copies "replaced by one
    with more levels" falls by a third.
  - The cost: slots that waited a second or more to be brought up to date, 30,008 to 30,987
    against 18,245 to 21,365 without it. They wait for their turn in the pass (28,758 to
    29,435 against 17,210 to 20,084) and with the card over its line (14,872 to 18,637
    against 8,993 to 10,801). Waits of 5 s or more are the same (4,910 to 5,006 against
    4,653 to 5,035). Whole copies take more of the pass and the card, so other slots wait
    longer. The file's other events do not change beyond the runs' spread: `shown_new` of a
    second or more is 52 to 192 in all runs, and `shown_sharper` is 0 to 2 (the file times
    slots, not levels).
  - Store look-ups take 0.8 to 1.0 s a run (1,500 to 1,700 of them read from the folder). The
    folder is 4.0 GB after four runs and is never trimmed.
  - The owner looked in play (2026-12-06): it stays as it is, off unless set.
- `D16_BITS` is in as `DARNER_D16_BITS=1`, off unless set (on in the old tree), in
  `darner-shader` `emit/lower.rs` at Darner's own shortcut ("integer formats would keep 16
  bits"): a d16 image load or gather keeps the low 16 bits where the host passed an integer's
  bits through a float-typed load; samples stay floats.
- `TYPED_STORE_BASE` is in as `DARNER_TYPED_STORE_BASE=1`, off unless set (off in the old tree
  too), at the full-width typed buffer store of the same file: a store whose offset comes only
  from a scalar register or the built base is made only where that offset is 0. Fix 2 (partial
  typed stores) stays out, as above; the guard does not need it.
- `INT_NATIVE` is in as `DARNER_INT_NATIVE=1`, off unless set (on in the old tree): `v_bfe_*`,
  `v_min/max_{i,u}32` and `v_min3/max3/med3_{i,u}32` as DXIL's integer operations. The three
  translator switches are in the shader cache's key (`KEYED`). Adding them there, and the
  translator's change, makes the cache again once, whether they are set or not.
- `CARD_ROOM_FOR_TARGETS_MADE_MB` and `_AFTER_MB` are in as `DARNER_CARD_ROOM_FOR_TARGETS_MADE_MB`
  and `DARNER_CARD_ROOM_FOR_TARGETS_AFTER_MB`, both unset by default (`crates/darner-gpu/src/resource/targets_room.rs`).
  They act only on Darner's flat reserve (`DARNER_CARD_ROOM_FOR_TARGETS_MB` set). Without that
  setting Darner sizes the room by the targets' peak, which the old tree had as an option only,
  and has no settling to change. They are through one marked line in `targets_room_kept`; unset,
  that line is Darner's `targets_kept` as before.
- Checked for these five, 2026-12-06:
  - `darner shaders` over the whole archive, the three translator switches off and on: the
    same 25,789 translated and the same 196 refused (195 containers with no program, 1 lane
    mask), 63 and 64 s.
  - Darner's own shader tests of `v_bfe`, the integer min/max/med3 forms and the d16 and typed
    buffer paths pass with the switches off and on (validated and run on the card). None of them
    has a d16 image load, so `D16_BITS` is not exercised by a test.
  - Four bench runs (120 s, one each):

    | Run | Median ms | Card MB (mean) | World after |
    |---|---|---|---|
    | No switch (this build) | 35.6 | 10,392 | 46 s |
    | `D16_BITS`, `TYPED_STORE_BASE`, `INT_NATIVE` | 37.9 | 10,218 | 70 s |
    | Flat target room (`DARNER_CARD_ROOM_FOR_TARGETS_MB=3072`) | 34.4 | 9,843 | 41 s |
    | The same, made from 1,024 MB, back after 512 MB | 35.0 | 9,879 | 41 s |

    - All four medians lie within the baseline's spread (31.8 to 38.2), and no switch moves
      the median beyond what one run each can tell.
    - The translator run waited longer for the world only because its pipelines were new.
    - The texture queue's room lines: Darner's default (sized by the peak) kept 800 to 960 MB
      for render targets throughout. The flat room kept 0 MB in 15 of its lines, and with the
      two settings in 26.
    - The owner looked at `D16_BITS` and `TYPED_STORE_BASE` during the translator run
      (2026-12-06) and had them committed, off unless set.
- `BLOCK_DRAIN` is not carried: Darner has its remaining case. `DARNER_TEX_DEFRAG=1` (with
  `DARNER_TEX_RESIDENCY=2`; `resource/texres.rs`) moves the textures of the emptiest blocks,
  slots and all, into the holes of fuller ones, copied on the card. Ours made them anew from
  title memory. The idle ones Darner's compaction lets go already.
- `WATER_ALL_WRITE` is not carried: the owner sees the water right with `DARNER_WATER_LIGHT=1`
  (2026-12-05), which the launcher sets, so the condition for carrying it is not met.

### Darner has it: nothing to do (43)

| Switch | Where in Darner |
|---|---|
| `AHEAD_PRESSURE` | `ahead.rs`, always on |
| `ALLOCATOR_RENEW` | `host.rs` `DARNER_ALLOCATOR_TRIM` (by age; the launcher sets it). Ours renewed by call count |
| `ATOMIC_SUB_LOOP` | `emit/lower/memory.rs` `lds_sub`, on every card. The negated add is fix 12 above |
| `BATCH_POOL`, `BETWEEN_POOL` | `host.rs` batch spares, `host/uav_pool.rs` |
| `CARD_ROOM_FOR_TARGETS_BY_PEAK` | `resource.rs` `targets_kept_from_peak`, Darner's default |
| `CARD_WINDOW_IDLE_MS` | `shadow.rs` `DARNER_CARD_WINDOWS_IDLE_MS` |
| `D3D12_ADAPTER` | `DARNER_ADAPTER`, and the F1 menu |
| `EXACT_POOL` | `shadow.rs` `ExactStore`, `DARNER_EXACT_POOL_MB` |
| `FRAMEGEN_ROOM_MB` | `resource.rs` `DARNER_FRAMEGEN_ROOM_RESERVE` (a share, not megabytes) |
| `HIDE_CURSOR` | `lifecycle.rs`, always |
| `LANE_CORE` | `cores.rs` `DARNER_SUBMIT_CORE` |
| `LIBRARY_REBUILD` | `pipeline/library.rs`, at exit past `DARNER_LIBRARY_KEEP_MB` |
| `NAN_GUARD` | `emit/lower.rs` `clamp_hdr_value` (`DARNER_HDR_CLAMP`, on) |
| `NEUTRAL_ALPHA` | `descriptor/host.rs` `make_neutral`, the same value |
| `PAIR_CHEAP`, `PAIR_LDS_ORDER`, `PAIR_REGIONS` | `emit/lower.rs`, `emit/lower/analysis.rs`, always |
| `PATCH_CLWB` | `darner-loader` `console_insn.rs`, always |
| `PIPELINE_HURRY` | `pipeline/make.rs` `DARNER_PIPELINE_WAITED_FIRST` (on) |
| `PIPELINE_WAIT_ONCE` | `pipeline/make.rs` `DARNER_PIPELINE_WAIT_ONCE_MS` (off unless set) |
| `PLANES` | `compose.rs`, always |
| `POOL_GROW_UNLOCKED`, `POOL_RECLAIM` | `pool.rs` |
| `PRELUDE_AWAY` | `host.rs` `DARNER_ASYNC_PRELUDES` (on) |
| `RELEASE_THREAD` | `host.rs`, the `darner-bury` thread |
| `RESIDENCY`, `RESIDENCY_LIMITED` | `residency.rs`, always on |
| `RT_LEAVE_OUT` | `pipeline/make.rs` `left_out` |
| `SHADER_FRESH`, `SHADER_KEY` | the cache key is a hash of the translator's source |
| `SNAPSHOT_POOL_MB` | `shadow.rs` `SnapshotPool::sweep` |
| `SPILL_STRICT` | `darner-shader` `resource.rs`, always |
| `SWEEP_PER_HEAP` | `draw.rs` `heap_buffers` |
| `UNDER_FUSED` | `shadow.rs`, AVX2 |
| `UNMAPPED_GO` | `resource.rs` `DARNER_SWEEP_UNMAPPED` (on, 6 s) |
| `UPLOAD_POOL` | `host.rs` `DARNER_UPLOAD_POOL_MB` |
| `UP_QUEUE` | `host/upq.rs` `DARNER_UPLOAD_QUEUE` (off) |
| `VIEWS_SPLIT` `?` | `descriptor.rs`, the shapes on a lock of their own |
| `WATERFALL_SHAPE` | `darner-shader` `resource.rs`, always tried |
| `WATER_TILE_APPEND` | `emit/water_tile_append.rs`, always on 32-lane hosts |
| `WAVE_WIDE_VOLUMETRIC` | `emit/mod.rs` `wide_by_default` |
| `XMA_REFILL` | `darner-hle` `modules/audio.rs` |

### Left at the tag: Darner does it another way (29)

| Switch | Darner's way |
|---|---|
| `PORT_DESCRIPTORS`, `_CHECK`, `_EVERY`, `_TRACE` | `heap_hooks.rs` (`DARNER_HEAP_HOOKS`, off): the heap kept read-only, unhooked writes fault |
| `OUTPUT`, `RENDER_SCALE`, `UPSCALER`, `FFX_SCALE` | `apps/darner/src/native_1440p.rs` and `run.rs` (`DARNER_DLSS_MODE`, the native sizes) |
| `XMEM_USED` | `xmem.rs` `DARNER_TITLE_MEMORY=own` |
| `WATER_LOCAL`, `WATER_LOCAL_PLAIN`, `SUBMERGED_LOOPS` `?` | The order of forms in `emit/mod.rs`, with folding |
| `HOST_FLOAT` | `emit/cost.rs`: `DARNER_MED3_CLAMP` and `DARNER_MINMAX_NONZERO` (on) |
| `TWIN_EXACT` | `descriptor/host/viewstart.rs`, `DARNER_VIEW_START_REMAINDER` |
| `AMBIENT_REFLECT` `?` | `ambient.rs` `DARNER_AMBIENT_SPECULAR`. The cap itself is fix 3 above |
| `ASK_NORESET` | `askfast.rs` `DARNER_ASK_FAST` (off) |
| `CALL_PARTS` | `copystat.rs` `DARNER_CALL_STATS` |
| `LOCK_TRIM` | `watch.rs` `title_memory_written` returns before the lock on the common path |
| `MESH_LAUNCH` | `indirect/batch.rs`, `indirect/merge.rs` |
| `RECHECK_LIVELY`, `SLOT_GUARD`, `WATCH_PAINTABLE` | `draw.rs` `DARNER_RECHECK_SOON` (on), `DARNER_PAINTED_EVERY` |
| `ROOT_WINDOW_MB`, `ROOT_REACH_MS` | `shadow.rs` `DARNER_WINDOW_REACH_KB`; the second has nothing to attach to |
| `TEXBACK_ASYNC` | `texback.rs`, on the landing thread |
| `TEXTURE_TURN_MAX` | `texture.rs`, fixed turns with `DARNER_TEXTURE_HOT` |
| `THIN_VIEWS` | `descriptor.rs` `with_view_at`, lockless by generation |
| `WAVE_DUMP` | Nothing to dump: the analysis it prints is not in Darner |
| `X` | Not a switch: a name in the old `xtask` test |

### No counterpart, and it was on here: decided by a run (18)

These are behaviour the old tree had in every run and Darner lacks. None is carried unless a run
shows the difference. Two are faults in Darner worth sending upstream whatever is decided.

| Switch | What Darner does | Darner's bug |
|---|---|---|
| `EARLY_KEEP_RUNS` | `pipeline/library.rs`: the early-start list is the union of every run and only grows, to 100,000 | yes: starts get slower with each run |
| `WARM_BAD_SKIP` | `warm-bad.txt` is read by `darner warm` only, never in play | yes: a pipeline the compiler hangs on can hold a worker for good |
| `AMBIENT_SETTLE` | The light estimate follows by a fixed share a frame, so its speed depends on the frame rate | no |
| `BUFFER_COPY_UNLOCKED` | `shadow.rs` `lookup_buffer` makes the copy under the table's write lock | no |
| `FAIR_DUE` | The texture queue serves slots looked at before first | no |
| `FAULT_NOTES_WAVE` | One note per lane, not per host wave | no |
| `LDS_FLAGS` | `emit/lds.rs` refuses a read after a write at one address | no |
| `METER_THREAD` `?` | The meter's lines are made on the presenting thread | no |
| `PATCH_RDPRU` | Emulated at every fault (fix 13 above) | no |
| `PLACED_EXACT` | `host/place.rs` uses the plain peek | no |
| `TARGET_VARIANTS` `?` | Not found | not known |
| `TEXTURE_VOLATILE` `?` | `DARNER_TEXTURE_HOT` is related, not the same | not known |
| `THIN_LOOKUPS`, `THIN_QUIET_WRITES`, `THIN_SEEN_FIRST` | The locks are taken each time | no |
| `VIDEO_LOOK` | No card-memory history at a device removal | no |
| `ASK_PRIORITY`, `TEXTURE_LOOK_MS` | The same behaviour as our defaults; only the setting is missing | no |

### No counterpart, and it was off here: left at the tag (23)

Experiments that never became the default, and diagnostics seldom used: `ASK_SPREAD` (Darner
measured it 4.5 times slower), `BVH_STUB`, `CARD_STEPS_ASIDE`, `CARD_STEPS_MORE`,
`DECOMMIT_NOTED`, `DISPATCH_SPLIT`, `DROP_DXIL` `?`, `DSTORAGE_SAME`, `FALLBACK_HEAPS`,
`GUARD_BATCH`, `JOIN_BARRIERS`, `MASKED_PATCH`, `PLACED_READERS`, `PRESSURE_RELATIVE`,
`RESIDENCY_PRIORITY_MIN_GB`, `TABLED_QUICK` `?`, `VIEW_REPOINT`, `WINDOW_BUDGET_MB`,
`LIGHT_PROBE`, `LIGHT_PROBE_LUX`, `LOOP_CUTS`, `MEMORY_CATEGORIES`, `QUERY_COUNT`.

### What this changes in the plan

- Tier 2's memory work is smaller than planned: Darner already lets go of copies whose title
  memory is unmapped, already keeps room for render targets by their peak, and already compacts
  sparse blocks. What is left is the texture store, the settled-room rule and one case of the
  block drain.
- Of the translator switches, `SPILL_STRICT` and `NAN_GUARD` are in Darner already.
