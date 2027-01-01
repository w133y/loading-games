# Loading Games

Three small games to play while Minecraft is loading. They open on top of the loading window, look like a part of it, and disappear together with it.

- **Ping Pong** against the computer
- **Runner**: a small zombie on a chicken that can flip gravity
- **Bricks**: a wall that never ends

The games stay smooth while the game itself is frozen, because they run in a window and a thread of their own.

## Requirements

| Minecraft | NeoForge | Forge | Fabric |
|---|---|---|---|
| 1.20.1 | use the jar for Forge | `forge-1.20.1` | `fabric-1.20.1` |
| 1.20.2 – 1.20.6 | – | – | `fabric-1.20.1` |
| 1.21.1 | `neoforge-1.21.1` | `forge-1.21.1` | `fabric-1.20.1` |
| 1.21.2 – 1.21.5 | `neoforge-1.21.1` | – | `fabric-1.20.1` |
| 1.21.6 – 1.21.8 | – | – | `fabric-1.20.1` |
| 26.4 | `neoforge-26.4.1` | `forge-26.4.1` | `fabric-26.4.1` |

The names are the ends of the file names. A jar is named after the oldest version that it works with. Fabric API is not needed.

| System | Processor | |
|---|---|---|
| Windows 10 and 11 | 64-bit Intel and AMD | |
| macOS | Apple and Intel | |
| Linux | 64-bit Intel, AMD and ARM | X11 and Wayland, glibc 2.28 or newer |

On any other system the mod does nothing. It is only for the client: servers do not need it.

NeoForge, and Forge before 26, open their loading window at once, so the games are there from the first second. With Fabric and Forge 26 there is no window until the mods are initialized, and the games start together with the window of the game.

## Installation

Put the jar into the `mods` folder. There is nothing else to set up.

## Controls

| Action | Keys |
|---|---|
| Start, flip gravity, play again | Click or `Space` |
| Move the paddle | Mouse, `W` / `S` or the arrows |
| Next game | Button at the bottom right or `Tab` |
| Close | `Esc` |

After the loading, a small icon at the bottom right of the title screen opens the games again. An unfinished run waits there, paused.

## Settings

`config/loadinggames.toml` appears after the first start. Delete a line to get its default value back.

| Setting | Default | Meaning |
|---|---|---|
| `enabled` | `true` | Switches the whole mod off |
| `language` | `"en"` | The section of this file with the words of the mod |
| `default_game` | `"ping_pong"` | Which game opens first |
| `games` | all three | Which games can be chosen, in this order |
| `max_fps` | `60` | 15 to 60. The speed of the games does not depend on it |
| `effects` | `true` | Flying squares, shaking and other small animations |
| `title_screen_icon` | `true` | The icon on the title screen |
| `background` | `true` | With `false` only the game itself is drawn over the loading screen |
| `color_scheme` | `"auto"` | `"red"` or `"black"` to ignore the loading screen |

### Another language

All words of the mod are at the end of the same file. Copy a section, give it another name, translate it, and set `language` to that name:

```toml
language = "de"

[de]
ping_pong = "Tischtennis"
runner = "Läufer"
bricks = "Ziegel"
minigames = "Minispiele"
```

English and Ukrainian are included. Latin and Cyrillic letters are supported.

## For modpack authors

Files in `config/loadinggames/theme/` change the look. All of them are optional.

- `theme.json` sets the colors: `{"background": "#1E2A4A", "foreground": "#FFE9B0"}`. The two tones between them are mixed automatically, or set them as `muted` and `faint`.
- `runner_1.png` and `runner_2.png`, 16×22 pixels: two frames of the character in Runner. One is enough.
- `diamond.png`, 12×13 pixels.

Resource packs can not be used for this: they are not loaded yet. If a file can not be used, `loadinggames/latest.log` tells why.

The mod works together with Drippy Loading Screen and its early loading module. For a loading screen with a picture of your own, `background = false` keeps it visible.

## Does it slow the loading down?

Measured with a modpack of 79 mods on a Ryzen 7 5800H:

- With the panel open and nobody playing there was no difference.
- With somebody playing the whole time the loading took 72.8 s instead of 70.5 s.
- The games used 1.2 to 1.6% of one processor core.

Without other mods, and with somebody playing the whole time, the loading takes 0.3 to 0.7 s longer, depending on the version and the mod loader.

## Why are there native libraries inside?

Java can not draw a smooth game while Minecraft keeps it busy, so the games are written in Rust. The jar contains a library for every system: `loadinggames.dll`, `libloadinggames.so` and `libloadinggames.dylib`. The mod unpacks the one that fits into `loadinggames/cache` in the game folder and loads it from there.

The library puts the games over the window of Minecraft and reads the mouse and the keyboard only while they are active. It does not use the network. Next to it in the `loadinggames` folder are your records, `scores.json`, and a short log, `latest.log`.

The libraries are not signed, so an antivirus may be suspicious of them. The source code is in `games/native`, and every release is built from it by GitHub Actions. The hashes next to the release show that the files are the same.

## Building

Needed: JDK 25 for Gradle itself, JDK 17 and 21 for the older versions of Minecraft, and Rust. On Windows Rust needs the MSVC toolchain.

```
./gradlew assemble
```

The jars appear in `build/libs`. Each contains the library for the system that it was built on; the jars of a release contain all of them.

- `games/` holds the games. It knows nothing about Minecraft versions and mod loaders.
- `launchers/` holds one small module for every version and mod loader. It tells the games when to start, how far the loading is and where there is room on the screen. To support another version, implement `Launcher` in a new folder there. What several of them need is in `launchers/common`.

`tools/play.py` installs any of the supported versions into `build/play` and starts it with the mod, `tools/smoke.py` lets the mod play by itself and tells whether it worked, and `tools/bench.py` compares the load time with and without the mod.

## License

[MIT](LICENSE). The font is [Monocraft](https://github.com/IdreesInc/Monocraft) under the SIL Open Font License. The licenses of all libraries are in [licenses](licenses).

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
