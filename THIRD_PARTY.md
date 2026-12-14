# Third-party licenses

Pigmentra is MIT-licensed ([LICENSE](LICENSE)). This page lists the third-party code and assets it uses and the license decisions behind them.

Every distribution ships two generated files:

- `DEPENDENCIES.md`: every Rust crate in that build, with its declared and selected license
- `THIRD_PARTY_LICENSES.txt`: the full license texts, copyright lines and NOTICE files

Both are made by `tools/third-party.py`, which walks each product's normal and build dependencies for each target, checks every license text against the SHA-256 pinned in `tools/licenses-reviewed.json`, and refuses to build the bundle if a text is missing or changed or a version is unreviewed. See [DEVELOPMENT.md](https://github.com/puetsua/Pigmentra/blob/main/docs/DEVELOPMENT.md#配布用の許諾全文) (Japanese) for how to run it.

## Rust crates

Verified for Cargo.lock SHA-256 `06aa0b88a9a67ffd98070c0fc51f1d2da07aaf98afc162813ce754cf5936e540`. The app count includes the updater and `pigmentra-cli`; the cli count is the `.mcpb` for Claude Desktop.

| Target | app | cli | xtask (not shipped) |
|---|---:|---:|---:|
| Windows MSVC | 262 | 132 | 48 |
| Windows GNU | 260 | 132 | 48 |
| Linux GNU (x86_64) | 328 | 131 | 53 |
| Linux ARM (aarch64, experimental) | 326 | 130 | 51 |
| macOS universal | 255 | — | — |

Almost all crates are MIT (chosen from `MIT OR Apache-2.0` where offered). Other licenses that apply:

- **Apache-2.0**: `winit`, `accesskit_winit`, `gethostname`, `gl_generator`, `glutin_wgl_sys`, `khronos_api`, `codespan-reporting`, `moxcms`, `pxfm`, `spirv`, `unicode-general-category`, `self_cell`, and `rmcp` (the MCP SDK; its upstream `LICENSE` also keeps MIT for older contributions, so both are selected). `dpi` is Apache-2.0 AND MIT.
- **BSD-3-Clause**: `ed25519-dalek`, `curve25519-dalek`, `subtle` (update signature checks).
- **BSL-1.0**: `clipboard-win`, `error-code`, and `lhash` (build only).
- **Zlib**: `foldhash`, `slotmap`, `bevy_mikktspace` (MikkTSpace port; Zlib AND MIT), and the zlib bundled in `libz-sys`.
- **ISC**: `libloading`.
- **Unicode-3.0**: `unicode-ident`, `tinystr`.
- **NCSA**: DXC, the D3D12 shader compiler statically linked into Windows MSVC builds through `mach-dxcompiler-rs` (source: `hexops/DirectXShaderCompiler` at `4190bb0c90d374c6b4d0b0f2c7b45b604eda24b6`). Its `LICENSE.TXT` and `ThirdPartyNotices.txt` are bundled.
- **LGPL-2.1-or-later**: the Wayland protocol XML in `wayland-protocols-plasma` and `wayland-protocols-misc` (Linux only; the crates themselves are MIT). The full LGPL text is bundled, and Pigmentra's source is public, so users can rebuild with replaced parts.
- **Public domain**: SQLite (bundled by `libsqlite3-sys`), used to read CLIP STUDIO brushes.
- **MIT texts assembled from crate metadata**: `objc2` 0.6 crates and `dispatch` (macOS only) ship no license file anywhere, so an MIT text built from their `Cargo.toml` is kept in `tools/license-texts/`, marked as not the upstream original.

Choices made where a crate offers several licenses: `self_cell` uses Apache-2.0 (not GPL-2.0), `ufbx` uses MIT (not Unlicense). GPL data in `tree_magic_mini` (`with-gpl-data`) and SQLCipher in `libsqlite3-sys` are not enabled.

`colored` (MPL-2.0) is a test-only dependency of `egui_kittest` and is not in any shipped build.

## Fonts

| Font | License | Source |
|---|---|---|
| BIZ UDPGothic (UI font) | OFL-1.1 | [googlefonts/morisawa-biz-ud-gothic](https://github.com/googlefonts/morisawa-biz-ud-gothic) v1.051, unmodified |
| Pigmentra UI Lines | OFL-1.1 | 9 line glyphs from BIZ UDPGothic without hinting (`tools/make-ui-font-lines.py`) |
| Pigmentra UI TC (正體中文 fallback) | OFL-1.1 | Subset of [Noto Sans TC](https://github.com/google/fonts/tree/3be1884c48c3e45b52ecc725676a08f87776373e/ofl/notosanstc) (`tools/make-ui-font-tc.py`) |
| egui default fonts: Noto Emoji, Ubuntu Light, Hack, emoji-icon-font | OFL-1.1, Ubuntu Font Licence 1.0, MIT + Bitstream Vera, MIT | `epaint_default_fonts` |

The derived fonts are renamed because "BIZ UDPGothic" is a Morisawa trademark and Noto Sans TC reserves the name "Source". Notices: [fonts](https://github.com/puetsua/Pigmentra/blob/main/crates/pigmentra-app/assets/fonts/THIRD-PARTY-NOTICES.md), [Noto Sans TC](https://github.com/puetsua/Pigmentra/blob/main/crates/pigmentra-app/assets/fonts/THIRD-PARTY-NOTICES-NotoSansTC.md).

## Icons, brushes and ported code

- **Icons**: Fluent UI System Icons and Phosphor Icons (MIT). [Notices](https://github.com/puetsua/Pigmentra/blob/main/crates/pigmentra-app/assets/icons/THIRD-PARTY-NOTICES.md).
- **Brush tips**: 76 tips from Krita's `Krita_4_Default_Resources.bundle` (CC0 1.0), unmodified; by David Revoy and Krita contributors. [Notices](https://github.com/puetsua/Pigmentra/blob/main/crates/pigmentra-app/assets/brushes/THIRD-PARTY-NOTICES.md).
- **lilToon look**: formulas and defaults ported from [lilToon](https://github.com/lilxyzw/lilToon) 2.3.4 (MIT, lilxyzw), with lighting from OpenLit Library (CC0 1.0) and a hash from Shadertoy MdcfDj (Unlicense). No lilToon files are bundled. [Notices](https://github.com/puetsua/Pigmentra/blob/main/crates/pigmentra-app/src/view3d/shaders/THIRD-PARTY-NOTICES.md).
- **Oklab**: conversion coefficients from [Björn Ottosson](https://bottosson.github.io/posts/oklab/) (MIT).
- **Brush file readers** (GIMP, Photoshop, CLIP STUDIO) were written from published format descriptions and analyses; no code was copied. See [brush import](docs/BRUSH_IMPORT.md) (Japanese).

## Other

- The Windows installer is built with NSIS 3 ([zlib/libpng license](https://nsis.sourceforge.io/NSIS_License)).
- Update checks use the OS's networking (WinHTTP on Windows, `curl` on Linux); no networking library is bundled for them.
- Development tools (Python, Rust, Bash, Wine, MinGW-w64) are not shipped.
