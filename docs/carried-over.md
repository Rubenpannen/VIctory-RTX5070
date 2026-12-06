# What of the tree before larp is carried over

This file is this fork's, not larp's. On 2026-12-06 the repository was moved from Darner onto
larp (release `v1.1.12`, commit `0890fd3009923a129944a3ae8eff21adc47c72c7`). The Darner tree
with our 15 commits on top is at the tag `before-larp`; its own `docs/carried-over.md` there
says what had come over from the first tree (tag `before-darner`), and the numbers 1 to 17 used
below are that file's.

The test for what is carried over (the owner, 2026-12-06): it would be a good addition to larp,
that is a fix, a feature or an improvement larp does not have. The pieces live in this fork
only; no pull request is prepared. Each piece is read in larp's code first, goes in as a commit
of its own, and stays only if it proves itself (`CLAUDE.md`).

## Kept

None of these is in the code yet: the merge commit holds larp's tree unchanged.

| # | Piece | From | Where in larp (at `v1.1.12`) | State in larp | Proof before it stays | Status |
|---|---|---|---|---|---|---|
| 1 | An image descriptor tells a null view from a bound one. A bound texture 1, 5, 9... texels wide read as no texture; a null view read as 65,536 wide | `d27344523` at `before-larp`; there from the first tree's `1413c9252` | `crates/larp-shader/src/emit/lower.rs`, `descriptor_data`, image branch (8368 to 8404) | The same code as Darner's before the fix | Tests of the values read, on the card and on WARP; the archive translates to the same lists before and after; larp-shader's own tests still pass; the owner's look | to do |
| 2 | A size query past the view's last level reads sizes of 0, as on the console. D3D12 leaves them undefined there | `d27344523` at `before-larp`; there from the first tree's `5ddac485d` | same file, the image operation 72 (12744 to 12776) | The same code as Darner's before the fix | As 1 | to do |
| 3 | A constant buffer view not on 256 bytes is bound, not left null | `f173adadc` at `before-larp`; there from the first tree's `666217794` | `crates/larp-gpu/src/descriptor/host.rs`, `make`, the `View::Constant` arm (3210) | larp leaves the view null and warns once: "constant view: not on 256 bytes on the host, not made". larp handles such views elsewhere (`draw.rs` `table_constants` and `root_view`: read in the heap view by offset, copied, or filled into the list's scratch memory at submission); the null view is what those leave over | Carried over only if that exact warning shows in a run's log on larp. Then the design is put to the owner before any code, and it extends larp's own path | waits for its gate |

1 and 2 change the translator, so the shader cache is emptied once; they go in together.

One thing no test covers: piece 1 sets bit 20 of dword 1 (the lowest bit of the format field)
for every bound view, where the console has the view's real format code. Title code that reads
the format out of dword 1 would see format 1. It was the same on Darner from `d27344523` on and
nothing was seen there in play.

## Held back, with the condition that brings each in

| Piece | Why held | Where it stands, where to start | Brought in when |
|---|---|---|---|
| The title's `VirtualProtect` through the write watch (`f173adadc`) | The same class of fault exists in larp, but ours was never seen to act, adds a lock on every call, and needs a new kernel32 export in `larp-hle` | `crates/darner-gpu/src/watch.rs` `title_memory_protecting` and `crates/darner-hle/src/modules/xmem.rs` at `before-larp` | A diag run with a temporary count (not committed) shows a protection change over a guarded block |
| The phone camera's photo (`f173adadc`) | larp's copy-back is another design (`copyback/buffers.rs`); ours does not apply, it would be new work. larp's issue 1120 reports black gallery photos | `crates/darner-gpu/src/resource.rs` `linear_target_kind` and `texback.rs` at `before-larp` | The owner takes a photo on larp and it is black, and asks for it |
| The first tree's fixes that never reached Darner (2, 6, 8, 11, 12, 14 to 17) | Not checked against larp's code | The table in `docs/carried-over.md` at `before-larp`. The first step is the pass below | A later pass, one at a time |
| The first translate pass: `larp translate --validate --list` over the whole archive | It lists what larp's translator refuses, which is what the fixes of the row above are set against. Step 5 of the move runs the command anyway | Keep the list in `assets\` (never committed) and set each refused program against the fix that handled it in the first tree | Pieces 1 and 2 are being carried over |
| Darner's own pieces that larp lacks: the frame recorder and `replay`, `DARNER_EXACT64`, the out-of-bounds LDS handling, the water and ambient light without rays, `bench.ps1` and the play launcher | The owner, 2026-12-06: ours now, Darner's later. Not checked against larp's code | The Darner tree at `before-larp` | The owner asks for the pass |
| A measuring script for larp, `bench.ps1`'s counterpart | Without it every comparison is played and summarised by hand, and two measurements are comparable only by luck | larp reads `LARP_INPUT_SCRIPT=<file>` (timed pad presses, `crates/larp-hle/src/modules/gameinput/script.rs`). Wanted: one script that starts `larp.exe` with an input script into the world (not through the release's launcher, which removes every `LARP_*`), discards a warm-up start, runs two minutes, and summarises the frame lines of the log with one written method (median, 1 % low, card memory). The old one is `scripts\bench.ps1` at `before-larp`. If larp merges its pull request 664 (`tools/measure`), use that instead | An input script that reaches the world exists |
| Open case of piece 2: a size query's channel that the texture kind lacks (the height of a 1D texture), asked past the last level | Piece 2 leaves it reading 1; the console's value there is not known, so a test can only pin what the code does | `lower.rs`, operation 72, the `present` table. Start: find a title program that asks it (the `--list` output), then read what the console compiler's code does with the result | Piece 2 is in |
| Open case of piece 3: the title rewrites a constant buffer's memory after its view was made | If piece 3 bound a copy made when the view is made, the copy would go stale and shaders would read old constants, with no message. Our Darner fix relied on `shadow::exact`, which larp does not have | Only matters if piece 3's gate opens. Its design must say how the bytes stay current (larp's `table_constants` fills at submission, which has no such fault) and come with a test | Piece 3's gate opens |
| A second size query that can pass the last level: `lower.rs:13149` | The same class of fault as piece 2: a filtered sample done as texel reads asks `getDimensions` at a rounded level of detail with no clamp to the view's levels | Not from our tree. The right answer is a clamp to the last level, not zeros. The site is read while piece 2 is carried over and the owner is told before the cache is refilled. Any fix changes the translator, so it should land with pieces 1 and 2 | The reading finds that the level can pass the last, and the owner asks for it |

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
