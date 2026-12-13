//! 2D のキャンバスの定規のツール: 押した所に編集できる定規のつまみ（`HANDLE_POINTS` の内）があればそのつまみをドラッグ、無ければ新しい定規を引く。
//! ドラッグの間は形だけを重ね（文書を変えない）、離したとき 1 回の取り消しで作る・動かす。Esc・フォーカスの喪失・ツールの切り替えは
//! `AppState::drafting_cancel` が捨てる。

use egui::Pos2;
use pigmentra_core::glam::DVec2;
use pigmentra_core::{LayerId, Ruler, RulerKind, RulerPlace};

use super::active::canvas_points;
use super::ops::new_ruler;
use super::{Grab, Handle, RulerAction, RulerDrag, RulerState, HANDLE_POINTS};
use crate::canvas::view::CanvasView;
use crate::state::key::Modifiers;
use crate::state::{Action, AppState, StrokeSource};

/// 種類ごとの、つまみの位置（文書の座標）。
pub fn handles(r: &Ruler) -> Vec<(Handle, DVec2)> {
    let Some((a, b)) = canvas_points(r) else {
        return Vec::new();
    };
    match r.kind {
        // 直線・平行線は、2 点の真ん中に全体を動かすつまみも付く
        RulerKind::Line | RulerKind::Parallel => {
            vec![(Handle::A, a), (Handle::B, b), (Handle::Mid, (a + b) * 0.5)]
        }
        RulerKind::Perspective if !r.two_points => vec![(Handle::A, a)],
        _ => vec![(Handle::A, a), (Handle::B, b)],
    }
}

/// つまみを動かしたあとの 2 点（`delta` は押した所からの動き。向きを決めるつまみ B は、向きの丸め `round` を通す）。
#[doc(hidden)]
pub fn moved_points(
    r: &Ruler,
    handle: Handle,
    delta: DVec2,
    round: &dyn Fn(DVec2, DVec2) -> DVec2,
) -> (DVec2, DVec2) {
    let (a, b) = canvas_points(r).unwrap_or((DVec2::ZERO, DVec2::X));
    let whole = (a + delta, b + delta);
    match (r.kind, handle) {
        (RulerKind::Line, Handle::A) => (a + delta, b),
        (RulerKind::Line, Handle::B) => (a, round(a, b + delta)),
        (_, Handle::Mid) => whole,
        // 平行線・同心円・対称の A は中心（向きや半径はそのまま）、1 点のパースも消失点ごと
        (RulerKind::Perspective, Handle::A) if r.two_points => (a + delta, b),
        (_, Handle::A) => whole,
        (RulerKind::Perspective, Handle::B) => (a, b + delta),
        (_, Handle::B) => (a, round(a, b + delta)),
    }
}

/// 向き `a`→`b` を、Shift なら 45 度、角度の刻みが入っていれば刻みの倍数へ丸めた `b`（長さは保つ）。
pub fn round_direction(a: DVec2, b: DVec2, shift: bool, step: Option<u32>) -> DVec2 {
    let d = b - a;
    let length = d.length();
    if length < 1e-9 {
        return b;
    }
    let quantum = if shift {
        45.0
    } else if let Some(step) = step {
        step as f64
    } else {
        return b;
    };
    let angle = (d.y.atan2(d.x).to_degrees() / quantum).round() * quantum;
    let radians = angle.to_radians();
    // 軸の向きは正確な値で
    let (sin, cos) = match angle.rem_euclid(360.0) {
        0.0 => (0.0, 1.0),
        90.0 => (1.0, 0.0),
        180.0 => (0.0, -1.0),
        270.0 => (-1.0, 0.0),
        _ => radians.sin_cos(),
    };
    a + DVec2::new(cos, sin) * length
}

