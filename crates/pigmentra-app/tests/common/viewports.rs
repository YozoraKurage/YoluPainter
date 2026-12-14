//! 外へ出したウィンドウ（immediate の viewport）を、試験の中で本物の別のパスとして回す。
//!
//! kittest は根の viewport だけを回し、既定では子の viewport を根の中の egui のウィンドウに埋める。ここでは `Context::set_immediate_viewport_renderer`
//! に「子の viewport を、試験が決めた入力で `run_ui` する」口を入れ、埋め込みを切る。子ウィンドウの入力（キー・ポインタ・閉じる頼み）と、
//! ウィンドウの位置（内側の矩形）は試験が `Driver` に入れる。子ウィンドウの絵は撮らない（根の絵だけ）。子のパスが出したテクスチャの差分は、根の描画器へ
//! 先に渡す（子のパスが先に取った差分を、根の描画が使えるように）。
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use egui::{Event, Rect, TexturesDelta, ViewportId};
use egui_kittest::TestRenderer;

/// 子ウィンドウ 1 つの、試験が決める様子。
#[derive(Clone, Debug, Default)]
pub struct Child {
    /// 内側の矩形（仮想スクリーンの点。メインウィンドウと同じ拡大率）。
    pub inner: Option<Rect>,
    pub focused: bool,
    /// 次のパスで渡す入力。
    pub events: Vec<Event>,
    /// 次のパスで閉じる頼みを渡す。
    pub close: bool,
    /// 最大化中か。
    pub maximized: bool,
}

#[derive(Default)]
struct State {
    children: HashMap<ViewportId, Child>,
    /// 回った子のパス（古い順）。
    ran: Vec<ViewportId>,
    /// 子のパスのテクスチャの差分（根の描画器が先に当てる）。
    deltas: Vec<TexturesDelta>,
}

/// 子ウィンドウの入力と、回ったパスの記録。
#[derive(Clone, Default)]
pub struct Driver(Arc<Mutex<State>>);

impl Driver {}

/// 子のパスのテクスチャの差分を、根の差分より先に当てる描画器。
pub struct Forwarding<R> {
    inner: R,
    driver: Driver,
}

impl<R: TestRenderer> TestRenderer for Forwarding<R> {
    fn setup_eframe(&self, cc: &mut eframe::CreationContext<'_>, frame: &mut eframe::Frame) {
        self.inner.setup_eframe(cc, frame);
    }

    fn handle_delta(&mut self, delta: &mut TexturesDelta) {
        let pending = std::mem::take(&mut self.driver.0.lock().unwrap().deltas);
        for mut d in pending {
            self.inner.handle_delta(&mut d);
        }
        self.inner.handle_delta(delta);
    }

    fn render(
        &mut self,
        ctx: &egui::Context,
        output: &egui::FullOutput,
    ) -> Result<image::RgbaImage, String> {
        self.inner.render(ctx, output)
    }
}
