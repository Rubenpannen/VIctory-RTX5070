# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

This repository is **larp** (github.com/larpcity/larp, formerly github.com/gamingwithhomie/larp,
which still leads to the same repository; the "Community Enhanced Fork": a
compatibility layer that runs an Xbox Series title's x86-64 code unchanged inside a Windows
process and supplies the console around it) with this fork's own additions on top. On
2026-12-06 larp's release `v1.1.12` (commit `0890fd3009923a129944a3ae8eff21adc47c72c7`) was
merged in with its history, by the owner's decision, and the code keeps larp's names: crates
`larp-*`, switches `LARP_*`, `larp.exe`. Later the same day larp's `main` as it stood was
merged, again by the owner's decision: commit `56e8ad001364c9a73f36d90db61b56c558f78ed6`, 72
commits past `v1.1.12` and 7 past the release `v1.2.0` (`05e5f00aa226cfe34a59321f898fce24e9fbbc67`;
those 7 touch neither the translator nor the replacement shaders). On 2026-12-07 `main` was
merged once more, at the owner's word: commit `17ded0064dbada860b19ea109546745100a0a7b8`, 136
commits past `56e8ad00`, with no file under `shaders/replace/` changed; and later that day
again: commit `54c5a3de1be8bd8ff9399e6b21709ff879048694`, 32 commits past `17ded006`, which
changed neither the translator nor `shaders/replace/` and made mimalloc the global allocator
of `larp.exe`; and once more: commit `5807999432e8636aa619180ee2defe1999cb8c0e`, 2 commits
past `54c5a3de`, which changed only `larp-gpu` (pipeline making and the present path, with a
warm manifest) and no translator file; and in the evening once more: commit
`7c24b49b3ecb252393a9cce9dc21b18e5b36b869`, 11 commits past `58079994`, fixes, tests and
speed work in `apps/larp`, `larp-gpu`, `larp-hle`, `larp-game` and `larp-loader`, with no
translator file, `shader_cache.rs`, file under `shaders/replace/` or Cargo file changed (the
shader cache is kept). Two more merges of `main` followed that evening
(`543890bae` at larp's `f243a15a8f955f5ee025acf6683884f8bec4553b` and `9ceba31d5` at larp's
`e8ab3cf4e9825cf5262eda311b1053cd1faa5967`; `refs/larp/pin` was not moved on this PC for
either), and on 2026-12-08 `main` was merged again at the
owner's word: commit `cb5d7f63daea6511946979887c7ffceb70fa6669`, 11 commits past `e8ab3cf4`,
fixes in `apps/larp`, `larp-gpu` and `larp-hle` and the taking back of `LARP_HOST_FLOAT`,
which changed four translator files and `shader_cache.rs` (the shader cache is emptied) and
no file under `shaders/replace/` or Cargo file; and later that day once more: commit
`06c7b8573e2062678a3f8ee3e463ee9abffc2d48`, 30 commits past `cb5d7f63`, fixes and additions
in `apps/larp`, `larp-core`, `larp-game`, `larp-gpu`, `larp-hle`, `larp-loader`, `larp-pe` and
`larp-pipeline`, with no translator file, `shader_cache.rs`, file under `shaders/replace/` or
Cargo file changed (the shader cache is kept); and once more: commit
`7e484178ec24da37b356003503a1a73b6405e6aa`, 1 commit past `06c7b857`, a test of `larp-gpu`
only (`copyback/readbacks/tests.rs`; the shader cache is kept). The merge `a078980fb` then
brought larp's `a832093c05da0d8dd28c70ad0251b0569ab690c3`, 2 commits past `7e484178`
(`refs/larp/pin` was not moved on this PC for it or the two before it), and later on
2026-12-08 `main` was merged again at the owner's word: commit
`447b9cb12d82df989f1f4181709ff635d5ddc605`, 3 commits past `a832093c`, in `larp-gpu`
(`pipeline/samplers.rs`), `larp-hle` (`dstorage.rs`) and the translator's table of rules by
hash `emit/by_hash/whole.rs` with a test of it; that table is not in the shader cache's key
(the cache is kept; a program whose rules changed is translated again), and no file under
`shaders/replace/` or Cargo file changed. On 2026-12-09 `main` was merged again at the
owner's word: commit `038c34ec15f6b2d7be508ca55ac2107bce38ffdd`, 3 commits past `447b9cb1`:
in `larp-gpu` descriptor stage tables swept incrementally outside the submit lock
(`descriptor/stage.rs`, `host.rs`, `draw.rs`), in `larp-hle` the Classic PC aircraft throttle
on W and S (`gameinput/mouse.rs`, `vehicle.rs`), and in the translator a fix for black and
flickering objects on NVIDIA (every user-data read of a graphics stage adds a dword the host
sets to 0, `USER_ZERO`; whether the host is NVIDIA's is part of the shader cache's and the
pipeline manifest's keys). It changed six files `larp_shader::sources()` lists and
`shader_cache.rs` (the shader cache is emptied) and no file under `shaders/replace/` or
Cargo file. Later on 2026-12-09 `main` was merged again at the owner's word: commit
`6e833784677f63b6cc14929ffa0549d13ed94630`, 79 commits past `038c34ec`, fixes and speed work in
`apps/larp`, `larp-core`, `larp-formats`, `larp-game`, `larp-gpu`, `larp-hle`, `larp-loader`
and the translator (among them `LARP_HOST_FLOAT` brought back, a CFG simplification pass, and
the translator's files split into three lists, below), larp's CI, docs and tools. It changed
translator files and `shader_cache.rs` (the shader cache is emptied) and no file under
`shaders/replace/` or Cargo file. On 2026-12-10 `main` was merged again at the owner's word:
commit `fc8f8a8a69b2150c5434b00782b773370a13fdd3`, 116 commits past `6e833784`, fixes and
speed work in `apps/larp`, `larp-core`, `larp-formats`, `larp-game`, `larp-gpu`, `larp-hle`,
`larp-loader` and `larp-pe`, larp's docs, locales and tools, with no file of `larp-shader`,
`shader_cache.rs`, file under `shaders/replace/` or Cargo file changed (the shader cache is
kept). Two pieces of ours yielded to larp's own fixes of the same thing (the names of quality
levels 4 and 5, and `zip-logs`' pipelines folder: `docs/carried-over.md`). On top of it,
larp's open pull requests 1257, the `windows` crates at 0.101, at `abd50c11`, and 1327, a
`.env` file for `larp.exe`, at `8a18e5d3`, are merged at the owner's word of 2026-12-10, and
later that day nine more judged low risk: 5307, 5011, 5003, 4909, 4927, 995, 2079, 664 and
3863, each at its head, none of them changing the translator, `shader_cache.rs` or a Cargo
file, and 5119 at its head behind a switch of this fork's (taken out again in favour of 3662's
way, at the owner's word),
and six more at the owner's word, with their reviews' open points settled here: 4059, 3825
(which empties the shader cache), 1663, 2910 (`LARP_ANISO_16`), 3571 (its hold behind this
fork's `LARP_PC_HEAP_HOLD`) and 3662 with cuda-cat's fixes (`LARP_UPLOAD_SINGLEFLIGHT`,
`LARP_UPLOAD_AHEAD`, `LARP_COPIES_PLACED`), every new switch off by default
(`docs/carried-over.md`, "larp's open pull requests merged here", names their heads). Later on
2026-12-10 `main` was merged again at the owner's word: commit
`712074ef150fc6a457d37fbbe9cd6d59f17f89aa`, 47 commits past `fc8f8a8a`, fixes, tests and
speed work in `apps/larp`, `larp-core`, `larp-formats`, `larp-gpu`, `larp-hle`, `larp-loader`
and `larp-pe`, larp's docs and locales, with no file of `larp-shader`, `shader_cache.rs`, file
under `shaders/replace/` or Cargo file changed (the shader cache is kept); its pacer for
frame generation on a single graphics queue (`LARP_FG_MIDFRAME`, for Wine) is taken out
again, at the owner's word to filter out AMD GPU and Linux code (`docs/carried-over.md`).
On 2026-12-11 `main` was merged again at the owner's word: commit
`ee93df2d4dcd42df5baaa34c8d1deb0702b2d124`, 442 commits past `712074ef` (larp's release
v1.3.1 among them), fixes, features and speed work across the workspace and the translator. It
changed translator files (the shader cache is emptied) and files under `shaders/replace/`, and
no Cargo file. larp had merged six of the pull requests merged here itself (5119 among them,
taken out again); 1663 and 995 yielded to larp's own solutions. At the owner's word to filter
out AMD GPU and Linux code, its Linux scripts, Nix files and Linux CI jobs, its packing of host
copies on AMD cards (`LARP_PACK_COPIES`) and four Wine-only pieces are taken out
(`docs/carried-over.md`). Later that day `main` was merged once more: commit
`2447376c3800e553599b5b6ec4f2ad8c5fa2e3d9`, 26 commits past `ee93df2d`, fixes and speed work in
`apps/larp`, `larp-core`, `larp-formats` (an AVX2 BCPack decoder), `larp-gpu`, `larp-hle`,
`larp-loader` and the translator (the shader cache is emptied), with no Cargo file changed. It
joined two merges of the day made on two PCs: the one of `ee93df2d` stands as it was made, the
other (`4b3308499`, of `2447376c` unfiltered and with 5119 in) is in the history only. That
commit is **the pin** now:
`refs/larp/pin` names it, and `git diff --stat refs/larp/pin HEAD` lists what is ours.
`refs/larp/pin` is a local ref and does not come with a clone of `origin`: in a new
clone add the remote `larp` and set it again (`git update-ref refs/larp/pin <the hash above>`).
Before larp the repository held two other trees, both still reachable:

- until 2026-12-05 a tree of its own (VIctory-RTX5070, crates `victory-*`): the tag
  `before-darner`;
- on 2026-12-05 and 06 Darner (github.com/tyr0nsur/Darner, crates `darner-*`) with 15 commits
  of ours on top: the tag `before-larp`.

The fork is tuned for one PC (GeForce RTX 5070 with 12 GB; the goal is a stable 30 fps at
2560x1440 with hardware ray tracing, which larp always has on).

**larp's own description of itself** is `README.md`, `CONTRIBUTING.md` and `docs\`
(`docs/environment-variables.md` lists every command of `larp.exe` and every `LARP_*` switch).
Where they and this file differ, this file wins. `CONTRIBUTING.md`'s rules for pull requests
do not apply here: this fork prepares none. **Never open, comment on or close an issue or pull
request on larp's repositories.**

## Rule #1: the asset policy

**Nothing from the game is ever committed** (no assets, shader dumps, disassembly, extracted
tables, screenshots, logs with game data). The rule is kept by hand: there is no automatic
check. The one place in the tree that may hold such material is the git-ignored `assets\`
folder in the repo root: by the owner's decision of 2026-11-29, whatever of the game the work
needs may be put there, without asking. Nothing in it is ever added to git (no `git add -f`).

**One kind of material may be committed since 2026-12-06 (owner's decision): the title's shader
programs in translated form**, that is HLSL made by translating or decompiling them, whoever
made the translation. larp's are under `shaders/replace/`; our own may be committed too. Shader
dumps as the title ships them, and everything else above, stay out.

- **`origin` is a public repository.** Files are added to git by name, never with
  `git add -A` or `git add .`.
- `.gitignore` is larp's two lines followed by this fork's block (marked as ours in the file).
  This PC's own files are also named in `.git/info/exclude`.
- larp's own guard is the file `.larp-root` in the repo root: its tools refuse to write
  game-derived output (caches, prepared images, logs) anywhere below a folder that holds it. So
  the game, the cache, the data and the logs lie outside the repo:
  - the game: `D:\Games\GTA6.Xbox.v1.0.2.1`;
  - `D:\Larp`: the folder the title is run from, **built from this repo** (below): our exe
    and replacement shaders, the repo's own launchers and NVIDIA's DLSS files, with its
    `cache\`, `data\` and `logs\` inside. Nothing in it comes from a release of larp: the
    owner removed the downloaded release folders on 2026-12-07 ("i said to work from this
    repo") and builds the folder themself;
  - `D:\darner-data`: the Darner tree's cache, data and bench runs;
  - `D:\victory-data`: the first tree's data. Its saves are the originals: never write there.
- Tests that need real game files take paths from env vars and skip when unset; they assert on
  properties, never snapshots.

## What is larp's and what is ours

- **larp's code keeps larp's layout and conventions.** Do not move, rename or reformat it:
  every needless difference is a conflict at the next merge. larp's tree is not rustfmt-clean
  (`cargo fmt --all --check` at `v1.1.12`: 4,990 places), so never run `cargo fmt` over it; format
  only new files of ours (`rustfmt --edition 2024 <file>`) and, in larp's files, only the lines
  we add.
- **Updates are a merge of one named commit of larp's, a release unless the owner says
  otherwise.** larp's `main` moves by about 250 commits a day, and an upstream branch can be
  rewritten (Darner's was). A release's tag is fetched into a ref of ours and its hash is
  compared with the one the release names, before anything is merged:

  ```powershell
  git fetch larp --no-tags "+refs/tags/<tag>:refs/larp/next"   # no tag of larp's is made here: their names can meet ours
  git rev-parse "refs/larp/next^{commit}"                      # must be the release's commit
  git fetch larp --no-tags                                     # the branches, for reading
  git merge --no-commit --no-ff refs/larp/next
  ```

  When the owner asks for `main` as it stands (they did on 2026-12-06, "just merge the latest
  main commit", and four times again on 2026-12-07), the commit is still named by its full hash, after
  `git merge-base --is-ancestor refs/larp/pin larp/main` has shown that `main` was not
  rewritten. Before the merge commit is made: larp-shader's tests, the line-ending check below
  and `cargo metadata --locked`; and a look at whether larp changed a place a piece of ours
  touches (`docs/carried-over.md`): where larp fixed it itself, ours yields. After it:
  `git update-ref refs/larp/pin <the merged commit>`, and the new pin's hash goes into the
  commit message and into this file.
- **No second solution.** Before anything is added or carried over from the earlier trees, look
  for larp's counterpart by concept, not by name. Where larp has one, ours is not put beside it:
  what ours handles that larp's does not (a case, a guard, a fix, a test) goes into larp's
  solution, under larp's switch and names.
- **This fork's rules apply to what we add:**
  - The source is named in the commit message and in a comment at the code:
    `(from the tree before larp, <commit>)`, with the earlier links of the chain (the first
    tree's commit, the original author) where the earlier comment names them.
  - A fix goes in without a switch. Speed work and features go behind a `LARP_*` switch, off by
    default, documented in a comment where it is read (larp reads each switch directly; it has
    no `switch.rs`). A switch that changes a translation is added to `larp_shader::SWITCHES`
    (`crates/larp-shader/src/lib.rs`), which `crates/larp-gpu/src/shader_cache.rs` hashes into
    the cache key.
  - If larp already reads a name with another meaning, ours gets a different name.
  - `SWITCHES.md` (made with the first switch of ours, `LARP_XASYNC_TIMER`, 2026-12-09) lists
    our own additions only (larp's are in `docs/environment-variables.md`).
  - `docs/carried-over.md` gets a line for every change of ours to larp's code: what it fixes,
    and where it came from.
- **A piece is kept only if it proves itself.** Speed or memory: three runs each way that agree
  beyond the runs' own spread. Picture: the owner sees it in play. A piece that fails is taken
  out again, not left as a dead switch.
- **The shader cache is keyed on a hash of the translator's source.** Since `6e833784` larp
  puts every file of `larp-shader`'s `src\` in exactly one of three lists written by hand in
  `crates/larp-shader/src/lib.rs` (its tests `tests/sources.rs` and
  `tests/sources_completeness.rs` check it): `sources()`, the core, which the key
  (`shader_cache.rs`, `build()`) holds with `shader_cache.rs` itself, the switches of
  `larp_shader::SWITCHES` and facts of the card; `scoped_sources()`, which only the key of the
  programs that reach them takes (`emit::rules_for`); and `aux_sources()`, which no key holds
  (tests, the validator, the host test runner: `emit/buffer_tests.rs` is there now). The
  package version, `Cargo.lock` and the toolchain file are not in it. Every change to a file of
  `sources()` empties the cache, one of `scoped_sources()` the programs that reach it: say so
  with each such change, and the shaders and pipelines are made again in the next run.
  - **Our translator tests go into files listed in `aux_sources()`**, so that editing a test
    does not empty the cache (ours: `emit/image_tests.rs`). Adding a file there changes
    `lib.rs`, and so the key, once.
  - larp's `.gitattributes` keeps the listed files on LF whatever `core.autocrlf` says (it is
    `true` on this PC). Check after a merge:
    `git ls-files --eol crates/larp-shader/src crates/larp-gpu/src/shader_cache.rs` must say
    `w/lf` on every line.

## Commands

Windows only; the toolchain is pinned in `rust-toolchain.toml` (1.98.1). larp's README builds
with `RUSTUP_TOOLCHAIN=stable` instead; here the pinned file is used and that variable is not
set. Builds may be made without asking (owner, 2026-12-05); commits are asked for first and go
to main. `main` is pushed to `origin` only when the owner asks for it (owner, 2026-12-07), and
only as a fast-forward, after a look that nothing of the game is in what goes out.

```powershell
cargo build --locked --profile diag -p larp --features diagnostics    # target\diag\larp.exe
cargo build --locked --release -p larp                                # target\release\larp.exe
$env:LARP_DXIL='C:\Tools\dxc\bin\x64\dxil.dll'; cargo test -p larp-shader --lib --locked <name> -- --test-threads=1   # one test by name
```

- Tests are run by name, the new or changed ones; a crate's or the whole suite only when asked.
  larp's own three commands (its CI's and `CONTRIBUTING.md`'s) are `cargo test --workspace`,
  `cargo check --workspace --features diagnostics` and `cargo build --release -p larp`.
- **The DXIL validator is always `C:\Tools\dxc\bin\x64\dxil.dll`** (owner, 2026-12-06), named
  through `LARP_DXIL` in the same command as every `cargo test` that touches shaders and every
  `larp translate --validate`. Without the variable larp takes the newest `dxil.dll` of the
  Windows SDK (`Validator::default_path`), which this PC has since SDK 10.0.28000.0 and which
  is not the one to use.
- larp's translator tests that run programs (`emit/buffer_tests.rs`) run them on the card and
  on WARP, one at a time: hence `--test-threads=1`.
- Both builds succeed (2026-12-06, at `v1.1.12` and again at `56e8ad00`: release about 3 min
  with the dependencies already built, diag about 1 min 30 s after it) with one warning,
  in larp's own code: the field `renamed` is never read (`larp`). larp renamed the field
  `_renamed` in the `main` merged on 2026-12-07. At `17ded006` the diag build succeeds with
  no warning (2026-12-07: 3 min 40 s, with no release build made before it); the release
  build has not been made there. At `54c5a3de` the diag build succeeds with no
  warning too (2026-12-07: 3 min 27 s); the release build has not been made there. Neither
  build was made at `58079994`. At `7c24b49b` the diag build succeeds with no
  warning (2026-12-07: 1 min 28 s, the dependencies already built); the release build has
  not been made there. At `cb5d7f63` the diag build succeeds with no warning
  (2026-12-08: 2 min 00 s); the release build has not been made there. Neither build was
  made at `06c7b857` or at `7e484178`. At `447b9cb1` the diag build succeeds with
  no warning (2026-12-08: 1 min 37 s, the dependencies already built); the release build
  has not been made there. At `038c34ec` the diag build succeeds with no warning
  (2026-12-09: 1 min 34 s, the dependencies already built); the release build has not been
  made there. At `6e833784` the diag build succeeds with no warning (2026-12-09:
  1 min 25 s, after both clippy commands); the release build has not been made there. At the
  pin `fc8f8a8a` both builds succeed with no warning (2026-12-10, after both clippy commands:
  diag 1 min 29 s, then release 57 s), and again with pull requests 1257 and 1327 merged on
  top (diag 1 min 44 s, release 1 min 03 s). At the pin `ee93df2d` both builds succeed with no
  warning (2026-12-11, after both clippy commands: diag 4 min 33 s, then release 4 min 48 s).
- `cargo test -p larp-loader` alone does not compile its tests (larp's, seen 2026-12-10):
  `detour.rs`' test takes `CreateFileMappingW`, which needs `windows-sys`' `Win32_Security`,
  a feature only other crates of the workspace turn on. Name another package with it
  (`-p larp-loader -p larp-hle`) and the features are unified, as in larp's `--workspace` run.
- The build needs the C++ compiler of Visual Studio (`larp-gpu`'s `build.rs` compiles D3D12MA
  through the `cc` crate) and dxc: `apps/larp/build.rs` compiles the replacement shaders of
  `shaders/replace/` into `target\shader-replace\`. It takes the dxc that `DXC` names, else the
  newest Windows SDK's: build with `$env:DXC='C:\Tools\dxc\bin\x64\dxc.exe'`, the same folder
  as the validator.
- **The replacement shaders an exe runs with are the ones this repo's build compiles**
  (`target\shader-replace\`), so they always match the tree; no release's folder is needed.
  larp reads them without complaint (the archive pass of 2026-12-06 with that folder: 86
  usable, none refused). They are not byte for byte what a release ships: against `v1.1.12`
  every file differed (the `.views` and `.interface` files only by line endings:
  `shaders/replace` is checked out with CRLF here), and the shipped folder had three files the
  tagged source does not make. Why the compiled files differ is not found out.
- **The run folder `D:\Larp` is built from the repo by `scripts\make-larp-folder.ps1`**
  (ours; owner, 2026-12-07), from the repo's root and not while the title runs:

  ```powershell
  .\scripts\make-larp-folder.ps1           # fills D:\Larp from the release build that is there
  .\scripts\make-larp-folder.ps1 -Build    # builds the release exe first
  ```

  It copies `target\release\larp.exe` and `target\shader-replace` into the folder's `bin\`,
  larp's launchers from `docs/launchers`, NVIDIA's DLSS files from where they lie on this PC
  and Microsoft's Direct3D 12 runtime (below), and writes `game-dir.txt`; `-Folder`,
  `-GameDir` and `-DlssFrom` name other places. It
  leaves the folder's `cache\`, `data\` and `logs\` alone, refuses a folder inside the repo
  and a folder whose title is running, and says when the code is newer than the exe. Run it
  again after every build. An exe is not started from `target\` itself: it looks for
  `shader-replace` beside itself or two folders up, not in `target\`. Not in the folder:
  AMD's FSR files (`bin\fsr`).
- **Microsoft's Direct3D 12 runtime is the one part of the folder that is fetched.** The
  script gets the package `Microsoft.Direct3D.D3D12` 1.620.2 from nuget.org the first time
  (33 MB) and keeps `D3D12Core.dll` and `d3d12SDKLayers.dll` in `bin\D3D12`, checked against
  the hashes it carries and against Microsoft's signature; `-NoD3D12` leaves it out. larp is
  written for that runtime (`apps/larp/src/agility.rs`). Without it larp uses Windows' own
  and says so at each start ("asking Windows for SDK version 616"), and its log then reads
  `byteviews ... supported=false`: a buffer view ending past a buffer's first 4 GiB then
  removes the device (`crates/larp-gpu/src/byteviews.rs`).
- larp's launchers pipe the exe's log through Windows PowerShell, which shows the first line
  as a red `NativeCommandError` block and breaks the lines after it oddly. It is not an error.
- **Both clippy commands pass with warnings as errors** (since 2026-12-06, owner's word; larp
  itself does not run clippy, and its 108 warnings were dealt with here: `docs/carried-over.md`,
  "Clippy"):

  ```powershell
  cargo clippy --workspace --all-targets --locked -- -D warnings
  cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
  ```

  Keep it so: after a merge of larp, new findings in larp's code are settled the same way,
  smallest change, an `#[allow(...)]` at the item where the fix would change larp's design.
  The clean-up touched 54 of larp's files, so merges can conflict there: take larp's lines
  and run clippy again.
- **The packages are at their newest releases since 2026-12-06** (owner's word), the `windows`
  crates at 0.101 among them: `docs/carried-over.md`, "Package versions", says which, what
  larp's code needed for it and what was left pinned. `Cargo.toml` and `Cargo.lock` differ
  from larp's for it.
- In Git Bash, `git show <ref>:<path>` with a ref that has slashes (`refs/larp/pin:README.md`)
  needs `MSYS_NO_PATHCONV=1` in front, or the argument is rewritten as a Windows path.

Running:

```powershell
& D:\Larp\5-Play-SeriesX-Gamepad-PS.bat    # the title as a Series X, a pad with PlayStation prompts
```

- The launchers are larp's own templates, `docs/launchers/` (its `README.md` says what each
  sets): `3-` keyboard and mouse, `4-` an Xbox pad, `5-` a PlayStation pad, each for a Series
  S and a Series X. They read the game's folder from `game-dir.txt`, point `LARP_CACHE_DIR`,
  `LARP_DATA_DIR`, `LARP_DLSS_PATH`, `LARP_FSR_PATH` and `LARP_SHADER_REPLACE` at the
  folder's own `cache\`, `data\` and `bin\`, and start `larp.exe`.
- The log is `logs\larp-<profile>-<date>-<time>.log` in the folder, a new one at each start.
  The frame lines are `larp_gpu::host`'s "N fps, N ms/frame (...)" and "times between presents
  over N frames".
- `larp.exe nv-profile --mb 2048` sets the driver's shader heap for `larp.exe` and needs a
  PowerShell started as administrator (from a plain one it fails with
  `NvAPI_DRS_SetSetting failed (-137)`); `larp.exe nv-profile` shows the setting without it.
  The owner set it on 2026-12-06: 2048 MiB.
- Ending the title from a script is not solved: a close request posted to its window (class
  `sgaWindowClass`) ended the process only after 39 seconds and not cleanly (no "window
  closed" line in the log, exit code `0xC000013A`); `CloseMainWindow` did not reach it at all.
  Closed by hand it ends at once.
- The title's output size is the Resolution entry of F10 (`resolution` in `settings.ini`,
  applied at the next start); left at `default` the window was 3840x2160.
- In the title: F10 the menu (upscaler, its mode, frame generation; kept in the package's
  `data\<title id>\settings.ini`), F9 the performance panel, F7 the first-person view.
- The title's saves are in `data\7952987A\saves`, beside `storage\`; larp's README says both
  folders are copied to bring saves over from Darner.

Measuring:

- **There is no baseline on larp yet** (the Darner tree's `scripts\bench.ps1` cannot read
  larp's log).
  Runs are two minutes in the world, the log copied aside, the frame lines summarised with one
  method that is written down with the numbers.
- larp's tools for it (none run here yet): `tools/frame-report/frame_report.py` summarises the
  frame lines of a log between two times; `tools/measure` (pull request 664) runs a scripted
  scene with PresentMon (`Measure-Scene.ps1`, which starts the title: asked for each time),
  alternates arms with the pipeline cache put back (`Invoke-AB.ps1`) and compares them
  (`Compare-Runs.ps1`, `analyze.py`); `LARP_AB` (pull request 2079) flips perf flags within one
  run, read by `tools/ab.py`.
- Since the merge of `ee93df2d` every build compiles a replacement that counts rays
  (`LARP_RT_COUNTS`) both ways, the counting one into `target\shader-replace\rt-counts\`,
  which only a diag build reads (larp's way; this fork's pull request 995 yielded to it). So
  a release and a diag build share the folder, and `make-larp-folder.ps1` copies both.
- The Darner tree's last numbers, for the record only (its diag build, `bench.ps1`, hardware
  ray tracing, two runs): medians of 26.9 and 27.3 fps, 1 % lows of 11 to 13. They are not
  comparable with a hand-played run of larp.

## Where things are

- `docs/carried-over.md`: what of the tree before larp is carried over, what is held back and
  on what condition, and what was left at the tag.
- The pin: `refs/larp/pin`. larp as it is now: `git show larp/main:<path>` after a
  `git fetch larp --no-tags`.
- The Darner tree: `git show before-larp:<path>` (its `CLAUDE.md`, `SWITCHES.md`,
  `docs/carried-over.md` and `scripts\bench.ps1` among them). The remote `darner` is for
  reading only.
- The first tree: `git show before-darner:<path>` (its paths begin `crates/victory-*`).

## Commit messages

Plain-language sentences describing the behaviour change and the switch that controls it, if
there is one; the source as above. A message ends by saying what was not done ("Not built,
tested or played").
