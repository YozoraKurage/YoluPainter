//! 2D のキャンバスと 3D ビューの描き始めの表（D1〜D24）: 同じ文書の同じ場面を 2D と 3D で動かし（文書は、多くの D が試しの立方体の 256 角。
//! D1 の後半と D21 のポーズは試しの人形の 128 角、D3 は 2 つのテクスチャセットの立方体 `two_materials`、D8 はモデルの無い文書）、断りの有る無し・
//! 断りの文・出どころ（`Source`）・描いた物・残るストロークを、1 つの D に 1 つのテストで確かめる。
//!
//! 期待は今の振る舞い（2D と 3D で揃っていない所も、今の値をそのまま書く）。2D と 3D を揃えたら、その D のテストの期待を書き換える。
//! 2D と 3D は別々に確かめ、2D と 3D を比べる `assert_eq!` は置かない（片方を揃えたとき、変わるのは片方の行だけ）。
//! 入力はペンを主にし（筆圧・接触・離し）、マウスは押しの持ち主とボタンの違いを見る所だけで使う。
use crate::common;
use crate::common::drive::Drive;
use crate::parity_input::{hold, sample, thin_brush, world};
use crate::view3d_brush::{cube_view, press_with};

use common::*;
use egui::{Modifiers, Pos2, Rect};
use egui_kittest::Harness;
use pigmentra_app::state::Action;
use pigmentra_app::{PigmentraApp, Tab};

type H = Harness<'static, PigmentraApp>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum View {
    Canvas,
    View3d,
}

const VIEWS: [View; 2] = [View::Canvas, View::View3d];

/// 同じ文書（試しの立方体を読んだ 256 角の文書・レイヤー 1 つ・細い硬いブラシ）を、2D のキャンバスか 3D ビューで前に出す。
fn scene(view: View) -> (H, Rect) {
    let (mut h, rect) = cube_view();
    thin_brush(&mut h);
    match view {
        View::View3d => (h, rect),
        View::Canvas => {
            click_tab(&mut h, Tab::Canvas);
            h.run();
            let rect = canvas_rect(&h);
            (h, rect)
        }
    }
}

/// 押す点（`x`・`y` は −1〜1）: 3D は手前の面（−Z）の上、2D は文書の真ん中のまわり（文書の幅の ±30%）。
fn spot(h: &H, view: View, rect: Rect, x: f32, y: f32) -> Pos2 {
    match view {
        View::View3d => world(h, rect, x * 0.4, y * 0.4),
        View::Canvas => {
            let s = h.app();
            let (w, hh) = (s.doc().width(), s.doc().height());
            s.view().view(rect, w, hh).to_screen(
                w as f64 * (0.5 + 0.3 * x as f64),
                hh as f64 * (0.5 + 0.3 * y as f64),
            )
        }
    }
}

/// 横に短い線（6 点）。
fn line(h: &H, view: View, rect: Rect) -> Vec<Pos2> {
    let (a, b) = (
        spot(h, view, rect, -0.5, 0.0),
        spot(h, view, rect, 0.5, 0.0),
    );
    (0..6).map(|i| a + (b - a) * (i as f32 / 5.0)).collect()
}

/// 離したあと、3D の持ち越しを塗り終えて確定するまで回す。
fn settle(h: &mut H) {
    let mut frames = 0;
    while h.app().is_stroking() && frames < 2000 {
        h.step();
        frames += 1;
    }
    h.run();
}

/// ペンで `points` をなぞる（修飾 `m` を押したまま。触れる → 動く → 離す、1 点ごとに 1 フレーム）。
fn pen_stroke(h: &mut H, points: &[Pos2], m: Modifiers) {
    hold(h, m);
    for (i, p) in points.iter().enumerate() {
        h.state().pen().push(sample(*p, true, i as u32 * 10));
        h.step();
    }
    let end = *points.last().unwrap();
    h.state()
        .pen()
        .push(sample(end, false, points.len() as u32 * 10));
    h.step();
    hold(h, Modifiers::NONE);
    settle(h);
}

// ───────── D1〜D24 ─────────

