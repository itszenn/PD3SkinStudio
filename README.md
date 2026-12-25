# PD3 Skin Studio

Put your own pictures into PAYDAY 3: on a body pillow that replaces the loot bag, and on the animated phone screen.

## Pillow
- A different picture on the front and the back, with position, size, rotation and background colour
- 3D preview of the real model
- Width, thickness and flatness, and separate sizes for carried, on the ground and first person
- Optional: the pillow stays straight when thrown
- Optional: a random side faces up on every throw (needs UE4SS)

## Phone
- A picture, GIF or video (MP4, WebM) for each of the four screens: start, working, success, failed
- For GIFs and videos: drag on a strip of pictures to choose which part to use, up to 10 seconds of a video
- 12 to 128 frames, adjustable speed, optional smudges and reflections

## What you need
- Windows 10 or 11 (64-bit) with the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) (part of Windows 11)
- The Steam version of PAYDAY 3 (Unreal Engine 5). The Epic and Xbox versions are not supported or tested.

You only need the mod for the part you use. `PAYDAY3` is the inner folder, for example `steamapps\common\PAYDAY3\PAYDAY3`.

| For | Mod | Goes into |
|---|---|---|
| Pillow | [PDML (PAYDAY 3 Mod Loader)](https://modworkshop.net/mod/59255) | `PAYDAY3\Mods\PDML` |
| Phone | [Animated phone Master](https://modworkshop.net/mod/58925) | `PAYDAY3\Content\Paks\~mods` |
| Random side option only | [UE4SS for PAYDAY 3](https://modworkshop.net/mod/47771) | `PAYDAY3\Binaries\Win64` |

The pillow is included, and the phone mod is made by this tool.

## How to use it
1. Close PAYDAY 3.
2. Unpack the zip anywhere and start `PD3SkinStudio.exe`.
3. Pillow: choose **Add the pillow mod** the first time. Phone: unpack Animated phone Master into `PAYDAY3\Content\Paks\~mods`, then choose **Make a new mod**.
4. Choose a picture, adjust it, choose **Apply to mod** and start the game.

Windows may warn about an unknown publisher, because the program is not signed.

## Good to know
- Before the first change to a mod you installed yourself, the original is saved in `PD3SkinStudio\backup` in your user folder. Keep it: resizing the pillow and **Reset** need it.
- A new pillow starts at 130% width, 70% thickness and 50% flatness, so the picture shows well. **Back to original shape** gives the shape of the original model.
- **Reset** gives you the plain pillow or the sample phone pictures, not the pictures the mod came with.
- Collision does not change, so a very large pillow can clip into bodies and walls.
- The random side is only seen on your own screen.
- The tool has no online features and opens no port. It changes only the mod files you choose, plus the UE4SS script `PillowRandomFlip` if you turn that option on.
- To remove the pillow, delete `PAYDAY3\Mods\BodyPillowLoot`. If you used the random side option, choose **Reset** first.

## Credits
- Pillow model: the author of BodyPillowLoot, used with permission
- Animated phone Master belongs to its author and is not included.
- Most of the program and the sample pictures were made with AI (Claude).

This is an unofficial fan tool. It is not connected to Starbreeze or PAYDAY 3.

## Building
Needs Windows 10 or 11 (64-bit), [Rust](https://rustup.rs) 1.85 or newer (the released exe was built with 1.100.1) and the Visual Studio Build Tools with "Desktop development with C++".

```powershell
powershell -ExecutionPolicy Bypass -File release.ps1
```

This runs `cargo build --release` with the versions in `Cargo.lock` and makes `dist\PD3SkinStudio\PD3SkinStudio.exe` and `dist\PD3SkinStudio-1.0.0.zip`. `cargo test --release` runs the tests.

- `src/`: the program. `main.rs` opens the window, `studio.rs` answers the page, `iostore.rs`, `zen.rs` and `kraken.rs` read and write the mod files.
- `web/`: the page shown in the window (WebView2). It is built into the exe.
- `assets/`: the icon, sample pictures, the pillow model and the UE4SS script for the random side option. They are built into the exe too.
