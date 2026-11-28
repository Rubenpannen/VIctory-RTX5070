<div align="center">

# VIctory · RTX 5070

**An Xbox Series title, running natively on Windows, tuned for one graphics card.**

![Target](https://img.shields.io/badge/target-30_fps_%40_1440p-76B900?style=for-the-badge)
![GPU](https://img.shields.io/badge/GeForce-RTX_5070_12_GB-76B900?style=for-the-badge&logo=nvidia&logoColor=white)
![Status](https://img.shields.io/badge/status-work_in_progress-orange?style=for-the-badge)

![Rust](https://img.shields.io/badge/Rust-pinned_toolchain-000000?style=flat-square&logo=rust&logoColor=white)
![Platform](https://img.shields.io/badge/Windows-x64-0078D4?style=flat-square)
![Direct3D](https://img.shields.io/badge/Direct3D-12-5E5E5E?style=flat-square)
![License](https://img.shields.io/badge/license-GPL--3.0--or--later-blue?style=flat-square)

[The goal](#the-goal) · [Lineage](#lineage) · [The machine](#the-machine) · [Quick start](#how-to-run-it) · [Switches](#switches) · [License](#license)

</div>

---

VIctory is a compatibility layer: it runs an Xbox Series title's code unchanged
inside a Windows process and supplies the console underneath it, from files the
user supplies. This fork takes that work and tunes it for a single PC.

> [!IMPORTANT]
> **This repository contains no game files, code or assets.** You need your own
> copy of the game. It is not affiliated with or endorsed by the game's developer
> or publisher.

## The goal

<div align="center">

### A stable 30 fps at 2560x1440

</div>

That is the one thing this fork is for. It is not there yet.

## Lineage

This is a tree of other people's work with more on top.

```mermaid
flowchart LR
    A["<b>VIctory</b><br/>Marvisak and contributors"] --> B["<b>victory-fork</b><br/>fxceless"]
    B --> C["<b>VIctory-7900XTX</b><br/>avatarmanz"]
    C --> D["<b>VIctory-RTX5070</b><br/>this repository"]
    E["<b>VIctory-NVIDIA</b><br/>trustno1-coder"] -. ported by hand .-> D
    style D stroke:#76B900,stroke-width:3px
```

| Project | What it is |
|---|---|
| **[VIctory](https://github.com/Marvisak/VIctory)** | The original, by Marvisak and its contributors |
| **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)** | A fork of VIctory, with the pull requests it carries |
| **avatarmanz/VIctory-7900XTX** | A fork of that one, tuned for speed on an AMD Radeon RX 7900 XTX. This repository started from it; it is no longer on GitHub |
| **[trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)** | Another fork for NVIDIA cards, and the main source of the fixes and speed work ported here by hand |

Work taken from other forks is credited where it lands: each such commit names
the commit it came from and its author.

## The machine

Defaults and measurements are of this PC.

| | |
|---|---|
| **GPU** | NVIDIA GeForce RTX 5070, 12 GB |
| **CPU** | AMD Ryzen 9 5900X (12 cores, 24 threads) |
| **Memory** | 64 GB |
| **System** | Windows 11 |
| **Output** | 2560x1440 |

> [!NOTE]
> It may run on other hardware, but nothing here is tested or tuned for it.

## How to run it

**You need:** Rust (the toolchain is pinned), the MSVC build tools, and your own
dump of the title.

```powershell
git clone https://github.com/Rubenpannen/VIctory-RTX5070
cd VIctory-RTX5070
copy victory.example.toml victory.toml      # then set your paths, outside this folder
cargo build --locked --profile diag -p victory --features diagnostics
scripts\play.ps1 -Exe <path of your copy's executable>
```

| | |
|---|---|
| `scripts\play.ps1 -Safe` | Leaves out the newest switches; try it first when something is wrong |
| <kbd>F1</kbd> | The settings menu, in the title |
| <kbd>F3</kbd> | The stats panel, in the title |

More commands are in [docs/README-fxceless.md](docs/README-fxceless.md).

## Switches

Nearly everything this fork does can be turned on, off or tuned with a
`VICTORY_*` environment variable, so that a change can be compared with the way
it was before.

**[SWITCHES.md](SWITCHES.md)** is the table of all of them:

- what each switch does
- its default, and the values it takes
- whether `scripts\play.ps1` sets it
- whether it exists only in a diagnostics build

`scripts\play.ps1` sets the ones this fork is played with. Add or override any
with `-More`:

```powershell
scripts\play.ps1 -Exe <path of your copy's executable> -More @{VICTORY_ALIAS_COPY='0'}
```

> [!TIP]
> The table is kept by hand. Where it and the comment where a switch is read
> disagree, the comment is right.

## License

GPL-3.0-or-later, as VIctory. See [LICENSE](LICENSE).

---

<div align="center">
<sub>Built on the work of the VIctory community · made with <a href="https://claude.com/claude-code">Claude Code</a></sub>
</div>
