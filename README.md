English | [繁體中文（台灣）](README.zh-TW.md) | [日本語](README.ja.md)

# Pigmentra

[![CI](https://github.com/puetsua/Pigmentra/actions/workflows/main-tested.yml/badge.svg?branch=main)](https://github.com/puetsua/Pigmentra/actions/workflows/main-tested.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Pigmentra is a texture painting app for 2D canvases and 3D models, with a Live Link to Unity.

> A fork of [YozoraKurage/YoluPainter](https://github.com/YozoraKurage/YoluPainter) (by Yozolab), maintained by [Puetsua](https://github.com/puetsua).

## Features

- 2D and 3D painting with pressure and tilt, symmetry, rulers, and stencils
- Layers, masks, clipping, 26 blend modes, adjustment and text layers
- Color, Roughness, Metallic, Height, Normal, Emission, and user channels in one stroke
- Filters, generators from baked mesh maps, noise and grunge, and smart materials
- Live Link with Unity, and the lilToon look in the 3D view
- PSD in and out; import of YoluPainter (`.ylp`) projects and ABR / CLIP STUDIO brushes
- Control from the command line (`pigmentra-cli`) and from AI assistants over MCP

## Download

Get the Windows installer or zip from [Releases](https://github.com/puetsua/Pigmentra/releases).
Linux and Mac builds are experimental; see [docs/en/INSTALL.md](docs/en/INSTALL.md) (including how to open the unsigned Mac app).

## Building from source

```sh
cargo build --release -p pigmentra-app --locked
```

Needs stable Rust and a C/C++ toolchain. See [docs/en/BUILDING.md](docs/en/BUILDING.md).

## Documentation

[User Guide](docs/en/GUIDE.md) · [Unity](docs/en/UNITY.md) · [CLI](docs/en/CLI.md) · [MCP](docs/en/MCP.md) · [Changelog](https://github.com/puetsua/Pigmentra/blob/main/CHANGELOG.md) · [Issues](https://github.com/puetsua/Pigmentra/issues)

## Privacy

Pigmentra goes online only to check GitHub for updates. Live Link and external control stay on this PC.

## License

[MIT](LICENSE). Forked from YoluPainter (Copyright (c) 2026 Yozolab). Third-party licenses are in [THIRD_PARTY.md](THIRD_PARTY.md).
