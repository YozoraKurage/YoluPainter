[English](README.md) | [繁體中文（台灣）](README.zh-TW.md) | 日本語

# Pigmentra

[![CI](https://github.com/puetsua/Pigmentra/actions/workflows/main-tested.yml/badge.svg?branch=main)](https://github.com/puetsua/Pigmentra/actions/workflows/main-tested.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Pigmentra は、2D のキャンバスと 3D のモデルにテクスチャを描くペイントアプリです。Unity と Live Link でつなげます。

> [YozoraKurage/YoluPainter](https://github.com/YozoraKurage/YoluPainter)（作者: Yozolab）からのフォークで、[Puetsua](https://github.com/puetsua) が開発しています。

## 主な機能

- 2D と 3D のペイント。筆圧と傾き、対称、定規、ステンシル
- レイヤー、マスク、クリッピング、26 の合成モード、調整レイヤー、テキストレイヤー
- Color・Roughness・Metallic・Height・Normal・Emission とユーザーチャンネルを 1 回のストロークで描く
- フィルター、焼いたメッシュマップを読む Generator、ノイズとグランジ、スマートマテリアル
- Unity との Live Link と、3D ビューでの lilToon の見た目
- PSD の読み書き、YoluPainter（`.ylp`）プロジェクトと ABR・CLIP STUDIO のブラシの取り込み
- コマンドライン（`pigmentra-cli`）と、MCP でつなぐ AI のアシスタントからの操作

## ダウンロード

Windows のインストーラーと zip は [Releases](https://github.com/puetsua/Pigmentra/releases) にあります。
Linux と Mac は試用向けです。[docs/INSTALL.md](docs/INSTALL.md) を見てください（署名のない Mac のアプリの開き方もあります）。

## ソースからのビルド

```sh
cargo build --release -p pigmentra-app --locked
```

Rust の stable と C/C++ のビルド環境が要ります。[docs/BUILDING.md](docs/BUILDING.md) を見てください。

## 文書

[使い方](docs/GUIDE.md) · [Unity](docs/UNITY.md) · [CLI](docs/CLI.md) · [MCP](docs/MCP.md) · [変更の記録](https://github.com/puetsua/Pigmentra/blob/main/CHANGELOG.md) · [Issues](https://github.com/puetsua/Pigmentra/issues)

## プライバシー

ネットワークにつなぐのは、GitHub へ更新を確かめるときだけです。Live Link と外からの操作は、この PC の中で閉じています。

## 許諾

[MIT](LICENSE)。YoluPainter（Copyright (c) 2026 Yozolab）からのフォークです。ライブラリ・フォント・アイコンの許諾は [THIRD_PARTY.md](THIRD_PARTY.md) にあります。
