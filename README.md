English | [繁體中文（台灣）](README.zh-TW.md) | [日本語](README.ja.md)

# Pigmentra

[![CI](https://github.com/puetsua/Pigmentra/actions/workflows/main-tested.yml/badge.svg?branch=main)](https://github.com/puetsua/Pigmentra/actions/workflows/main-tested.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Pigmentra is a painting application for textures on a 2D canvas and on 3D models.
Connect it to Unity to open a model of the scene with its material values, and to apply what you paint to the Unity materials.

> Pigmentra is a fork of [YozoraKurage/YoluPainter](https://github.com/YozoraKurage/YoluPainter) (originally created by Yozolab), maintained and developed by [Puetsua](https://github.com/puetsua).

Windows is the primary platform. Mac and Linux support is experimental.

## Features

- 2D and 3D painting: brushes that respond to pressure and tilt, color mixing, blur, smudge and clone, symmetry, rulers, and stencils
- Paint, Edit and Pose modes: in the 3D view, select and move projection boxes, decals, points, 3D paths and pose bones
- Keyboard, mouse and pie menu assignments that you can change in the Keyboard Shortcuts category of the settings window
- Layers, groups, masks, clipping, 26 blend modes, adjustment layers, text layers, locks, and layer sets that choose the output per channel
- Material painting: Color, Roughness, Metallic, Height, Normal, Emission, and user channels in a single stroke
- Filters, generators that read baked mesh maps (AO (ambient occlusion), curvature, thickness, ID, and more), noise and grunge, and smart materials
- The lilToon look in the 3D view; you can add more 3D views side by side
- Live Link with Unity: open a scene model in one step and send exported textures back to Unity (they are assigned to materials only after you confirm in Unity)
- Editing layers, masks, and effects from the command line (`pigmentra-cli`) and from AI assistants connected over MCP
- PSD layers, groups, masks, and adjustments in and out; import of legacy YoluPainter (`.ylp`) projects, ABR, and CLIP STUDIO (`.sut`) brushes
- Export of per-channel PNGs and templates for Unity Standard, URP, HDRP, and lilToon
- Automatic recovery after a crash

## Download

The Windows (64-bit) installer and zip are on the [Releases](https://github.com/puetsua/Pigmentra/releases) page.
See [docs/en/INSTALL.md](docs/en/INSTALL.md) for installer options and updates.

For Linux, an x86_64 tar.gz (`pigmentra-<version>-x86_64-unknown-linux-gnu.tar.gz`) and an experimental ARM (aarch64) tar.gz (`pigmentra-<version>-aarch64-unknown-linux-gnu-experimental.tar.gz`) are attached too.
The window opens through X11, so on a Wayland desktop it runs on XWayland. The app does not update itself: when a new version is out, an item in the Help menu opens its release page.
The ARM build has not been run on real ARM hardware. What you need to run it is in [the Linux section of docs/en/BUILDING.md](docs/en/BUILDING.md#linux-experimental).

An experimental zip for Mac (`pigmentra-<version>-macos-universal-experimental.zip`) is attached too. It holds a universal `Pigmentra.app` with code for both Apple Silicon and Intel.
It has no Apple Developer signature or notarization (only an ad-hoc signature), and the app does not update itself: when a new version is out, an item in the Help menu opens its release page.
Upstream YoluPainter 0.6.0 has been opened on an Apple Silicon Mac (macOS 27), and the window appears and painting works. It has not been run on an Intel Mac.

Because it is unsigned, macOS blocks `Pigmentra.app` the first time you open it after unzipping. To open it, follow these steps ([Apple's guide](https://support.apple.com/guide/mac-help/open-a-mac-app-from-an-unidentified-developer-mh40616/mac)):

1. Double-click `Pigmentra.app`. It is blocked; close the message.
2. Choose Apple menu > System Settings, then click Privacy & Security in the sidebar.
3. Go to the Security section, then click Open.
4. Click Open Anyway (it is available for about an hour after you try to open the app).
5. Enter your login password, then click OK. From then on, double-click opens it.

## Building from source

You need stable Rust and a C/C++ build environment.

```sh
cargo build --release -p pigmentra-app --locked
```

See [docs/en/BUILDING.md](docs/en/BUILDING.md) for each operating system, and [docs/DEVELOPMENT.md](https://github.com/puetsua/Pigmentra/blob/main/docs/DEVELOPMENT.md) (Japanese) for tests.

## Documentation

- [User Guide](docs/en/GUIDE.md)
- [Working with Unity](docs/en/UNITY.md) (Live Link)
- [Command line and AI assistants](docs/en/CLI.md) (`pigmentra-cli`, [connecting over MCP](docs/en/MCP.md))
- In Japanese: [PSD](docs/PSD.md), [brushes](docs/BRUSH.md), [brush import](docs/BRUSH_IMPORT.md), [sub tools](docs/SUBTOOLS.md), [gradient map](docs/GRADIENT_MAP.md), [3D view](docs/PREVIEW.md), [recovery](docs/RECOVERY.md), [save for distribution](docs/SAVE_FOR_DISTRIBUTION.md), [the .pgt format](docs/PGT_FORMAT.md)
- [Changelog](https://github.com/puetsua/Pigmentra/blob/main/CHANGELOG.md)

## Contact

For bug reports, development discussion, and feature requests, please use [GitHub Issues](https://github.com/puetsua/Pigmentra/issues).

## Privacy

The application sends nothing over the network except a query to GitHub for the latest version when you choose to check for updates. Live Link exchanges files in a folder on the same PC. External operation listens on `127.0.0.1` (this PC only), and only while it is turned on in the settings.

## License & Attribution

[MIT License](LICENSE). Pigmentra is forked from [YozoraKurage/YoluPainter](https://github.com/YozoraKurage/YoluPainter) (Copyright (c) 2026 Yozolab). Licenses for the libraries, fonts, and icons are listed in [THIRD_PARTY.md](THIRD_PARTY.md), and the full texts ship with the distributions.
