Three small games to play while Minecraft is loading.

![The games over the loading screen](https://raw.githubusercontent.com/w133y/loading-games/73d7a2f1eb6b7ba3d1c7916e55838d2eb6d64c77/publish/clip.gif)

**Ping Pong** against the computer

![Ping Pong](https://raw.githubusercontent.com/w133y/loading-games/73d7a2f1eb6b7ba3d1c7916e55838d2eb6d64c77/publish/ping-pong.gif)

**Runner**: a baby zombie on a chicken that can flip gravity

![Runner](https://raw.githubusercontent.com/w133y/loading-games/73d7a2f1eb6b7ba3d1c7916e55838d2eb6d64c77/publish/runner.gif)

**Bricks**: a wall that never ends

![Bricks](https://raw.githubusercontent.com/w133y/loading-games/73d7a2f1eb6b7ba3d1c7916e55838d2eb6d64c77/publish/bricks.gif)

The longer you play, the faster they get. Best scores are saved.

When the loading is done, the games fade away. To keep playing, click the small icon in the corner of the title screen.

## Controls

- **Click** or **Space**: start, flip gravity
- **Mouse**, **W / S** or the arrows: move the paddle
- **Tab**: next game
- **Esc**: close

## Versions

| | Minecraft |
|---|---|
| NeoForge | 1.20.1 (take the Forge file), 1.20.6 – 1.21.11, 26.1 – 26.4 |
| Forge | 1.18.2 – 1.19.2, 1.20.1, 1.20.6 – 1.21.11, 26.1 – 26.4 |
| Fabric | 1.18.2 – 1.19.2, 1.20.1 – 1.21.11, 26.1 – 26.4 |

Works on 64-bit Windows, macOS and Linux. Servers don't need it. Fabric API isn't needed either. On Fabric, and on Forge 1.18.2 – 1.19.2 and 26.3 or newer, the games show up a bit later, because there is no window to draw on before that.

## Does it make loading slower?

A little, if you play. A pack with 79 mods took 72.8 seconds to load instead of 70.5.

## Settings and modpacks

Everything is in `config/loadinggames.toml`. You can turn games off, hide the icon or change the language (English and Ukrainian are included).

Put it in any modpack you like. Colors and sprites can be changed, [here is how](https://github.com/w133y/loading-games#for-modpack-authors). It works with Drippy Loading Screen too.

## Why is there a .dll inside?

Minecraft's window keeps freezing while it loads, and the games would freeze with it. So they run on their own, in a small library written in Rust: `.dll` for Windows, `.so` for Linux, `.dylib` for macOS. The mod unpacks it into the `loadinggames` folder. It doesn't go online, and [the code is open](https://github.com/w133y/loading-games).

---

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