/// ドラッグの今の定規（新しいものも、動かしている既存のものも）。
pub fn dragged_ruler(state: &RulerState, drag: &RulerDrag) -> Ruler {
    let step = state.angle_step.then_some(state.step);
    let round = |a: DVec2, b: DVec2| round_direction(a, b, drag.shift, step);
    match &drag.grab {
        Some(grab) => {
            let (a, b) = moved_points(
                &grab.original,
                grab.handle,
                drag.current - drag.start,
                &round,
            );
            let mut r = grab.original.clone();
            r.place = RulerPlace::Canvas { a, b };
            r
        }
        None => new_ruler(state, drag.start, round(drag.start, drag.current)),
    }
}

/// 押した所に掴めるつまみがあるか（編集できる定規のつまみのうち、画面で `HANDLE_POINTS` の内の一番近いもの。選んでいる定規が先）。
fn grab_at(app: &AppState, view: &CanvasView, pos: Pos2) -> Option<Grab> {
    let mut best: Option<(f32, bool, Grab)> = None;
    for shown in app.rulers_shown(super::Place::Canvas) {
        if !shown.editable {
            continue;
        }
        for (handle, point) in handles(shown.ruler) {
            let distance = view.to_screen(point.x, point.y).distance(pos);
            if distance >= HANDLE_POINTS {
                continue;
            }
            let better = best.as_ref().is_none_or(|(near, was_selected, _)| {
                distance < *near - 0.5
                    || (distance < *near + 0.5 && shown.selected && !was_selected)
            });
            if better {
                best = Some((
                    distance,
                    shown.selected,
                    Grab {
                        owner: shown.owner,
                        original: shown.ruler.clone(),
                        handle,
                    },
                ));
            }
        }
    }
    best.map(|(_, _, grab)| grab)
}

/// 押した（定規のツール）。
pub fn press(app: &mut AppState, view: &CanvasView, pos: Pos2, source: StrokeSource, m: Modifiers) {
    if app.is_stroking() || app.rulers.drag.is_some() {
        return;
    }
    let (x, y) = view.to_canvas(pos);
    let p = DVec2::new(x, y);
    let grab = grab_at(app, view, pos);
    if let Some(g) = &grab {
        app.rulers.selected = Some((g.owner, g.original.id));
    }
    app.rulers.drag = Some(RulerDrag {
        source,
        start: p,
        current: p,
        shift: m.shift,
        grab,
    });
}

/// 動いた（この入力で始めたドラッグだけ）。
pub fn moved(app: &mut AppState, view: &CanvasView, pos: Pos2, source: StrokeSource, m: Modifiers) {
    if let Some(d) = app.rulers.drag.as_mut().filter(|d| d.source == source) {
        let (x, y) = view.to_canvas(pos);
        d.current = DVec2::new(x, y);
        d.shift = m.shift;
    }
}

/// 離した: 新しい定規を作る・つまみを動かす（引いた長さが短すぎる・動かしていないときは何もしない）。
pub fn release(
    app: &mut AppState,
    view: &CanvasView,
    pos: Pos2,
    source: StrokeSource,
    m: Modifiers,
) {
    if app.rulers.drag.as_ref().is_none_or(|d| d.source != source) {
        return;
    }
    moved(app, view, pos, source, m);
    let Some(drag) = app.rulers.drag.take() else {
        return;
    };
    let ruler = dragged_ruler(&app.rulers, &drag);
    if ruler.validate().is_err() {
        return;
    }
    match drag.grab {
        Some(grab) => {
            if ruler != grab.original {
                app.apply(Action::Ruler(RulerAction::Replace {
                    owner: grab.owner,
                    ruler,
                    coalesce: false,
                }));
            }
        }
        None => app.apply(Action::Ruler(RulerAction::Create(ruler))),
    }
}

/// 掴んでいる既存の定規の持ち主とつまみ（描画が、掴んでいる定規を動かした形に替える）。
pub fn grabbed(app: &AppState) -> Option<(LayerId, Ruler)> {
    let drag = app.rulers.drag.as_ref()?;
    let grab = drag.grab.as_ref()?;
    Some((grab.owner, dragged_ruler(&app.rulers, drag)))
}
