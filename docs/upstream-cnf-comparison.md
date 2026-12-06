# Darner's new base (CNF) against the tree we merged

**Note of 2026-12-06, later the same day.** Darner's `main` was this CNF tree for about three
hours only. It was force-pushed back onto the old Darner line (our fetch of 02:40), and that line
at `ded06d9aa` was merged into ours in the ordinary way. Upstream now ports CNF pieces onto the
old line behind switches and keeps CNF as `reference/larp/` (larp v1.1.0, read-only). So where
this file says "the new tree" or `darner/main`, read "CNF at `97a8333ca`", a commit that is on no
branch any more; `reference/larp/` is the nearest thing in the tree (its replacement shaders
differ from that commit's in 88 files). The sentences "`git merge darner/main` is not a path" and
"It cannot be committed here" no longer hold. The comparison itself stands, for reading
`reference/larp/`.

Written 2026-12-06, by reading only: neither tree was built or run for this. Nothing here
compares speed or picture; only runs (`scripts\bench.ps1`) or the owner's eyes can settle those.

- **The pin**: Darner at `75441c1b5`, the tree merged into ours on 2026-12-05 (the untouched
  clone in `C:\Users\janpa\Documents\Darner`).
- **The new tree**: `darner/main` at `97a8333ca` (2026-12-06 00:31). Darner's `main` was
  force-pushed on the evening of 2026-12-05 onto "CNF base (GPL-3.0-or-later)" by
  trustno1-coder: recklessfish's CNF, whose sources call the project `larp`, renamed to `darner`
  (`56d937bf5`), with Darner's player features ported on top. Release line `v2026.12.05.01-test`.
  41 commits, no common commit with the pin.

## In short

- **The two trees are relatives, not one tree moved on.** They share an ancestor and most crate
  and file names, but of the pin's roughly 500,000 lines of Rust about 73,000 (15%) are still in
  the new tree. Of the pin's `.rs` files, 299 are deleted, 138 changed and 10 renamed, and the new
  tree adds 143. `darner-gpu` goes from about 284,000 to 109,000 lines, `darner-shader` from
  100,000 to 44,000.
- **`git merge darner/main` is not a path.** Moving to the new tree would mean carrying our work
  onto a different renderer, translator and memory system by hand. None of our launcher's 70
  settings exists there, and of our own switches only `DARNER_PIX`, in a form of its own.
- **It cannot be committed here as it stands (Rule #1).** Its `shaders/replace/` holds 85 of the
  title's programs as HLSL, made by decompiling the translation of each program (a few written
  from the console listing), plus 64 `.views` and 5 `.interface` files (and a README and an
  `.hlsli`): 44 MB, twelve files over
  1024 KiB. `apps/darner/build.rs` compiles them with dxc and embeds them in the exe, and the start
  stops without the folder (`apps/darner/src/run.rs`, `shader_replace::open()`). At most they could
  live in the git-ignored `assets\` folder.
- **Ray tracing is in both.** The pin also has a hardware mode (`DARNER_HW_RT`, `hwrt.rs`, a
  menu row) beside a software one; our launcher runs with rays off and the ambient estimates in
  their place. The new tree differs in making hardware its default and in how it traces: 13
  tracing programs have their walks swapped for host ray queries, most of them through the
  replacement shaders above.
- **What it offers that we lack**: DLSS through NGX directly (no Streamline), D3D12MA placed
  heaps under one budget, texture uploads driven by the title's own texture and mip-streaming
  calls instead of write watching, and two host queues.
- **What it drops that we use**: the lighting estimates without rays (`ambient.rs`, `mirror.rs`,
  and so `DARNER_AMBIENT`, `_AIR`, `_REFLECT`, `DARNER_WATER_LIGHT`), `DARNER_EXACT64`, the
  translator's general LDS bounds handling, the frame recorder and `darner replay`, the pipeline
  library and preload commands (`warm`, `preload`), `darner.toml`, `DARNER_HOME`,
  `DARNER_STREAMLINE_DIR`, the `VICTORY_*` renaming, and nearly all tests (185 `#[test]` against
  3,715). `scripts\bench.ps1` cannot drive it.

## The switches

- **How they are read.** The pin reads switches through one module (`darner-gpu/src/switch.rs`:
  `switch::on`, `toggled!`, `asked_for!`). The new tree has none: 158 direct `env::var` calls in 69
  files, each with its own meaning of a value ("1", "on", any value, on unless "off"). F1 settings
  carry their own variable, which overrides the menu (`darner-game/src/settings.rs`).
