# PD3 Skin Studio

![PD3 Skin Studio](docs/images/header.png)

**[Download the latest version](https://github.com/itszenn/PD3SkinStudio/releases/latest)**

Put your own pictures into PAYDAY 3: on a body pillow that replaces the loot bag, and on the animated phone screen.

## Pillow
- A different picture on the front and the back, with position, size, rotation, brightness and background colour
- GIFs and videos (MP4, WebM) that play on the pillow: drag on a strip of pictures to choose the part, 12 to 128 frames, adjustable speed (needs Animated phone Master)
- 3D preview of the real model, front and back side by side
- Width, thickness and flatness, and separate sizes for carried, on the ground and first person
- Optional: the pillow stays straight when thrown, when carried, or both
- Optional: front and back take turns on every throw, and every time the pillow is put on a back (needs UE4SS)
- Optional: up to 12 pillow picture sets, and new bags show them in order, carried or thrown (needs UE4SS)

## Phone
- A picture, GIF or video (MP4, WebM) for each of the four screens: start, working, success, failed
- For GIFs and videos: drag on a strip of pictures to choose which part to use, up to 10 seconds of a video
- Position, size, rotation and brightness for each screen
- 12 to 128 frames, adjustable speed, optional smudges and reflections
- Optional: up to 6 picture sets; the next one is shown each time the phone is taken out (needs UE4SS)

## Screenshots
![Pillow and phone pictures](docs/images/1-main.png)

![Moving pictures on all four phone screens](docs/images/2-phone-animation.gif)

| Pillow front | Pillow back |
|---|---|
| ![Editing the front of the pillow](docs/images/3-pillow-front.png) | ![Editing the back of the pillow](docs/images/4-pillow-back.png) |

| Pillow shape | Phone |
|---|---|
| ![Changing the shape of the pillow](docs/images/5-pillow-shape.png) | ![Editing the phone screens](docs/images/6-phone-editor.png) |

The program windows are from version 1.0.0. Newer versions also have picture sets, brightness and moving pillows.

## What you need
- Windows 10 or 11 (64-bit) with the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) (part of Windows 11)
- The Steam version of PAYDAY 3 (Unreal Engine 5). The Epic and Xbox versions are not supported or tested.

You only need the mod for the part you use. `PAYDAY3` is the inner folder, for example `steamapps\common\PAYDAY3\PAYDAY3`.

| For | Mod | Goes into |
|---|---|---|
| Pillow | [PDML (PAYDAY 3 Mod Loader)](https://modworkshop.net/mod/59255) | `PAYDAY3\Mods\PDML` |
| Phone, and pillows that move | [Animated phone Master](https://modworkshop.net/mod/58925) | `PAYDAY3\Content\Paks\~mods` |
| Front and back in turn, and several picture sets only | [UE4SS for PAYDAY 3](https://modworkshop.net/mod/47771) | `PAYDAY3\Binaries\Win64` |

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
- A moving pillow set takes 4 MB of graphics memory with 12 frames, 17 MB with 48 and about 30 MB with 96 or 128. That doubles if front and back take turns when carried.
- Collision does not change, so a very large pillow can clip into bodies and walls.
- The changing sides and picture sets are only seen on your own screen. The pillow in your own first-person view always shows set 1. A straight pillow on a back can clip into the body.
- When you apply, the pictures and videos you used are also stored in `AppData\Local\PD3SkinStudio` on your computer, so you can adjust them later without adding them again. Files that are no longer used are removed the next time you apply.
- The tool has no online features and opens no port. It changes only the mod files you choose, plus the UE4SS scripts `PillowRandomFlip`, `PillowRandomPicture` and `PhonePictureSets` if you let front and back take turns or use several picture sets.
- To remove a mod, choose **Reset** in its tab first if you used those options. Then delete `PAYDAY3\Mods\BodyPillowLoot` or `PAYDAY3\Content\Paks\~mods\PD3SkinStudio_Phone`.

## Credits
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
- `assets/`: the icon, sample pictures, the pillow model and the UE4SS scripts for the changing sides and picture sets. They are built into the exe too.
