---
name: run-larp
description: Build, smoke-test and check the larp app (the Xbox Series compatibility layer) on Windows. Use when asked to build larp.exe, run or start larp, check that a change still builds and answers, or inspect the title's executable, without starting the title.
---

# Run larp

`larp.exe` (in `apps/larp`) is a CLI that loads an Xbox Series title's executable into its own
process and runs it on host D3D12. The agent path is the smoke script
`.claude/skills/run-larp/smoke.ps1`. It builds the diag binary, checks that the CLI answers,
and runs a read-only `inspect` of the title's executable when one is known. **It never starts
the title.** Paths here are relative to the repo root. Commands are PowerShell on Windows (the
project is `x86_64-pc-windows-msvc` only).

This skill was carried over from the Darner tree on 2026-12-06 (`run-darner` at the tag
`before-larp`) and pointed at larp. The build and the script were run on larp that day; the
times and outputs below are from those runs.

## Prerequisites

- MSVC build tools and the Windows SDK (`dxc.exe`); the Rust toolchain comes from
  `rust-toolchain.toml`.
- A copy of the title, if `inspect` should run: set `LARP_GAME_DIR`. It must be **outside**
  the repo (larp refuses game-derived output below a folder that holds `.larp-root`). larp has
  no settings file of its own: paths come from `LARP_GAME_DIR`, `LARP_CACHE_DIR` and
  `LARP_DATA_DIR`. Without a game folder the smoke script skips `inspect`.

## Build

```powershell
cargo build --locked --profile diag -p larp --features diagnostics
```

This makes `target\diag\larp.exe`. With the dependencies already built it took about 1 min 30 s
to 1 min 40 s, the release build (`cargo build --locked --release -p larp`) between 1 min 20 s
and 3 min; from nothing it is longer (thin LTO), so give it a 10-minute timeout. Set
`$env:DXC='C:\Tools\dxc\bin\x64\dxc.exe'` first: the build compiles the replacement shaders
with dxc and otherwise takes the Windows SDK's. Up to larp's `main` of 2026-12-06 the build
gave one warning (the field `renamed` is never read, `apps/larp/src/host_name.rs`); larp
renamed the field `_renamed` since, and at the pin of 2026-12-07 clippy shows no warning.

## Run (agent path): the smoke script

```powershell
powershell -ExecutionPolicy Bypass -File .claude\skills\run-larp\smoke.ps1 -NoBuild
```

It prints `--version` (`larp 0.1.0`) and `--help`, then `smoke OK` with exit 0; before each it
prints a line about the D3D12 runtime ("asking Windows for SDK version 616"), which is not an
error. Leave out `-NoBuild` to build first. With the title's folder set, it also prints `larp config` and finds the executable from
`<game_dir>\MicrosoftGame.config` for `larp inspect` (PE headers, sections, TLS, imports):

```powershell
$env:LARP_GAME_DIR='D:\Games\GTA6.Xbox.v1.0.2.1'; $o = powershell -ExecutionPolicy Bypass -File .claude\skills\run-larp\smoke.ps1 -NoBuild; "exit $LASTEXITCODE"; $o | Select-Object -Last 3
```

`-Exe <path>` names an executable directly. The script exits 1 and lists the failed steps if
any step fails.

## Starting the title (not covered)

`larp.exe run <title exe> --execute` starts the title; the launchers in `docs/launchers/` show
the values it is started with (see `CLAUDE.md`). It opens a game window and needs the GPU and
many GB of VRAM. An exe started outside a full package folder stops with "no replacement
shaders": it must lie in a `bin\` folder beside `shader-replace\`, `dlss\` and `fsr\`. It is
not run from this skill.

## Gotchas

- **Don't pipe the script into `Select-Object -First N`.** Stopping the pipeline early made
  PowerShell report exit 255 / -1 although every step passed. Capture the output into a
  variable and take `-Last N`, as above.
- `inspect` prints the title's PDB path and section layout: fine for a terminal, but **never
  save that output in the repo** (asset policy).
- In PowerShell strings, `"$var:"` is a parse error (it reads as a drive-qualified variable).
  Write `"${var}:"`.

## Troubleshooting

| Symptom | Fix |
|---|---|
| `Variable reference is not valid. ':' was not followed by a valid variable name character` | `"$name:"` inside a string: use `"${name}:"`. |
| `== inspect skipped: no -Exe and no LARP_GAME_DIR with a MicrosoftGame.config` | Set `LARP_GAME_DIR` or pass `-Exe`. |
| Smoke step output ends early and exit is 255 / -1 | You piped into `Select-Object -First`; capture the output instead. |

## Tests

Tests are run by name (`CLAUDE.md`). They are not part of this skill's verified path.
