# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

This repository is **Darner** (github.com/tyr0nsur/Darner, a compatibility layer that runs an
Xbox Series title's x86-64 code unchanged inside a Windows process and supplies the console
around it) with this fork's own additions on top. Until 2026-12-05 it held a tree of its own
(VIctory-RTX5070, crates `victory-*`, switches `VICTORY_*`); that tree is at the tag
`before-darner`. On 2026-12-05 Darner's tree at `75441c1b5` was merged in with its history, by
the owner's decision, and the code keeps Darner's names: crates `darner-*`, switches `DARNER_*`,
`darner.exe`. The fork is tuned for one PC (GeForce RTX 5070 with 12 GB; the goal is a stable
30 fps at 2560x1440).

**`AGENTS.md` is Darner's own description of its code** (architecture, directories, commands,
conventions, testing): read it for anything about how the code is laid out. Where it and this
file differ, this file wins. Its section "Issues and pull requests" does not apply here: never
open, comment on or close an issue or pull request on Darner's repositories. The owner sends
fixes upstream themself; `docs/carried-over.md` marks which of our changes are Darner's bugs.

## Rule #1: the asset policy

**Nothing from the game is ever committed** (no assets, shader dumps, disassembly, extracted
tables, screenshots, logs with game data); `docs/asset-policy.md` and `xtask/src/policy.rs` are
the authority. The one place in the tree that may hold such material is the git-ignored `assets\`
folder in the repo root: by the owner's decision of 2026-11-29, whatever of the game the work
needs may be put there, without asking. Nothing in it is ever added to git (no `git add -f`).

- Game, cache and data paths come from `darner.toml` (git-ignored, from `darner.example.toml`) or
  `DARNER_GAME_DIR` / `DARNER_CACHE_DIR` / `DARNER_DATA_DIR` / `DARNER_HOME`, and lie outside the
  repo. Here: the game in `D:\Games\GTA6.Xbox.v1.0.2.1`, cache and data under `D:\darner-data`.
  `D:\victory-data` is the old tree's data (its saves are the originals: never write there).
- `cargo xtask policy` is an allowlist of file types, each under 1024 KiB, no binary data, no long
  hex or base64 run. Our one change to it: `c` and `h` are allowed, for the skills' eval files
  (owner's decision of 2026-12-04).
- Tests that need real game files take paths from env vars and skip when unset; they assert on
  properties, never snapshots.

## What is Darner's and what is ours

- **Darner's code keeps Darner's layout and conventions.** Do not move, rename or reformat it:
  later updates are `git fetch darner` and `git merge darner/main`, and every needless difference
  is a conflict. Darner's tree is not rustfmt-clean, so never run `cargo fmt` over it; format only
  new files of ours (`rustfmt --edition 2024 <file>`) and, in Darner's files, only the lines we add.
- **No second solution.** Before anything is added or carried over from the old tree, look for
  Darner's counterpart by concept, not by name. Where Darner has one, ours is not put beside it:
  what ours handles that Darner's does not (a case, a guard, a fix, a test) goes into Darner's
  solution, under Darner's switch and names.
- **This fork's rules apply to what we add:**
  - The source is named in the commit message and in a comment at the code: `(from the old tree,
    <commit>)`, with the original author where the old commit names one.
  - A fix goes in without a switch. Speed work and features go behind a `DARNER_*` switch, off by
    default, read through `switch::on` or `toggled!` (`crates/darner-gpu/src/switch.rs`), and
    documented in a comment where it is read. A switch that changes a translation is added to
    `KEYED` in `crates/darner-gpu/src/shader_cache.rs`.
  - Names carried over from the old tree change from `VICTORY_*` to `DARNER_*`. If Darner already
    reads that name with another meaning, ours gets a different name.
  - `SWITCHES.md` lists our own additions only (Darner's are in its README's table).
  - `docs/carried-over.md` gets a line for every change of ours to Darner's code: what it fixes,
    and whether it is a bug of Darner's (for upstream).
- **A piece is kept only if it proves itself.** Speed or memory: three runs each way that agree
  beyond the runs' own spread. Picture: the owner sees it in play, or a replay shows it. A piece
  that fails is taken out again, not left as a dead switch.
- **The shader cache is keyed on a hash of the translator's source** (`DARNER_TRANSLATOR`, made
  by `crates/darner-gpu/build.rs` from `darner-shader`'s sources, `Cargo.lock` and the toolchain
  file). Every change to the translator or to `Cargo.lock` empties the cache: say so with each
  such change, and the shaders and pipelines are made again in the next run.
- Darner's launcher takes every `VICTORY_X` in the environment as `DARNER_X`
  (`crates/darner-core/src/renamed.rs`); start runs from a shell without old switches set.

## Commands

Windows only; the toolchain is pinned in `rust-toolchain.toml`. Builds may be made without
asking (owner, 2026-12-05); commits are asked for first, go to main, and are never pushed.

```powershell
cargo build --locked --profile diag -p darner --features diagnostics   # target\diag\darner.exe, the build measurements are of
cargo build --locked --release -p darner                               # target\release\darner.exe
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test -p darner-shader --lib --locked <name> -- --test-threads=1   # one test by name
cargo xtask policy                                                      # asset-policy check
```

- Tests are run by name, the new or changed ones; the whole suite only when asked.
- Shader tests validate DXIL with `dxil.dll`; `DARNER_DXIL` names it (this PC's `VICTORY_DXIL`
  is taken over by the launcher only, so set `DARNER_DXIL` for `cargo test`).
- The diag build takes about 6 minutes from nothing.

Running and measuring:

```powershell
$env:DARNER_HOME='D:\darner-data'; $env:DARNER_CACHE_DIR='D:\darner-data\cache'; $env:DARNER_STREAMLINE_DIR='D:\victory-data\data\nvidia-sdk\Streamline\bin\x64'
.\target\diag\darner.exe play D:\Games\GTA6.Xbox.v1.0.2.1\game_scarlett_master.exe      # the launcher's settings, 2560x1440, DLSS Quality
.\scripts\bench.ps1 -Label <name> -Seconds 120 -Switches @{ DARNER_X = '1' }          # an unattended, measured run
.\scripts\bench.ps1 -Compare <run folder>,<run folder>
```

- `darner play` applies the launcher's settings (`SETTINGS` in `apps/darner/src/play.rs`) and
  clears other `DARNER_*` variables; a switch for one run goes through `--set DARNER_X=1` or
  the bench script's `-Switches`.
- **Set `DARNER_CACHE_DIR` in the environment for every run of a build of ours.** The launcher
  records a finished shader preload per `darner.exe`; a newly built exe has none, and without a
  cache folder named in the environment its first start translates all 74,259 of the title's
  shaders before the game (over 15 minutes, past the bench script's limit). With the folder
  named, builds share the cache and a start preloads only when the pipelines are missing.
- `scripts\bench.ps1` starts `darner play` with the diag build, drives the menus into the
  world, copies the data folder for the run (the saves are never written) and puts a summary in
  `D:\darner-data\bench\<time>-<label>`. It takes over the screen for about four minutes.
- The baseline of 2026-12-05 (plain Darner at `75441c1b5`, three runs): medians of 31.8, 38.2
  and 32.7 ms a frame, 43 to 45 ms in the band of 4,500 to 7,000 draws. A change counts when it
  moves the median by more than that spread.
- In the title: F1 the menu, F3 the stats panel, F7 and F8 flush textures, F9 captures a frame.
- `docs/replay.md` is how a diag build records a frame and `darner replay` runs it again;
  `docs/dlss.md` is DLSS and frame generation.

## Where things are

- `docs/carried-over.md`: what of the old tree is carried over, what Darner already has, what is
  left at the tag, and which of our fixes are Darner's bugs.
- `docs/switch-values.md`: the 441 switches both trees read, with the value a run got in each.
- `C:\Users\janpa\Documents\Darner`: an untouched clone at `75441c1b5`, the reference for
  comparisons. Do not change it.
- The old tree: `git show before-darner:<path>` (its paths begin `crates/victory-*`).

## Commit messages

Plain-language sentences describing the behaviour change and the switch that controls it, if
there is one; the source as above. A message ends by saying what was not done ("Not built,
tested or played").
