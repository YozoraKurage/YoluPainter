//! 3D ビューの効果ブラシ（ぼかし・指先・クローン）と 3D の対称定規（鏡・回転）の操作（egui_kittest。試しの立方体の上で）。
//! 面のダブの計算は core の `tests/surface_stroke.rs` が見る。ここは、画面の入力・状態・知らせ・Undo がつながっていること。
use crate::common;
use crate::common::drive::Drive;

use common::*;
use egui::{pos2, Event, Modifiers, PointerButton, Pos2, Rect};
use egui_kittest::Harness;
use pigmentra_app::PigmentraApp;
use pigmentra_core::glam::Vec3;

const SIZE: u32 = 256;

/// 3D のタブを出し、試しの立方体を読み、右（+X）と手前（−Z）の面が見えるカメラにする。
pub(crate) fn cube_view() -> (Harness<'static, PigmentraApp>, Rect) {
    let mut h = app(1470.0, 760.0, SIZE);
    h.view3d_mut().load_demo();
    h.view3d_mut().view.camera.yaw = -40.0;
    h.view3d_mut().view.camera.pitch = 15.0;
    click_tab(&mut h, pigmentra_app::Tab::View3d);
    h.run();
    let rect = h.state().view3d_rect().expect("3D のタブを描いた");
    (h, rect)
}

pub(crate) fn screen_of(h: &Harness<'_, PigmentraApp>, rect: Rect, p: Vec3) -> Pos2 {
    let view = h.view3d().view.camera.view(rect.width(), rect.height());
    let s = view.to_screen(p).expect("カメラの前");
    pos2(rect.left() + s.x, rect.top() + s.y)
}

pub(crate) fn press_with(h: &Harness<'_, PigmentraApp>, at: Pos2, modifiers: Modifiers) {
    h.event(Event::PointerMoved(at));
    h.event(Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed: true,
        modifiers,
    });
}