- **Names.** The pin's code names 1,296 distinct `DARNER_*` names (comments and tests included),
  the new tree's 162, and 99 are in both. Of our launcher's 70 `SETTINGS` entries
  (`apps/darner/src/play.rs`), none is in the new tree; neither is `DARNER_TEXTURE_STORE`.
- **Its replacements for the launcher's settings**: `RESOLUTION=2560x1440` (for
  `NATIVE_1440P`), `UPSCALER` off/dlss/fsr with `UPSCALER_SCALE`, `FRAME_GENERATION` 2x to 4x
  (ours goes to 6x), `FRAME_GENERATOR`, `FRAME_RATE` (for `FRAME_INTERVAL_US`), `DLSS_PATH` (for
  `STREAMLINE_DIR`), `SHARPENING` (for `SHARPEN`). `REFLEX` and `DLSS_PRESET` keep their names
  and meaning.
- **`play`.** It keeps a switches file, `%LOCALAPPDATA%\darner\darner-settings.txt`; options win
  over it and `--set NAME=VALUE` wins over both. It does not clear `DARNER_*` variables set in the
  shell, only those its previous start set (`DARNER_PLAY_SET`).
- **Watch out: its first `play` deletes the existing `darner-settings.txt`** (the one on this PC
  is the old F1 menu's, with `DARNER_MENU_RES`, `DARNER_MENU_DLSS`, `DARNER_SHARPEN`) and writes
  a template in its place, then leaves a `settings-cnf` marker (`apps/darner/src/play.rs`, at
  "The first start of this build line"). It is the file in `%LOCALAPPDATA%\darner` (457 bytes,
  2026-12-05), not anything under `D:\darner-data`: the new `play` ignores `DARNER_HOME`. Copy
  that file before any run of a CNF build.
- **Folders.** `DARNER_GAME_DIR`, `DARNER_CACHE_DIR` and `DARNER_DATA_DIR` are read; no
  `darner.toml`, no `DARNER_HOME` (`play` uses `%LOCALAPPDATA%\darner` only).

## Shader translation and the cache

- **The key.** No `DARNER_TRANSLATOR` from `build.rs` (its `build.rs` only compiles D3D12MA) and
  no switch list. At run time a BLAKE3 of the translator's sources (comments kept) and
  `shader_cache.rs` itself, the package version, a few limits, whether the host runs 32-lane
  waves, four switches (`DARNER_LOOP_REPORT`, `_MESH_EDGE_FLAGS`, `_SHADER_LOOP_LIMIT`,
  `_SHADER_OPT`) and, per program, a digest of the per-hash rules that apply to it. Cargo.lock and
  the toolchain are not in the key.
- **Our cache is not reused.** The folder layout and the entry magic are the same, but the key is
  made differently, so all of the title's shaders are made again. The old entries stay as dead
  files: the new tree has no pruning and no clearing when the translator changes.
- **Pipelines.** No `ID3D12PipelineLibrary`: one cached blob per pipeline under
  `pipelines\blobs\` (its comment says the library had grown to 5.35 GB). The title's pipelines
  are recorded in `created-pipelines.bin` and `created-shaders.bin` (ours: `known-*.bin`), and a
  preload window before the title queues them (`DARNER_PRELOAD`).
- **Per-program cases.** `emit/by_hash/` (14 files) keys special cases on the title's shader
  hashes: 22 patches of console code before decoding, 11 lowering rules, about 20 choices of wave
  form, about 51 programs whose skipped branches must stay skipped, about 23 whose idle lanes read
  LDS word 0, 40 with a sampler picked by a scalar branch, 10 builds given rasterizer-ordered views,
  a hand-written scan for the heap-defrag program, and others with one program each.
  `emit/sites/` is the table of programs whose structure walks become host ray queries.
- **Against the pin's translator**:
  - the pin follows the console on LDS reads and writes out of bounds (reads 0, writes dropped);
    the new tree takes every address as in bounds, except the listed idle lanes;
  - the pin refuses a program over 32 KiB of LDS (DXIL's limit); the new tree has no such check
    and clamps four listed programs only;
  - `DARNER_EXACT64` has no counterpart; the per-hash wave-form rules are the nearest;
  - the pin finds the ordered pixel section in general, while the new tree lists ten builds by
    hash;
  - the new tree works around NVIDIA's refusal of a negated LDS atomic add for one program (our
    fix 12 is the general form).

## The renderer

- **Memory.** The pin has its own 64 MiB block pool (`DARNER_TEXTURE_POOL`), the texture park
  in PC memory (`DARNER_TEX_PARK`), DXGI's budget capped by `DARNER_VRAM_BUDGET_MB`, a sweep of
  idle host copies, and least-recently-sampled eviction (off in the launcher). The new tree uses
  AMD's D3D12MA (vendored, three pools): textures placed in 64 MiB heaps, buffers in 128 MiB heaps,
  reserved buffers for the ray-tracing structures. One ledger, `cardmem.rs`, aims at the budget
  less max(1/16 of it, 256 MB) and, under pressure, first trims its kept mip levels, then places
  copies in PC memory (up to 80% of the budget), then leaves the rest to the title's own streaming
  budget. A player "texture drop" of 0 to 2 levels is offered.
- **Textures.** The pin watches title memory: write-watch bits per page, guard pages on physical
  views, re-upload of a changed texture whole (`watch.rs` alone is 10,060 lines). The new tree
  hooks the title's own texture and mip-streaming calls (`texevents.rs`, `mips.rs`), and ranges
  the title declares finished skip the watch altogether (`finals.rs`, `streamed.rs`, `wcheap.rs`);
  its `watch.rs` (1,696 lines) covers the rest. `copyback/` is the card-to-title direction.
- **Ray tracing.** The pin has three modes: off (the launcher's choice here, with the ambient
  estimates), software (`DARNER_BVH_BUILDER`, the console's builder translated) and hardware
  (`DARNER_HW_RT`, DXR builds and ray queries). The new tree has `DARNER_RT=off|hardware`, with
  **hardware as its default** (`darner-gpu/src/rt.rs`). Off means every ray misses and nothing
  stands in for the light ("light is flatter", its README). There is no software path.
- **DLSS and frame generation.** The pin goes through Streamline: frame generation 2x to 6x, FSR
  frame generation in `streamline/fsr.rs`. The new tree calls NGX through the driver's
  `_nvngx.dll`, in place of the title's FidelityFX imports: DLSS frame generation up to 4x, FSR
  frame generation 2x, the MFG Unlocker mod as an option. **Its default mode is Performance** (0.5
  scale) and its default model is M. For fidelity first, Quality or DLAA would have to be set.
- **Submission.** The pin's `DARNER_THIN` (on in the launcher) writes down the title's list
  calls and turns them into D3D12 on its own threads, all on one direct queue. The new tree
  records straight onto host lists inside the title's calls, on two direct queues (graphics and
  compute) plus a copy queue. Neither uses bundles; both clamp ExecuteIndirect arguments on the
  card.
- **In both**: HDR, the overlay, Reflex.

## Measuring

- **`scripts\bench.ps1` cannot drive it.** Its frame-line pattern fails (the new line reads
  "ms preparing", has no texture part, and says "dropped per frame: N without a host pipeline").
  There is no live keys file (`DARNER_KEYS`, `DARNER_KEYS_FILE`), only `DARNER_INPUT_SCRIPT`, read
  once at the start. There is no `Log:` line or play log (only stderr and the console window), no
  `--no-framegen-ready`, and no frame-time, smoothness, flicker or DLSS lines. The crash line has
  a build suffix the script's pattern does not take.
- **What it does have**: the same 5-second frame line in other words, a line of present
  intervals (shortest, median, 95th, 99th, longest) with no per-frame values, the stats in the
  window title, and F3 and F9 panels on screen only. Logs go to stderr, so a redirect captures
  them. `DARNER_CAPTURE` and the `now` file still exist.
- **Gone**: the frame recorder and `darner replay` (`docs/replay.md`). The new `DARNER_RECORD`
  is a different thing under the same name, a pass recorder for chosen shader hashes. Gone too
  are the `warm`, `preload`, `shaders`, `rig`, `pads` and `upscaler-check` commands, and
  `xtask/`, `tests/`, `scripts/`, `docs/` and `AGENTS.md`.
- **New**: a `tracy` profile and feature (`darner-tracy`), Aftermath, `DARNER_PIX`, F7 frame
  capture with targets in diagnostics builds, and the `export-save`, `import-save` and `folders`
  commands.

## Our changes on the new tree

Whether the place each of our changes sits in still exists there. "Gone" means the file or
function is not in the new tree; the change would have to be done again in its way, if it is
needed at all. "In ours" says whether the change is in our tree now (from
`docs/carried-over.md`) or only listed there as a fix of the old tree that Darner lacks.

| Our change | In ours | Place in the pin | In the new tree |
|---|---|---|---|
| Fix 1, null view against a bound one | in (d27344523) | `emit/descriptor_data.rs`, image arm | The same rebuild lives in `lower.rs` `descriptor_data`, as the pin's was before the fix: width bits in dword 1, no mark for a bound view. Fix not there |
| Fix 9, size query past the last level | in (d27344523) | `emit/lower.rs`, image op 72 | Op 72 there as the pin's was: no check against the levels. Fix not there |
| Fix 2, partial typed buffer stores | not needed here | `emit/lower.rs` | Still refused ("a typed buffer store of some channels or at an offset") |
| Fix 4, the phone camera's photo copied back | in (f173adadc) | `texback.rs` | Gone; `copyback/` is the new place |
| Fix 5, constant buffer views not on 256 bytes | in (f173adadc) | `descriptor/host.rs` `make_twinned` | File there, function gone |
| Fix 7, the title's `VirtualProtect` through the watch | in (f173adadc) | `darner-hle` `xmem.rs` `title_virtual_protect` | File there, no `VirtualProtect` in it |
| Fix 8, prelude upload check | listed only | `texture.rs` `PreludeUpload` | File there, function gone |
| Fix 13, `rdpru` | listed only | `darner-loader` `console_insn.rs` | `rdpru` is handled there; not checked against ours |
| Fix 15, mask-only skip regions | listed only | `ir.rs` `without_skips` | Function there; not checked |
| Fix 17, the DXIL validator path | listed only | `emit/validator.rs` `default_path` | There and as the pin's: sorted as text, an empty `DARNER_DXIL` not ignored |
| `DARNER_AMBIENT_REFLECT` (fix 3) | in (29d67e0ae) | `ambient.rs` | Gone, no ambient code at all |
| `DARNER_TEXTURE_STORE` | in (192f1e3e6) | `texstore.rs` (ours), on the pin's texture path | Gone; the texture path is a different one |
| `DARNER_D16_BITS` | in, off | `emit/lower.rs` | The same shortcut is there (d16 taken as f16) |
| `DARNER_TYPED_STORE_BASE` | in, off | `emit/lower.rs` | No place: a typed store at an offset is refused outright |
| `DARNER_INT_NATIVE` | in, off | `emit/lower.rs` | `lower.rs` is there; not checked |
| `DARNER_CARD_ROOM_FOR_TARGETS_*`, the uncommitted `targets_room.rs` | in, off; plus uncommitted work | `resource.rs` `targets_room_kept` | Gone; the budget is `cardmem.rs` |
| `DARNER_MARK_KEY`, `DARNER_PIX` | in | `host/mark.rs`, `host/pix.rs` | Gone; the new tree has its own `pix.rs` and `DARNER_PIX` |
| `DARNER_STALL_STACKS` | in | `darner-loader` `stacks.rs` | File there; not checked |
| `DARNER_MEMDIFF`, `_DRAW_STATS`, `_TEXTURE_MISS` | in | `memdiff.rs`, `drawstats.rs`, `texmiss.rs` (ours) | No place made for them |
| The launcher's settings (70) and the three of 2026-12-05 | in | `apps/darner/src/play.rs` `SETTINGS` | None of the names exists |

Fixes 1 and 9 are the two whose place survives nearly as it was: they are the plainest to carry
over by hand, should the new tree ever be the base.

## What it would take, and what stays open

- **Staying on the pin** costs nothing now. Upstream fixes stop coming, because Darner's history
  no longer continues from ours. Single changes can still be read in the new tree and carried
  over by hand where the place exists, as with the old tree.
- **Moving to the new tree** would mean starting from it as the base: the shader replacements
  kept out of git (in `assets\`), a new measuring script and a new baseline, the launcher's
  settings worked out again, and each of our pieces tested again on its code. Its first start
  would remake the shader cache and delete the switches file.
- **Not known without runs**: whether its hardware ray tracing holds 30 fps at 2560x1440 on the
  RTX 5070 with DLSS Quality, how its picture compares with ours (its light without rays is
  flatter by its own README), how its memory behaves in 12 GB, and whether the LDS and wave cases
  above show in play.
