[English](README.md) | 繁體中文（台灣） | [日本語](README.ja.md)

# Pigmentra

[![CI](https://github.com/puetsua/Pigmentra/actions/workflows/main-tested.yml/badge.svg?branch=main)](https://github.com/puetsua/Pigmentra/actions/workflows/main-tested.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Pigmentra 是可在 2D 畫布與 3D 模型上繪製貼圖的繪圖軟體，並可透過 Live Link 與 Unity 連動。

> 分支自 [YozoraKurage/YoluPainter](https://github.com/YozoraKurage/YoluPainter)（原作者：Yozolab），由 [Puetsua](https://github.com/puetsua) 維護。

## 主要功能

- 2D 與 3D 繪製：支援感壓與傾斜、對稱、尺規與型版（Stencil）
- 圖層、遮色片、剪裁遮色片、26 種混合模式、調整圖層與文字圖層
- 單一筆劃同時繪製 Color、Roughness、Metallic、Height、Normal、Emission 與自訂通道
- 濾鏡、讀取烘焙網格貼圖的產生器、雜訊與舊化（Grunge）、智慧材質
- Unity Live Link，以及 3D 檢視中的 lilToon 外觀
- PSD 匯入／匯出；匯入 YoluPainter（`.ylp`）專案與 ABR／CLIP STUDIO 筆刷
- 可透過命令列（`pigmentra-cli`）或經由 MCP 連線的 AI 助理操作

## 下載

Windows 安裝程式與 zip 請至 [Releases](https://github.com/puetsua/Pigmentra/releases) 下載。
Linux 與 macOS 版為實驗性質，請參考 [docs/en/INSTALL.md](docs/en/INSTALL.md)（含開啟未簽章 Mac 應用程式的方法）。

## 從原始碼建置

```sh
cargo build --release -p pigmentra-app --locked
```

需要 Rust stable 與 C/C++ 建置環境。請參考 [docs/en/BUILDING.md](docs/en/BUILDING.md)。

## 文件

[使用指南](docs/en/GUIDE.md) · [Unity](docs/en/UNITY.md) · [CLI](docs/en/CLI.md) · [MCP](docs/en/MCP.md) · [更新紀錄](https://github.com/puetsua/Pigmentra/blob/main/CHANGELOG.md) · [Issues](https://github.com/puetsua/Pigmentra/issues)

## 隱私權

Pigmentra 只會在檢查更新時連線至 GitHub。Live Link 與外部操作僅在本機進行。

## 授權

[MIT](LICENSE)。分支自 YoluPainter（Copyright (c) 2026 Yozolab）。第三方授權列於 [THIRD_PARTY.md](THIRD_PARTY.md)。
