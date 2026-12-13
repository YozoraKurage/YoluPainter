[English](README.md) | [繁體中文（台灣）](README.zh-TW.md) | 日本語

# Pigmentra

[![CI](https://github.com/puetsua/Pigmentra/actions/workflows/main-tested.yml/badge.svg?branch=main)](https://github.com/puetsua/Pigmentra/actions/workflows/main-tested.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Pigmentra は、2D のキャンバスと 3D のモデルにテクスチャを描くペイントアプリです。
Unity とつなぐと、描いた色をシーンのアバターの本物のマテリアルで見ながら描けます。

> 本プロジェクトは [YozoraKurage/YoluPainter](https://github.com/YozoraKurage/YoluPainter)（作者: Yozolab）からフォークして [Puetsua](https://github.com/puetsua) が継続開発している派生版です。

Windows を主な対象にしています。Mac と Linux は試用向けです。

## 主な機能

- 2D と 3D のペイント。筆圧と傾きに応えるブラシ、色の混ぜ、ぼかし・指先・クローン、対称、ステンシル
- レイヤー、グループ、マスク、クリッピング、26 の合成モード、調整レイヤー、ロック
- Color・Roughness・Metallic・Height・Normal・Emission とユーザーチャンネルを 1 回のストロークでまとめて描くマテリアルのペイント
- フィルター、焼いたメッシュマップ（AO・曲率・厚み・ID など）を読む Generator、ノイズとグランジ、スマートマテリアル
- 3D ビューでの lilToon の見た目
- Unity との Live Link。モデルを 1 回の操作で開き、描いた色をシーンのマテリアルに映します（元のアセットは変えません）
- PSD のレイヤー・グループ・マスク・調整の読み書き、YoluPainter（`.ylp`）プロジェクトの取り込み、ABR のブラシと CLIP STUDIO のブラシ（.sut）の取り込み
- チャンネルごとの PNG と、Unity Standard・URP・HDRP・lilToon 向けのテンプレートの書き出し
- 落ちたときの自動の復旧

## ダウンロード

Windows（64 ビット）のインストーラーと zip は [Releases](https://github.com/puetsua/Pigmentra/releases) にあります。
インストールの選択肢と更新は [docs/INSTALL.md](docs/INSTALL.md) を見てください。

## ソースからのビルド

Rust の stable と C/C++ のビルド環境が要ります。

```sh
cargo build --release -p pigmentra-app --locked
```

OS ごとの準備は [docs/BUILDING.md](docs/BUILDING.md)、試験と Unity 用のブリッジは [docs/DEVELOPMENT.md](https://github.com/puetsua/Pigmentra/blob/main/docs/DEVELOPMENT.md) にあります。

## 文書

- [機能と操作](docs/GUIDE.md)
- [Unity との連携](docs/UNITY.md)（Live Link・Unity 版との `.pgt` の受け渡し）
- [コマンドラインと AI からの操作](docs/CLI.md)（`pigmentra-cli`・[MCP サーバー](docs/MCP.md)）
- [PSD](docs/PSD.md)、[ブラシ](docs/BRUSH.md)、[ブラシの取り込み](docs/BRUSH_IMPORT.md)、[サブツール](docs/SUBTOOLS.md)、[グラデーションマップ](docs/GRADIENT_MAP.md)、[3D ビュー](docs/PREVIEW.md)、[復旧](docs/RECOVERY.md)、[画面](docs/WINDOW.md)、[配布用に保存](docs/SAVE_FOR_DISTRIBUTION.md)、[.pgt の形式](docs/PGT_FORMAT.md)
- [変更の記録](https://github.com/puetsua/Pigmentra/blob/main/CHANGELOG.md)

## お問い合わせ

不具合の報告、開発に関する質問、機能の要望は [GitHub Issues](https://github.com/puetsua/Pigmentra/issues) へどうぞ。

## プライバシー

更新の確認を選んだときに GitHub へ最新の版を問い合わせるほかは、ネットワークへ情報を送りません。Live Link は同じ PC の中だけで通信します。

## 許諾・謝辞

[MIT License](LICENSE)。Pigmentra は [YozoraKurage/YoluPainter](https://github.com/YozoraKurage/YoluPainter)（Copyright (c) 2026 Yozolab）からのフォークです。使っているライブラリ・フォント・アイコンの許諾は [THIRD_PARTY.md](THIRD_PARTY.md) にあり、配布物には許諾の全文を同梱しています。
