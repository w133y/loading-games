# Loading Games

Big modpacks take minutes to load. Loading Games puts three small games on the loading screen, so there is something to do until the title screen appears.

The games look like a part of the NeoForge loading window, in the same red or black. The loading text and the progress bar stay visible, and when the loading ends the games fade out together with it.

## The games

- **Ping Pong** against the computer
- **Runner**: a baby zombie on a chicken flips gravity to get past the blocks and picks up diamonds
- **Bricks**: a wall that keeps coming

Every game slowly speeds up while you play. Your best scores are saved.

## Controls

| Action | Keys |
|---|---|
| Start, flip gravity, play again | Click or Space |
| Move the paddle | Mouse, W / S or the arrows |
| Next game | Button at the bottom right or Tab |
| Close | Esc |

After the loading, a small icon at the bottom right of the title screen opens the games again. An unfinished run waits there, paused.

## Requirements

- Minecraft 1.21.1 with NeoForge 21.1
- Windows 10 or 11, 64-bit

On Linux and macOS the mod does nothing, so a modpack with it still starts there. It is only for the client: servers do not need it.

## Does it slow the loading down?

Measured with a modpack of 79 mods on a Ryzen 7 5800H: with somebody playing the whole time, the loading took 72.8 s instead of 70.5 s. With the games open and nobody playing there was no difference.

## Settings

`config/loadinggames.toml` appears after the first start. You can switch off single games, choose which one opens first, limit the frame rate, turn off the effects or the title screen icon, and change the language. English and Ukrainian are included, and any other language with Latin or Cyrillic letters can be added in the same file.

## For modpack authors

- Colors, the Runner character and the diamond can be replaced with files in `config/loadinggames/theme/`.
- `background = false` draws only the games, over a loading screen of your own.
- Works together with Drippy Loading Screen.
- You can use the mod in any modpack.

## Why is there a DLL inside?

Minecraft freezes its own window again and again while it loads, so a game drawn by Minecraft would freeze too. These games are written in Rust and run in a window and a thread of their own. The jar contains that library, `loadinggames.dll`. The mod unpacks it into the `loadinggames` folder of the game and loads it from there.

The library reads the mouse and the keyboard only while the games are the active window. It does not use the network, and the mod downloads nothing. The source code of both the mod and the library is open under the MIT license.

---

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
