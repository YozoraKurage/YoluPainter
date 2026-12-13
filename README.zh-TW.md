[English](README.md) | 繁體中文（台灣） | [日本語](README.ja.md)

# Pigmentra

[![CI](https://github.com/puetsua/Pigmentra/actions/workflows/main-tested.yml/badge.svg?branch=main)](https://github.com/puetsua/Pigmentra/actions/workflows/main-tested.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Pigmentra 是一款可在 2D 畫布與 3D 模型上繪製貼圖的繪圖軟體。
與 Unity 連線後，可以直接在場景中虛擬形象的真實材質上即時預覽上色效果並同步繪製。

> 本專案分支（fork）自 [YozoraKurage/YoluPainter](https://github.com/YozoraKurage/YoluPainter)（原作者：Yozolab），目前由 [Puetsua](https://github.com/puetsua) 獨立維護與持續開發。

主要支援平台為 Windows；macOS 與 Linux 目前為實驗性支援。

## 主要功能

- 2D 與 3D 繪製：支援感壓與傾斜的筆刷、混色、模糊、塗抹、仿製印章、對稱繪製與型版（Stencil）
- 圖層系統：圖層、資料夾群組、遮色片、剪裁遮色片、26 種混合模式、調整圖層與鎖定功能
- 材質繪製：單一筆劃即可同時繪製 Color、Roughness、Metallic、Height、Normal、Emission 與自訂通道
- 濾鏡、可讀取烘焙網格貼圖（AO、曲率、厚度、ID 等）的產生器（Generator）、雜訊與舊化（Grunge）、智慧材質
- 3D 檢視器內建 lilToon 渲染外觀預覽
- Unity Live Link：一鍵開啟模型並將繪製結果即時同步到場景中的材質（不會修改原始素材檔案）
- 支援 PSD 圖層、群組、遮色片與調整圖層的匯入／匯出；支援匯入舊版 YoluPainter（`.ylp`）專案，以及 ABR 與 CLIP STUDIO（`.sut`）筆刷
- 支援各通道 PNG 匯出，以及 Unity Standard、URP、HDRP 與 lilToon 的匯出範本
- 發生當機時自動復原作業進度

## 下載

Windows（64 位元）安裝程式與免安裝 zip 壓縮檔請至 [Releases](https://github.com/puetsua/Pigmentra/releases) 頁面下載。
安裝選項與更新方式請參考 [docs/en/INSTALL.md](docs/en/INSTALL.md)（[日文版](docs/INSTALL.md)）。

## 從原始碼建置

需要安裝 Rust stable 工具鏈與 C/C++ 建置環境。

```sh
cargo build --release -p pigmentra-app --locked
```

各作業系統的環境準備請參考 [docs/en/BUILDING.md](docs/en/BUILDING.md)（[日文版](docs/BUILDING.md)）；測試與 Unity Bridge 開發說明請參考 [docs/DEVELOPMENT.md](https://github.com/puetsua/Pigmentra/blob/main/docs/DEVELOPMENT.md)（日文）。

## 文件

- 英文文件：[功能與操作](docs/en/GUIDE.md)、[與 Unity 協作](docs/en/UNITY.md)（Live Link、`.pgt` 檔案交換）、[命令列與 AI 助理操作](docs/en/CLI.md)（`pigmentra-cli`、[MCP 伺服器](docs/en/MCP.md)）
- 日文完整文件：[功能與操作](docs/GUIDE.md)、[Unity 連携](docs/UNITY.md)、[CLI](docs/CLI.md)、[MCP](docs/MCP.md)、[PSD](docs/PSD.md)、[筆刷](docs/BRUSH.md)、[筆刷匯入](docs/BRUSH_IMPORT.md)、[子工具](docs/SUBTOOLS.md)、[漸層對應](docs/GRADIENT_MAP.md)、[3D 檢視](docs/PREVIEW.md)、[自動復原](docs/RECOVERY.md)、[視窗](docs/WINDOW.md)、[另存為散布用](docs/SAVE_FOR_DISTRIBUTION.md)、[.pgt 檔案格式](docs/PGT_FORMAT.md)
- [更新紀錄（Changelog）](https://github.com/puetsua/Pigmentra/blob/main/CHANGELOG.md)

## 回報與聯絡

若有錯誤回報、開發討論或功能建議，歡迎前往 [GitHub Issues](https://github.com/puetsua/Pigmentra/issues) 提出。

## 隱私權

除了在您主動選擇檢查更新時會向 GitHub 查詢最新版本之外，本應用程式不會透過網路傳送任何資料。Live Link 僅在同一台電腦本機內進行通訊。

## 授權與致謝

採用 [MIT License](LICENSE) 授權。Pigmentra 分支自 [YozoraKurage/YoluPainter](https://github.com/YozoraKurage/YoluPainter)（Copyright (c) 2026 Yozolab）。所使用的第三方函式庫、字型與圖示授權列於 [THIRD_PARTY.md](THIRD_PARTY.md)，且完整授權內文皆隨散布套件附上。
