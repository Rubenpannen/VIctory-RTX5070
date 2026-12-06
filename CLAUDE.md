# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

This repository is **Darner** (github.com/tyr0nsur/Darner, a compatibility layer that runs an
Xbox Series title's x86-64 code unchanged inside a Windows process and supplies the console
around it) with this fork's own additions on top. Until 2026-12-05 it held a tree of its own
(VIctory-RTX5070, crates `victory-*`, switches `VICTORY_*`); that tree is at the tag
`before-darner`. On 2026-12-05 Darner's tree at `75441c1b5` was merged in with its history, by
the owner's decision, and the code keeps Darner's names: crates `darner-*`, switches `DARNER_*`,
`darner.exe`. On 2026-12-06 Darner's `main` at `ded06d9aa` was merged in the ordinary way
(Darner's `main` had been force-pushed onto another code base, CNF, for about three hours the
night before, and back again: before any merge, `git fetch darner` and
`git reflog show darner/main`, and name the commit, not only the branch). The fork is tuned for
one PC (GeForce RTX 5070 with 12 GB; the goal is a stable 30 fps at 2560x1440 with hardware ray
tracing on).

**`AGENTS.md` is Darner's own description of its code** (architecture, directories, commands,
conventions, testing): read it for anything about how the code is laid out. Where it and this
file differ, this file wins. Its sections "The roadmap: what to work on", "What to work on: open
issues" and "Issues and pull requests" do not apply here: never claim or queue for a task, and
never open, comment on or close an issue or pull request on Darner's repositories. The owner
sends fixes upstream themself; `docs/carried-over.md` marks which of our changes are Darner's
bugs.

## Rule #1: the asset policy

**Nothing from the game is ever committed** (no assets, shader dumps, disassembly, extracted
tables, screenshots, logs with game data); `docs/asset-policy.md` is the authority. The rule is
kept by hand: this fork has no automatic check since 2026-12-06 (see below). The one place in the tree that may hold such material is the git-ignored `assets\`
folder in the repo root: by the owner's decision of 2026-11-29, whatever of the game the work
needs may be put there, without asking. Nothing in it is ever added to git (no `git add -f`).

**One kind of material may be committed since 2026-12-06 (owner's decision): the title's shader
programs in translated form**, that is HLSL made by translating or decompiling them, whoever
made the translation. Darner's are under `reference/larp/shaders/replace/`; our own may be
committed too. Shader dumps as the title ships them, and everything else above, stay out.

- Game, cache and data paths come from `darner.toml` (git-ignored, from `darner.example.toml`) or
  `DARNER_GAME_DIR` / `DARNER_CACHE_DIR` / `DARNER_DATA_DIR` / `DARNER_HOME`, and lie outside the
  repo. Here: the game in `D:\Games\GTA6.Xbox.v1.0.2.1`, cache and data under `D:\darner-data`.
  `D:\victory-data` is the old tree's data (its saves are the originals: never write there).
- **Darner's automatic check is gone from this fork** (owner's decision of 2026-12-06): the
  `xtask` crate (`cargo xtask policy`, `cargo xtask install-hooks`), its tests, the pre-commit
  hook in `.githooks/` and the `xtask` alias in `.cargo/config.toml` were deleted. `AGENTS.md`,
  `docs/asset-policy.md` and comments in Darner's code still name them: those lines do not apply
  here. At a merge of `darner/main`, Darner's changes to `xtask/`, `.githooks/` and
  `.cargo/config.toml` are conflicts that are settled by deleting the files again, and the
  workspace's member list in `Cargo.toml` stays without `xtask`. The run-time refusal of paths
  inside the repo (`darner_core::ensure_outside_repo`) is untouched.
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
```

- Tests are run by name, the new or changed ones; the whole suite only when asked. Two need
  features to mean anything: `darner-gpu`'s `the_key_a_preload_list_is_made_under_follows_the_switches`
  fails without `--features "diagnostics darner-shader/diagnostics"`, and `darner-loader`'s
  `memdiff` and `stacks` tests exist only with `--features diagnostics`.
- Both clippy commands pass and the workspace builds without a warning (2026-12-06, after 25
  findings in Darner's code were fixed here; `docs/carried-over.md`, "The merge of 2026-12-06").
  Keep it so: after a merge of `darner/main`, new findings in Darner's code are fixed the same
  way, smallest change, and listed there.
- The whole suite, when asked for, is CI's two commands (`.github/workflows/ci.yml`) with
  `DARNER_DXIL` set. `darner-shader`'s `oracle64::legacy_mul_forms_are_exact` walks every 32-bit
  float and takes about 28 minutes in a debug build, at one full core: it is not hung.
- Shader tests validate DXIL with `dxil.dll`; `DARNER_DXIL` names it (this PC's `VICTORY_DXIL`
  is taken over by the launcher only, so set `DARNER_DXIL` for `cargo test`).
- The diag build takes about 6 minutes from nothing. It needs the C++ compiler of Visual Studio:
  `darner-gpu`'s `build.rs` compiles D3D12MA (`crates/darner-gpu/d3d12ma/`) through the `cc` crate.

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
- Bench runs are with hardware ray tracing on, which is what the goal is about (owner,
  2026-12-06), and are started like this:
  - with Windows PowerShell 5.1, `powershell.exe -NoProfile -File .\scripts\bench.ps1 ...`
    (under PowerShell 7 the script stops at once on `System.Drawing.Bitmap`);
  - with `DARNER_HOME=D:\darner-data\bench-home`. Its own `darner-settings.txt` holds
    `DARNER_MENU_RT=hardware` (the script's `-RayTracing on` is the software path instead);
  - `D:\darner-data\darner-settings.txt` is the owner's F1 menu file. The script stops when its
    choices differ from the run's. Never edit or move it.
- The baseline of 2026-12-05 (plain Darner at `75441c1b5`, three runs): medians of 31.8, 38.2
  and 32.7 ms a frame, 43 to 45 ms in the band of 4,500 to 7,000 draws. A change counts when it
  moves the median by more than that spread.
- The baseline with hardware ray tracing, 2026-12-06, two runs each way (the owner asked for
  two, not three, that day): before the merge of Darner's `main` medians of 26.5 and 28.6 fps
  (37.7 and 35.1 ms a frame), after it 26.9 and 27.3 fps (37.5 and 36.7 ms); 1 % lows of 11.1
  to 12.7 fps. The numbers of 2026-12-05 above are with rays off and are not comparable.
- In the title: F1 the menu, F3 the stats panel, F7 and F8 flush textures, F9 captures a frame.
- `docs/replay.md` is how a diag build records a frame and `darner replay` runs it again;
  `docs/dlss.md` is DLSS and frame generation.

## Where things are

- `docs/carried-over.md`: what of the old tree is carried over, what Darner already has, what is
  left at the tag, and which of our fixes are Darner's bugs.
- `docs/switch-values.md`: the 441 switches both trees read, with the value a run got in each.
- Darner as it is now: `git show darner/main:<path>` after a `git fetch darner`.
- `C:\Users\janpa\Documents\Darner`: an untouched clone at `75441c1b5`, the tree first merged
  (2026-12-05). Do not change it.
- `reference/larp/`: Darner's read-only copy of larp v1.1.0 (CNF), which it ports from. Never
  built or run. `docs/upstream-cnf-comparison.md` compares CNF with the tree of `75441c1b5`.
- The old tree: `git show before-darner:<path>` (its paths begin `crates/victory-*`).

## Commit messages

Plain-language sentences describing the behaviour change and the switch that controls it, if
there is one; the source as above. A message ends by saying what was not done ("Not built,
tested or played").
