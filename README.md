# VIctory on an RTX 5070

A compatibility layer that runs an Xbox Series title natively on Windows, from
files the user supplies. This fork is tuned for one PC, and has one goal:
**a stable 30 fps at 2560x1440**. It is not there yet.

**This repository contains no game files, code or assets.** You need your own
copy of the game. It is not affiliated with or endorsed by the game's developer
or publisher.

## What it is based on

- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and its
  contributors: the original project.
- **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**: a fork of
  VIctory, with the pull requests it carries.
- **avatarmanz/VIctory-7900XTX** (no longer on GitHub): a fork of that one, tuned
  for speed on an AMD Radeon RX 7900 XTX. This repository started from it.

On top of that come fixes and speed work ported by hand from other forks, above
all [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA).
Each such commit names the commit it was taken from and its author.

## The PC it is made for

| | |
|---|---|
| GPU | NVIDIA GeForce RTX 5070, 12 GB |
| CPU | AMD Ryzen 9 5900X (12 cores, 24 threads) |
| Memory | 64 GB |
| System | Windows 11 |

Defaults and measurements are of this machine. It may run on other hardware, but
nothing here is tested or tuned for it.

## License

GPL-3.0-or-later, as VIctory. See [LICENSE](LICENSE).
