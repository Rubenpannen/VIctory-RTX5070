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
`before-larp`) and pointed at larp. What it says of larp's build time and of the script's
output is not yet seen on larp: correct it after the first build here.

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

This makes `target\diag\larp.exe`. The profile is release code generation with thin LTO, so
run it in the background with a 10-minute timeout.

## Run (agent path): the smoke script

```powershell
powershell -ExecutionPolicy Bypass -File .claude\skills\run-larp\smoke.ps1 -NoBuild
```

It prints `--version` and `--help`, then `smoke OK` with exit 0. Leave out `-NoBuild` to build
first. With the title's folder set, it also prints `larp config` and finds the executable from
`<game_dir>\MicrosoftGame.config` for `larp inspect` (PE headers, sections, TLS, imports):

```powershell
$env:LARP_GAME_DIR='D:\Games\GTA6.Xbox.v1.0.2.1'; $o = powershell -ExecutionPolicy Bypass -File .claude\skills\run-larp\smoke.ps1 -NoBuild; "exit $LASTEXITCODE"; $o | Select-Object -Last 3
```

`-Exe <path>` names an executable directly. The script exits 1 and lists the failed steps if
any step fails.

## Starting the title (not covered)

`larp.exe run <title exe> --execute` starts the title; the release's `bin\launch.ps1` shows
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
