//! 2D のキャンバスと 3D ビューを揃える（その 2）: 3D でもクイックマスクのブラシ・消しゴムが選択ペン・選択消しとして働くこと、2D の対称と
//! 3D の対称がどちらのビューのストロークにも効くこと（両方なら写しの数は掛け算）、3D でも予算を超えたらストロークごと取り消すこと。
//! 実際の入力（3D ビューと 2D のキャンバスのマウスのイベント）を流して確かめる。
use crate::common;
use crate::common::drive::Drive;
use crate::view3d_brush::{cube_view, screen_of};

use common::*;
use egui::{Pos2, Rect};
use egui_kittest::Harness;
use pigmentra_app::engine::composite_pixel;
use pigmentra_app::state::Action;
use pigmentra_app::{PigmentraApp, Tab};
use pigmentra_core::glam::{DVec3, Vec3};

type H = Harness<'static, PigmentraApp>;

const SIZE: u32 = 256;

fn st(h: &H) -> &pigmentra_app::state::AppState {
    h.app()
}

fn message(h: &H) -> String {
    st(h).message().to_owned()
}

/// 文書の全画素の合成（レイヤーの画素が変わっていないかの比較）。
fn snapshot(h: &H) -> Vec<u8> {
    let doc = st(h).doc();
    doc.composite(doc.bounds()).unwrap()
}

fn alpha(h: &H, x: u32, y: u32) -> u8 {
    composite_pixel(st(h).doc(), x, y)[3]
}

fn painted(h: &H) -> Vec<(u32, u32, u8)> {
    let mut out = Vec::new();
    for y in 0..SIZE {
        for x in 0..SIZE {
            let a = alpha(h, x, y);
            if a > 0 {
                out.push((x, y, a));
            }
        }
    }
    out
}

/// 立方体の面の点（手前の面なら facing は −Z）の、文書の画素の座標（UV × 文書の大きさ）。
fn texel_of(h: &H, p: Vec3, facing: Vec3) -> (f64, f64) {
    let model = st(h).view3d().model.as_ref().expect("モデル");
    let hit = model
        .geometry
        .find_closest_point(p, 0.01, facing, 1 << 20, None)
        .unwrap()
        .expect("面の点");
    (hit.uv.x as f64 * SIZE as f64, hit.uv.y as f64 * SIZE as f64)
}

fn thin_hard_brush(h: &mut H) {
    let s = h.app_mut();
    s.brush_mut().radius = 4.0;
    s.brush_mut().hardness = 1.0;
    s.brush_mut().opacity = 1.0;
    s.m2_mut().random_seed = false;
    s.color_mut().set_main([0.9, 0.1, 0.1, 1.0]);
}

/// 3D の鏡（X に直交する面、モデルの原点）。
fn mirror_3d(h: &mut H) {
    common::rulers::mirror_3d(h.app_mut(), DVec3::ZERO, DVec3::X);
    h.run();
}

/// 2D のキャンバスの文書の点の、画面の点。
fn canvas_screen(h: &H, (x, y): (f64, f64)) -> Pos2 {
    let r = canvas_rect(h);
    let s = st(h);
    s.view()
        .view(r, s.doc().width(), s.doc().height())
        .to_screen(x, y)
}

/// 3D ビューの面の点を押して離す。
fn click_3d(h: &mut H, rect: Rect, p: Vec3) {
    let at = screen_of(h, rect, p);
    click(h, at);
}

/// 2D のキャンバスの文書の点を押して離す。
fn click_2d(h: &mut H, texel: (f64, f64)) {
    let at = canvas_screen(h, texel);
    click(h, at);
}

// ───────── クイックマスク ─────────

// ───────── 対称 ─────────

#[test]
fn symmetric_strokes_from_both_views_survive_save_and_reopen() {
    let dir = crate::common::tmp::test_dir("parity-symmetry");
    let path = dir.join("sym.pgt");
    let (mut h, rect) = cube_view();
    thin_hard_brush(&mut h);
    mirror_3d(&mut h);
    common::rulers::horizontal(h.app_mut(), SIZE as f64 / 2.0);
    h.run();
    click_3d(&mut h, rect, Vec3::new(0.25, 0.1, -0.5));
    click_tab(&mut h, Tab::Canvas);
    h.run();
    let a = texel_of(&h, Vec3::new(0.3, -0.2, -0.5), Vec3::NEG_Z);
    click_2d(&mut h, a);
    let saved = snapshot(&h);
    assert!(painted(&h).len() > 40);
    h.act(Action::SaveProjectAs(path.clone()));
    assert!(message(&h).starts_with("保存しました"), "{}", message(&h));
    let mut again = app(800.0, 600.0, SIZE);
    again.act(Action::OpenProject(path.clone()));
    again.run();
    assert_eq!(snapshot(&again), saved, "{}", message(&again));
    let _ = std::fs::remove_dir_all(dir);
}

// ───────── 予算 ─────────
