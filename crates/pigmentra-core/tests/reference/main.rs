//! 正解との照合の束: 実 C# Core が書いた正解（`tests/golden/`）・収録したハッシュ（`generator-index.txt`・`procedural-index.txt`）と、
//! 全バイトで比べる試験。正解の撮り直し（`PIGMENTRA_GOLDEN_UPDATE=1`）のツール `golden_update` は束で 1 つ（書き直しの鍵を束の中で共有する）。
//!
//! 1 本の実行ファイルに束ねて、試験のファイルの数だけビルドとリンクが増えないようにしている。束の中の試験は同じプロセスで同時に走る
//! （`RUST_TEST_THREADS` の分だけ）。プロセス全体の状態を変える試験は束に入れず、`tests/` の直下に 1 ファイル 1 本で置く（理由はそのファイルの頭）。
//! 新しい試験は、内容に近い束のフォルダにファイルを置き、この `main.rs` に `mod` を 1 行足す（`edit/bundle_layout.rs` が足し忘れを見つける）。
//! 共通の部品は下で 1 度だけ宣言し、各ファイルは `use crate::<部品>;` で使う。
#[allow(dead_code)] // psd_io の試験と共有する
#[path = "../attach_support/mod.rs"]
mod attach_support;
#[path = "../golden_update/mod.rs"]
mod golden_update;
#[path = "../seam_support/mod.rs"]
mod seam_support;

mod seam_golden;
