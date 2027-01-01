<div align="center">

<img src="publish/icon.png" width="112" alt="Loading Games">

# Loading Games

### Small games to play while Minecraft is loading

**Ping Pong, Runner and Bricks open right over the loading window and fade away when the loading is done.**

![Version](https://img.shields.io/badge/dynamic/regex?url=https%3A%2F%2Fraw.githubusercontent.com%2Fw133y%2Floading-games%2Fmain%2Fgradle.properties&search=mod_version%3D(%5B%5Cd.%5D%2B)&replace=%241&style=for-the-badge&label=version&color=EF323D)
![NeoForge, Forge, Fabric](https://img.shields.io/badge/NeoForge%20%7C%20Forge%20%7C%20Fabric-8A8A8A?style=for-the-badge)
![Windows, Linux, macOS](https://img.shields.io/badge/Windows%20%7C%20Linux%20%7C%20macOS-8A8A8A?style=for-the-badge)
[![MIT](https://img.shields.io/badge/MIT-4C9A2A?style=for-the-badge)](LICENSE)

[![Download on CurseForge](https://img.shields.io/badge/Download%20on%20CurseForge-F16436?style=for-the-badge&logo=curseforge&logoColor=white)](https://www.curseforge.com/minecraft/mc-mods/loading-games)

[Games](#games) • [Install](#install) • [Controls](#controls) • [Settings](#settings) • [Modpacks](#for-modpack-authors) • [FAQ](#faq) • [For developers](#for-developers)

<img src="publish/clip.gif" width="720" alt="The games over the loading window">

</div>

## Games

| Ping Pong | Runner | Bricks |
|:---:|:---:|:---:|
| ![Ping Pong](publish/ping-pong.gif) | ![Runner](publish/runner.gif) | ![Bricks](publish/bricks.gif) |
| against the computer | a baby zombie on a chicken that can flip gravity | a wall that never ends |

The longer you play, the faster they get. Best scores are saved.

## Install

Download the jar for your version from [CurseForge](https://www.curseforge.com/minecraft/mc-mods/loading-games) and put it into the `mods` folder. That's all.

| | Minecraft |
|---|---|
| NeoForge | 1.20.1 (take the Forge file), 1.20.6 – 1.21.11, 26.1 – 26.4 |
| Forge | 1.18.2 – 1.19.2, 1.20.1, 1.20.6 – 1.21.11, 26.1 – 26.4 |
| Fabric | 1.18.2 – 1.19.2, 1.20.1 – 1.21.11, 26.1 – 26.4 |

A file is named after the oldest version it works with. Servers don't need the mod, and Fabric API isn't needed either.

It runs on 64-bit Windows, on macOS and on 64-bit Linux, both Intel and ARM (glibc 2.28 or newer, X11 or Wayland). On Fabric, and on Forge 1.18.2 – 1.19.2 and 26.3 or newer, the games show up a bit later, because there is no window to draw on before that.

## Controls

| | |
|---|---|
| Click or `Space` | start, flip gravity, play again |
| Mouse, `W` / `S` or the arrows | move the paddle |
| `Tab` | next game |
| `Esc` | close |

To keep playing after the loading, click the small icon in the corner of the title screen. Your unfinished game waits there.

## Settings

They are in `config/loadinggames.toml` after the first start.

<details>
<summary>All settings</summary>

| Setting | Default | |
|---|---|---|
| `enabled` | `true` | turns the whole mod off |
| `language` | `"en"` | `"uk"` is included too |
| `default_game` | `"ping_pong"` | the game that opens first |
| `games` | all three | which games there are and in which order |
| `max_fps` | `60` | 15 to 60, the speed of the games stays the same |
| `effects` | `true` | flying squares, shaking and other small animations |
| `title_screen_icon` | `true` | the icon on the title screen |
| `background` | `true` | with `false` only the game is drawn over the loading screen |
| `color_scheme` | `"auto"` | `"red"` or `"black"` |

Delete a line to get its default back.

</details>

<details>
<summary>Your own language</summary>

All words of the mod are at the end of the same file. Copy a section, rename it, translate it and set `language` to its name. Latin and Cyrillic letters work.

```toml
language = "de"

[de]
ping_pong = "Tischtennis"
runner = "Läufer"
bricks = "Ziegel"
minigames = "Minispiele"
```

</details>

## For modpack authors

Put these files into `config/loadinggames/theme/` to change the look. You don't need all of them.

- `theme.json` for the colors: `{"background": "#1E2A4A", "foreground": "#FFE9B0"}`. The two tones in between are mixed from them, or set your own as `muted` and `faint`.
- `runner_1.png` and `runner_2.png`, 16×22 pixels: the character in Runner. One is enough.
- `diamond.png`, 12×13 pixels.

Resource packs aren't loaded that early, so they can't do it. If a file doesn't work, `loadinggames/latest.log` says why.

The mod works with Drippy Loading Screen and its early loading module. If you have a picture on the loading screen, `background = false` keeps it visible.

## FAQ

**Does it make loading slower?**
A little, if you play. A pack with 79 mods took 72.8 seconds to load instead of 70.5 on a Ryzen 7 5800H. With the games open and nobody playing there was no difference.

**Why is there a .dll inside?**
Minecraft's window keeps freezing while it loads, and the games would freeze with it. So they run on their own, in a small library written in Rust: `.dll` for Windows, `.so` for Linux, `.dylib` for macOS. The mod unpacks it into the `loadinggames` folder, where your scores are too. It doesn't go online.

**My antivirus doesn't like it.**
The libraries aren't signed, so that can happen. Their code is in [`games/native`](games/native), and GitHub builds every published file from it.

## For developers

You need JDK 17, 21 and 25 and Rust (on Windows with the MSVC toolchain).

```
./gradlew assemble
```

The jars land in `build/libs`. A jar you build yourself has the library only for your system.

- `games/`: the games. They know nothing about Minecraft.
- `launchers/`: a small module for every version and mod loader. It starts the games and tells them how far the loading is. For a new version, add a folder there with its own `Launcher`.
- `tools/`: `play.py` installs a version and starts it with the mod, `smoke.py` checks that the games work in it, `bench.py` measures the loading time.

## License

[MIT](LICENSE). The font is [Monocraft](https://github.com/IdreesInc/Monocraft) under the SIL Open Font License. Licenses of the libraries are in [licenses](licenses).

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
