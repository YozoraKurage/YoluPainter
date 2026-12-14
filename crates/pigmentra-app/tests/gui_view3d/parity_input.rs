//! 2D のキャンバスと 3D ビューの入力を揃える: 3D の Shift + 押しの直線（マウスもペンも。前の終点から、前が無ければ 45° 刻みの固定）・Ctrl（ペンは描かず、
//! マウスは描く）・タッチの力が筆圧になること・バケツの近い色・クローンの設定（揃える・全レイヤーを読む）が 2D と 3D で一つであること。
//! 実際の入力（マウスのイベント・ペンの点・Touch）を流して確かめる。
use crate::common::drive::Drive;
use crate::view3d_brush::screen_of;

use egui::{Event, Modifiers, Pos2, Rect};
use egui_kittest::Harness;
use pigmentra_app::engine::Tilt;
use pigmentra_app::pen::PenSample;
use pigmentra_app::PigmentraApp;
use pigmentra_core::glam::Vec3;

type H = Harness<'static, PigmentraApp>;

pub(crate) fn hold(h: &mut H, m: Modifiers) {
    h.event(Event::ModifiersChanged(m));
    h.step();
}

/// 細い線で見分けやすくする（文書は 256 角）。
pub(crate) fn thin_brush(h: &mut H) {
    h.brush_mut().radius = 2.0;
    h.brush_mut().hardness = 1.0;
    h.m2_mut().random_seed = false;
}

pub(crate) fn sample(at: Pos2, contact: bool, time_ms: u32) -> PenSample {
    PenSample {
        pos: [at.x, at.y],
        pressure: if contact { 1.0 } else { 0.0 },
        tilt: Tilt::default(),
        rotation: None,
        contact,
        eraser: false,
        barrel: false,
        pointer_id: 5,
        time_ms,
    }
}

pub(crate) fn world(h: &H, rect: Rect, x: f32, y: f32) -> Pos2 {
    screen_of(h, rect, Vec3::new(x, y, -0.5))
}

// ───────── バケツの近い色 ─────────

// ───────── クローンの設定を 2D と 3D で共有する ─────────
