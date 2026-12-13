[English](README.md) | 繁體中文（台灣） | [日本語](README.ja.md)

# Pigmentra

[![CI](https://github.com/puetsua/Pigmentra/actions/workflows/main-tested.yml/badge.svg?branch=main)](https://github.com/puetsua/Pigmentra/actions/workflows/main-tested.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Pigmentra 是一款可在 2D 畫布與 3D 模型上繪製貼圖的繪圖軟體。
與 Unity 連線後，可以接收場景中的模型與材質數值並開啟，再把繪製結果套用到 Unity 的材質上。

> 本專案分支（fork）自 [YozoraKurage/YoluPainter](https://github.com/YozoraKurage/YoluPainter)（原作者：Yozolab），目前由 [Puetsua](https://github.com/puetsua) 獨立維護與持續開發。

主要支援平台為 Windows；macOS 與 Linux 目前為實驗性支援。

## 主要功能

- 2D 與 3D 繪製：支援感壓與傾斜的筆刷、混色、模糊、塗抹、仿製印章、對稱繪製、尺規與型版（Stencil）
- 繪製、編輯與姿勢模式：在 3D 檢視中選取並移動投影框、貼花、點、3D 路徑與姿勢骨骼
- 可在設定視窗的「快捷鍵」分類中變更鍵盤、滑鼠與圓盤選單（Pie Menu）的指派
- 圖層系統：圖層、資料夾群組、遮色片、剪裁遮色片、26 種混合模式、調整圖層、文字圖層、鎖定功能，以及可依通道選擇輸出的圖層集
- 材質繪製：單一筆劃即可同時繪製 Color、Roughness、Metallic、Height、Normal、Emission 與自訂通道
- 濾鏡、可讀取烘焙網格貼圖（AO（環境光遮蔽）、曲率、厚度、ID 等）的產生器（Generator）、雜訊與舊化（Grunge）、智慧材質
- 3D 檢視器內建 lilToon 渲染外觀預覽，並可增加多個 3D 檢視並排顯示
- Unity Live Link：一鍵開啟場景中的模型，並將匯出的貼圖傳回 Unity（須在 Unity 中確認後才會套用到材質）
- 可透過命令列（`pigmentra-cli`）或經由 MCP 連線的 AI 助理操作圖層、遮色片與效果
- 支援 PSD 圖層、群組、遮色片與調整圖層的匯入／匯出；支援匯入舊版 YoluPainter（`.ylp`）專案，以及 ABR 與 CLIP STUDIO（`.sut`）筆刷
- 支援各通道 PNG 匯出，以及 Unity Standard、URP、HDRP 與 lilToon 的匯出範本
- 發生當機時自動復原作業進度

## 下載

Windows（64 位元）安裝程式與免安裝 zip 壓縮檔請至 [Releases](https://github.com/puetsua/Pigmentra/releases) 頁面下載。
安裝選項與更新方式請參考 [docs/en/INSTALL.md](docs/en/INSTALL.md)（[日文版](docs/INSTALL.md)）。

Linux 另提供 x86_64 的 tar.gz（`pigmentra-<版本>-x86_64-unknown-linux-gnu.tar.gz`）與實驗性的 ARM（aarch64）tar.gz（`pigmentra-<版本>-aarch64-unknown-linux-gnu-experimental.tar.gz`）。
視窗透過 X11 開啟，因此在 Wayland 桌面上會經由 XWayland 執行。應用程式不會自行更新：有新版本時，「說明」選單中會出現開啟發行頁面的項目。
ARM 版尚未在實機上執行驗證。執行所需的環境請參考 [docs/en/BUILDING.md 的 Linux 章節](docs/en/BUILDING.md#linux-experimental)。

macOS 另提供實驗性的 zip（`pigmentra-<版本>-macos-universal-experimental.zip`），內含同時支援 Apple Silicon 與 Intel 的通用版 `Pigmentra.app`。
此版本沒有 Apple 開發者簽章與公證（僅有 ad-hoc 簽章），且應用程式不會自行更新：有新版本時，「說明」選單中會出現開啟發行頁面的項目。
上游 YoluPainter 0.6.0 曾在 Apple Silicon Mac（macOS 27）上確認可開啟視窗並繪圖；尚未在 Intel Mac 上執行。

由於未經簽章，解壓縮後第一次開啟 `Pigmentra.app` 時會被 macOS 阻擋。請依下列步驟開啟（[Apple 說明](https://support.apple.com/zh-tw/guide/mac-help/mh40616/mac)）：

1. 按兩下 `Pigmentra.app`。開啟會被阻擋，請關閉訊息。
2. 選擇蘋果選單 >「系統設定」，然後按一下側邊欄中的「隱私權與安全性」。
3. 前往「安全性」區塊，然後按一下「打開」。
4. 按一下「強制打開」（嘗試開啟應用程式後約一小時內可使用）。
5. 輸入登入密碼，然後按「好」。之後按兩下即可開啟。

## 從原始碼建置

需要安裝 Rust stable 工具鏈與 C/C++ 建置環境。

```sh
cargo build --release -p pigmentra-app --locked
```

各作業系統的環境準備請參考 [docs/en/BUILDING.md](docs/en/BUILDING.md)（[日文版](docs/BUILDING.md)）；測試說明請參考 [docs/DEVELOPMENT.md](https://github.com/puetsua/Pigmentra/blob/main/docs/DEVELOPMENT.md)（日文）。

## 文件

- 英文文件：[使用指南](docs/en/GUIDE.md)、[與 Unity 協作](docs/en/UNITY.md)（Live Link）、[命令列與 AI 助理操作](docs/en/CLI.md)（`pigmentra-cli`、[透過 MCP 連線](docs/en/MCP.md)）
- 日文完整文件：[使用指南](docs/GUIDE.md)、[Unity 連携](docs/UNITY.md)、[CLI](docs/CLI.md)、[MCP](docs/MCP.md)、[PSD](docs/PSD.md)、[筆刷](docs/BRUSH.md)、[筆刷匯入](docs/BRUSH_IMPORT.md)、[子工具](docs/SUBTOOLS.md)、[漸層對應](docs/GRADIENT_MAP.md)、[3D 檢視](docs/PREVIEW.md)、[自動復原](docs/RECOVERY.md)、[另存為散布用](docs/SAVE_FOR_DISTRIBUTION.md)、[.pgt 檔案格式](docs/PGT_FORMAT.md)
- [更新紀錄（Changelog）](https://github.com/puetsua/Pigmentra/blob/main/CHANGELOG.md)

## 回報與聯絡

若有錯誤回報、開發討論或功能建議，歡迎前往 [GitHub Issues](https://github.com/puetsua/Pigmentra/issues) 提出。

## 隱私權

除了在您主動選擇檢查更新時會向 GitHub 查詢最新版本之外，本應用程式不會透過網路傳送任何資料。Live Link 透過同一台電腦上的資料夾交換檔案。外部操作僅在設定中啟用時，於 `127.0.0.1`（僅限本機）上等待連線。

## 授權與致謝

採用 [MIT License](LICENSE) 授權。Pigmentra 分支自 [YozoraKurage/YoluPainter](https://github.com/YozoraKurage/YoluPainter)（Copyright (c) 2026 Yozolab）。所使用的第三方函式庫、字型與圖示授權列於 [THIRD_PARTY.md](THIRD_PARTY.md)，且完整授權內文皆隨散布套件附上。
