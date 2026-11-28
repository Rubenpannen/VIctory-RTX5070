<div align="center">

<img width="100%" alt="VIctory · RTX 5070" src="https://capsule-render.vercel.app/api?type=waving&height=240&color=0:050805,45:0f3d0a,100:76B900&text=VIctory%20%C2%B7%20RTX%205070&fontColor=ffffff&fontSize=62&fontAlignY=36&desc=an%20Xbox%20Series%20title%2C%20native%20on%20Windows%2C%20tuned%20for%20one%20card&descSize=18&descAlignY=58" />

<img alt="30 fps. 1440p. Stable." src="https://readme-typing-svg.demolab.com?font=JetBrains+Mono&weight=600&size=22&duration=2600&pause=900&color=76B900&center=true&vCenter=true&width=620&height=40&lines=30+fps.+1440p.+Stable.;One+card%3A+GeForce+RTX+5070.;The+title's+code%2C+unchanged." />

<br/>

![Target](https://img.shields.io/badge/TARGET-30_FPS_%40_1440p-76B900?style=for-the-badge&labelColor=0b0f0a)
![GPU](https://img.shields.io/badge/GEFORCE-RTX_5070_·_12_GB-76B900?style=for-the-badge&logo=nvidia&logoColor=76B900&labelColor=0b0f0a)
![Status](https://img.shields.io/badge/STATUS-WORK_IN_PROGRESS-f59e0b?style=for-the-badge&labelColor=0b0f0a)

![Rust](https://img.shields.io/badge/Rust-pinned_toolchain-0b0f0a?style=flat-square&logo=rust&logoColor=white)
![Platform](https://img.shields.io/badge/Windows-x64-0b0f0a?style=flat-square)
![Direct3D](https://img.shields.io/badge/Direct3D-12-0b0f0a?style=flat-square)
![Shaders](https://img.shields.io/badge/shaders-GFX10_→_DXIL-0b0f0a?style=flat-square)
![License](https://img.shields.io/badge/license-GPL--3.0--or--later-0b0f0a?style=flat-square)

**[The goal](#-the-goal)** &nbsp;·&nbsp;
**[Lineage](#-lineage)** &nbsp;·&nbsp;
**[The machine](#-the-machine)** &nbsp;·&nbsp;
**[How it works](#-how-it-works)** &nbsp;·&nbsp;
**[Run it](#-how-to-run-it)** &nbsp;·&nbsp;
**[Switches](#-switches)**

</div>

<br/>

VIctory is a compatibility layer: it runs an Xbox Series title's code unchanged
inside a Windows process and supplies the console underneath it, from files the
user supplies. This fork takes that work and tunes it for a single PC.

> [!IMPORTANT]
> **This repository contains no game files, code or assets.** You need your own
> copy of the game. It is not affiliated with or endorsed by the game's developer
> or publisher.

<br/>

## 🎯 The goal

<div align="center">
<table>
<tr>
<td align="center" width="240">
<h1>30</h1>
<b>frames a second</b><br/>
<sub>the title's own rate</sub>
</td>
<td align="center" width="240">
<h1>1440p</h1>
<b>2560 × 1440</b><br/>
<sub>output size</sub>
</td>
<td align="center" width="240">
<h1>Stable</h1>
<b>no dips, no stutter</b><br/>
<sub>not just a best case</sub>
</td>
</tr>
</table>
</div>

That is the one thing this fork is for. **It is not there yet.**

<br/>

## 🧬 Lineage

This is a tree of other people's work with more on top.

```mermaid
%%{init: {"theme": "base", "themeVariables": {"primaryColor": "#0f1a0c", "primaryTextColor": "#e8f5e0", "primaryBorderColor": "#3d5c2e", "lineColor": "#76B900", "fontFamily": "monospace"}}}%%
flowchart LR
    A["<b>VIctory</b><br/>Marvisak and contributors"] ==> B["<b>victory-fork</b><br/>fxceless"]
    B ==> C["<b>VIctory-7900XTX</b><br/>avatarmanz"]
    C ==> D["<b>VIctory-RTX5070</b><br/>this repository"]
    E["<b>VIctory-NVIDIA</b><br/>trustno1-coder"] -. ported by hand .-> D
    style D fill:#76B900,stroke:#b6f24a,stroke-width:3px,color:#050805
```

| | Project | What it is |
|:-:|---|---|
| **1** | **[VIctory](https://github.com/Marvisak/VIctory)** | The original, by Marvisak and its contributors |
| **2** | **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)** | A fork of VIctory, with the pull requests it carries |
| **3** | **avatarmanz/VIctory-7900XTX** | A fork of that one, tuned for speed on an AMD Radeon RX 7900 XTX. This repository started from it; it is no longer on GitHub |
| **+** | **[trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)** | Another fork for NVIDIA cards, and the main source of the fixes and speed work ported here by hand |

Work taken from other forks is credited where it lands: each such commit names
the commit it came from and its author.

<br/>

## 💻 The machine

Defaults and measurements are of this PC.

<div align="center">
<table>
<tr>
<td align="center" width="180">
<sub>GPU</sub><br/>
<b>GeForce RTX 5070</b><br/>
<sub>12 GB</sub>
</td>
<td align="center" width="180">
<sub>CPU</sub><br/>
<b>Ryzen 9 5900X</b><br/>
<sub>12 cores · 24 threads</sub>
</td>
<td align="center" width="180">
<sub>MEMORY</sub><br/>
<b>64 GB</b><br/>
<sub>RAM</sub>
</td>
<td align="center" width="180">
<sub>SYSTEM</sub><br/>
<b>Windows 11</b><br/>
<sub>2560 × 1440 output</sub>
</td>
</tr>
</table>
</div>

> [!NOTE]
> It may run on other hardware, but nothing here is tested or tuned for it.

<br/>

## 🔧 How it works

The title's x86-64 code runs as it is. Everything it expects of the console is
supplied around it.

```mermaid
%%{init: {"theme": "base", "themeVariables": {"primaryColor": "#0f1a0c", "primaryTextColor": "#e8f5e0", "primaryBorderColor": "#3d5c2e", "lineColor": "#76B900", "fontFamily": "monospace"}}}%%
flowchart LR
    T(["<b>The title</b><br/>its own code, unchanged"])
    L["<b>victory-loader</b><br/>maps and binds the image"]
    H["<b>victory-hle</b><br/>the console's APIs"]
    G["<b>victory-gpu</b><br/>D3D12.X onto host D3D12"]
    S["<b>victory-shader</b><br/>console GPU code to DXIL"]
    C(["<b>RTX 5070</b>"])
    L --> T
    T --> H
    T --> G
    G <--> S
    G ==> C
    style T fill:#1a2b14,stroke:#76B900,stroke-width:2px
    style C fill:#76B900,stroke:#b6f24a,stroke-width:3px,color:#050805
```

<details>
<summary><b>The crates, one line each</b></summary>

<br/>

| Crate | What it does |
|---|---|
| `victory-loader` | Prepares, maps and binds the title's image and its DLLs; installs the crash reporter |
| `victory-hle` | Implements the console's APIs; answers online areas as an offline console |
| `victory-gpu` | Maps the console's graphics objects, command lists and GPU memory onto host Direct3D 12 |
| `victory-shader` | Recompiles the console's GPU code to DXIL |
| `victory-formats` | Texture tiling, BCPack, XMA and Opus |
| `victory-pipeline` | Converters and a content-addressed cache |
| `victory-game` | The one title-specific crate |

</details>

The diagram and the reasons: [docs/architecture.md](docs/architecture.md) and
[docs/findings.md](docs/findings.md).

<br/>

## 🚀 How to run it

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
|:-:|---|
| `scripts\play.ps1 -Safe` | Leaves out the newest switches; try it first when something is wrong |
| <kbd>F1</kbd> | The settings menu, in the title |
| <kbd>F3</kbd> | The stats panel, in the title |

More commands are in [docs/README-fxceless.md](docs/README-fxceless.md).

<br/>

## 🔀 Switches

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

<br/>

## 📜 License

GPL-3.0-or-later, as VIctory. See [LICENSE](LICENSE).

<div align="center">

<sub>Built on the work of the VIctory community · made with <a href="https://claude.com/claude-code">Claude Code</a></sub>

<img width="100%" alt="" src="https://capsule-render.vercel.app/api?type=waving&height=110&section=footer&color=0:050805,45:0f3d0a,100:76B900" />

</div>
