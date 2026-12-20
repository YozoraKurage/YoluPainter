//! 画面を描かない試験の束（ウィンドウ・GPU の装置を作らない。CPU だけの文書・保存・取り込み・Live Link の通信・ソースの検査）。
//!
//! 1 本の実行ファイルに束ねて、試験の数だけリンクが増えないようにしている。ここの試験は同時に走ってよい（`RUST_TEST_THREADS` の分だけ並ぶ）。
//! ウィンドウ・`egui_kittest` の harness・wgpu の装置を使う試験は `gui_*` の束に置く（`common::gpu_thread::builder` を通す。貸し出しで 1 つずつ走る）。
//! プロセス全体の状態（rayon の全体のプール・ウィンドウの貸し出し・環境変数）を変える・数える試験は、束に入れず `tests/` の直下に 1 ファイル 1 本の
//! 実行ファイルで置く（`threads.rs`・`window_lease.rs`・`windowpos.rs`）。新しい試験は、該当する束のフォルダにファイルを足し、この `main.rs` に `mod` を 1 行足す（`bundle_layout` が足し忘れを見つける）。
#[path = "../common/mod.rs"]
#[allow(dead_code)] // 4 本の束で共有する（束ごとに使う部品が違う）
mod common;

mod dialog_folder;
mod livelink_files;
mod recovery;
mod save_reopen;

/// 画面の外枠（`PigmentraApp`）を直に持つテスト（ウィンドウを作らずフレームを回す）も、AppState の欄を運転の口で読み書きする。
impl common::drive::Drive for pigmentra_app::PigmentraApp {
    fn app(&self) -> &pigmentra_app::state::AppState {
        &self.state
    }
    fn app_mut(&mut self) -> &mut pigmentra_app::state::AppState {
        &mut self.state
    }
}