/// 点のグラデーションのレイヤーを作り、その点を編集している状態にする（点の空間はモデル）。
fn points_layer(h: &mut H) -> pigmentra_app::engine::LayerId {
    h.act(Action::M2(pigmentra_app::m2::Edit::NewFill));
    let layer = h.selected_layer().unwrap();
    h.act(Action::Fill(pigmentra_app::fillfx::FillOp::AddPoints {
        layer,
        channel: pigmentra_app::engine::Channel::Color,
    }));
    h.run();
    assert_eq!(
        h.fillfx().edit_points,
        Some((layer, pigmentra_app::engine::Channel::Color))
    );
    layer
}

fn point_count(h: &H, layer: pigmentra_app::engine::LayerId) -> usize {
    h.doc()
        .layer(layer)
        .unwrap()
        .fill_points(pigmentra_app::engine::Channel::Color)
        .map_or(0, |g| g.points.len())
}

/// D22 押した瞬間の `rulers.last_drew` の記録（「スナップする特殊定規の切り替え」が、ポインタがどちらにも乗っていないときに使う）。
/// - 2D・3D とも: 押しの入口で、持ち主がツールで描けるモード（`mode.paints()`）のとき、ペン・マウスの押しを記録する。点のグラデーションの点の押しも記録する
#[test]
fn d22_which_presses_remember_the_view_last_drawn_in() {
    use pigmentra_app::rulers::Place;
    let place = |view: View| match view {
        View::Canvas => Place::Canvas,
        View::View3d => Place::View3d,
    };
    for view in VIEWS {
        // ブラシの押し: どちらも記録する
        let (mut h, rect) = scene(view);
        h.rulers_mut().last_drew = None;
        let points = line(&h, view, rect);
        pen_stroke(&mut h, &points, Modifiers::NONE);
        assert_eq!(h.rulers().last_drew, Some(place(view)), "{view:?}: ブラシ");
        // 編集のモードの押し: どちらも記録しない
        let (mut h, rect) = scene(view);
        assert!(h.app_mut().set_mode(pigmentra_app::mode::EditorMode::Edit));
        h.run();
        h.rulers_mut().last_drew = None;
        let points = line(&h, view, rect);
        pen_stroke(&mut h, &points, Modifiers::NONE);
        assert_eq!(h.rulers().last_drew, None, "{view:?}: 編集のモード");
        // 点のグラデーション（モデルの空間の点）を編集している間の押し
        let (mut h, rect) = scene(view);
        let layer = points_layer(&mut h);
        let points_before = point_count(&h, layer);
        h.rulers_mut().last_drew = None;
        let at = spot(&h, view, rect, 0.5, 0.5);
        pen_stroke(&mut h, &[at], Modifiers::NONE);
        match view {
            View::Canvas => {
                // 2D: モデルの空間の点はキャンバスでは足さない
                assert_eq!(point_count(&h, layer), points_before, "2D: 点は足さない");
            }
            View::View3d => {
                // 3D: 面に点を足す（`begin` の前の `fillfx::points::press`）
                assert_eq!(point_count(&h, layer), points_before + 1, "3D: 点を足した");
            }
        }
        assert_eq!(
            h.rulers().last_drew,
            Some(place(view)),
            "{view:?}: 点の押しも記録する"
        );
        // マウスの押し: どちらも記録する
        let (mut h, rect) = scene(view);
        h.rulers_mut().last_drew = None;
        let at = spot(&h, view, rect, 0.0, 0.0);
        press_with(&h, at, Modifiers::NONE);
        h.step();
        assert_eq!(
            h.rulers().last_drew,
            Some(place(view)),
            "{view:?}: マウスの押し"
        );
    }
    // ポーズのモード(試しの人形)のマウスの押し: どちらも記録しない
    for view in VIEWS {
        let mut h = app(1470.0, 760.0, 128);
        h.act(Action::Pose(
            pigmentra_app::view3d::pose::PoseAction::LoadFigure,
        ));
        h.run();
        assert!(h.app_mut().set_mode(pigmentra_app::mode::EditorMode::Pose));
        if view == View::Canvas {
            click_tab(&mut h, Tab::Canvas);
        }
        h.run();
        let rect = match view {
            View::View3d => h.state().view3d_rect().unwrap(),
            View::Canvas => canvas_rect(&h),
        };
        h.rulers_mut().last_drew = None;
        press_with(&h, rect.center(), Modifiers::NONE);
        h.step();
        assert_eq!(h.rulers().last_drew, None, "{view:?}: ポーズのモード");
    }
}

// ───────── 押しの持ち主の表（`input::owner`）で変わった、マウスの途中のボタンと、ボタンを押していない間の押し ─────────
