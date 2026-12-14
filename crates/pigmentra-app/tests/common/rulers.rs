//! 定規を文書に置く試験の部品。定規はレイヤー（グループも）が持つ文書の値なので、試験は「選んでいるレイヤーに定規を置く」ところから始める。
//! 置くのはアプリの `ruler_create`（画面の定規のツールが離したときに通る道。特殊定規には印が付き、「特殊定規にスナップ」が入る）。

use pigmentra_app::state::AppState;
use pigmentra_core::glam::{DVec2, DVec3};
use pigmentra_core::{Ruler, RulerId, RulerKind};

/// 選んでいるレイヤーに定規を置く（1 回の取り消し）。置いた定規の ID。
pub fn add(app: &mut AppState, ruler: Ruler) -> RulerId {
    app.rulers.on_layer = true;
    app.ruler_create(ruler)
        .unwrap_or_else(|e| panic!("定規を置けない: {e:?} {}", app.message))
}

/// 2D の対称定規（中心 `center`、最初の線は `toward` の向き）。
pub fn symmetry_2d(
    app: &mut AppState,
    center: (f64, f64),
    toward: (f64, f64),
    lines: u8,
    line_symmetry: bool,
) -> RulerId {
    let a = DVec2::new(center.0, center.1);
    let mut r = Ruler::canvas(
        RulerId(1),
        RulerKind::Symmetry,
        a,
        a + DVec2::new(toward.0, toward.1),
    );
    r.lines = lines;
    r.line_symmetry = line_symmetry;
    add(app, r)
}

/// 線対称 2 本（向き 0°）: 中心を通る横の軸で上下に写す。
pub fn horizontal(app: &mut AppState, center_y: f64) -> RulerId {
    symmetry_2d(app, (0.0, center_y), (1.0, 0.0), 2, true)
}

/// 3D の対称定規（中心 `a`、最初の線は `a + toward`、回転の軸は `up`）。
pub fn symmetry_3d(
    app: &mut AppState,
    a: DVec3,
    toward: DVec3,
    up: DVec3,
    lines: u8,
    line_symmetry: bool,
) -> RulerId {
    let mut r = Ruler::model(RulerId(1), RulerKind::Symmetry, a, a + toward, up);
    r.lines = lines;
    r.line_symmetry = line_symmetry;
    add(app, r)
}

/// 3D の鏡（`a` を通り、法線が `normal`。線対称 2 本で、回転の軸 `up` と最初の線 `d` は鏡の面の中にとり、`up × d = normal`）。
pub fn mirror_3d(app: &mut AppState, a: DVec3, normal: DVec3) -> RulerId {
    let n = normal.normalize();
    let helper = if n.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
    let d = n.cross(helper).normalize();
    let up = d.cross(n).normalize();
    symmetry_3d(app, a, d, up, 2, true)
}
