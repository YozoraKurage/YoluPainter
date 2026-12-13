//! 回転のギズモ（ポーズのモードの 3D ビュー）: 選んだ骨の原点に、骨のローカルの X・Y・Z の輪と、画面に向いた輪を出す。
//! 輪を左ドラッグすると、その軸のまわりに回す。輪の外を押すと、その面をいちばん動かす骨を選ぶ。
//!
//! - 角度は「掴んだ輪の点を、ポインタについて行かせる」: 掴んだ点での回転の向き（軸 × 中心からの向き）を画面へ写した向きに、
//!   ポインタの動きを写して、その向きの 1 ラジアンあたりの画素で割る。輪が真横を向いていても同じ式で回る。
//! - ドラッグの間は、始まりのポーズに合計の角度を 1 回で当て直す（少しずつ足さないので、ずれが溜まらない）。Esc で始まりへ戻す。
//!   Ctrl を押している間は 5° 刻み。
//! - 回す計算は core の `Rig::rotate_bone_world`。ここは画面の幾何と入力だけ。

use egui::{Color32, Pos2, Rect, Shape, Stroke, Ui};
use pigmentra_core::geometry::{pick, CameraView};
use pigmentra_core::glam::{Mat4, Vec2, Vec3};
use pigmentra_core::skin::{Pose, Rig};

use super::pose;
use crate::state::AppState;

/// 骨の輪の画面での半径（点）。
pub const RING_RADIUS: f32 = 64.0;
/// 画面に向いた輪の半径（点）。
pub const VIEW_RING_RADIUS: f32 = 80.0;
/// 輪を掴める距離（点）。
pub const PICK_DISTANCE: f32 = 7.0;
const SEGMENTS: usize = 64;
#[doc(hidden)]
pub const SNAP_DEGREES: f32 = 5.0;

/// 輪の色（X・Y・Z・画面）。
pub const AXIS_COLORS: [Color32; 4] = [
    Color32::from_rgb(228, 82, 82),
    Color32::from_rgb(110, 200, 90),
    Color32::from_rgb(80, 140, 240),
    Color32::from_rgb(200, 200, 205),
];
const ACTIVE: Color32 = Color32::from_rgb(250, 210, 70);

/// ギズモのドラッグの途中。
#[derive(Clone, Debug)]
pub struct GizmoDrag {
    pub bone: usize,
    /// 0・1・2 = 骨の X・Y・Z、3 = 画面に向いた軸。
    pub axis: usize,
    axis_world: Vec3,
    /// 掴んだ点での回転の向き（画面の単位の向き）と、1 ラジアンあたりの画素。
    tangent: Vec2,
    pub pixels_per_radian: f32,
    start_pointer: Vec2,
    start: Pose,
    world: Vec<Mat4>,
    /// 今の角度（ラジアン）。
    pub angle: f32,
}

/// 輪の幾何（画面の点は表示域の左上から）。
pub struct Rings {
    pub bone: usize,
    pub center: Vec3,
    pub center_screen: Vec2,
    pub axes: [Vec3; 4],
    /// 輪ごとの世界の点と画面の点（カメラの側の半分か）。
    pub points: [Vec<(Vec3, Vec2, bool)>; 4],
}

/// 選んだ骨のギズモの輪（モデル・選んだ骨が無い・骨がカメラの後ろなら None）。
pub fn rings(rig: &Rig, pose: &Pose, bone: usize, view: &CameraView) -> Option<Rings> {
    let world = rig.world_matrices(pose).ok()?;
    let center = Rig::bone_origin(&world, bone);
    let center_screen = view.to_screen(center)?;
    let per_unit = view.world_radius_to_screen(center, 1.0);
    if per_unit <= 0.0 {
        return None;
    }
    let q = Rig::world_rotation(&world, bone);
    let toward_camera = view.to_viewer(center).normalize_or_zero();
    let axes = [q * Vec3::X, q * Vec3::Y, q * Vec3::Z, -view.forward];
    let points = std::array::from_fn(|i| {
        let a = axes[i];
        let radius = if i == 3 {
            VIEW_RING_RADIUS
        } else {
            RING_RADIUS
        } / per_unit;
        let u = a.any_orthonormal_vector();
        let v = a.cross(u);
        (0..=SEGMENTS)
            .filter_map(|k| {
                let t = std::f32::consts::TAU * k as f32 / SEGMENTS as f32;
                let p = center + (u * t.cos() + v * t.sin()) * radius;
                let s = view.to_screen(p)?;
                let front = i == 3 || (p - center).dot(toward_camera) >= -1e-6 * radius;
                Some((p, s, front))
            })
            .collect()
    });
    Some(Rings {
        bone,
        center,
        center_screen,
        axes,
        points,
    })
}

fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let d = b - a;
    let t = if d.length_squared() > 0.0 {
        ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + d * t - p).length()
}

/// ポインタに近い輪（前の半分を先に。PICK_DISTANCE 以内）と、その輪のいちばん近い世界の点。
pub fn pick_ring(r: &Rings, p: Vec2) -> Option<(usize, Vec3)> {
    let mut best: Option<(usize, Vec3, f32, bool)> = None;
    for (axis, pts) in r.points.iter().enumerate() {
        for w in pts.windows(2) {
            let d = segment_distance(p, w[0].1, w[1].1);
            let front = w[0].2 && w[1].2;
            if d > PICK_DISTANCE {
                continue;
            }
            let better = match best {
                None => true,
                Some((_, _, bd, bf)) => (front && !bf) || (front == bf && d < bd),
            };
            if better {
                best = Some((axis, w[0].0, d, front));
            }
        }
    }
    best.map(|(a, w, _, _)| (a, w))
}

fn local(rect: Rect, p: Pos2) -> Vec2 {
    Vec2::new(p.x - rect.left(), p.y - rect.top())
}

#[doc(hidden)]
pub fn camera_view(app: &AppState, rect: Rect) -> CameraView {
    app.view3d.view.camera.view(rect.width(), rect.height())
}

/// 今のギズモの輪（ポーズのモードで、ボーンを選んでいるとき。シェルフでポーズのプリセットを見せているビューでは出さない: そのビューの
/// 形は今のポーズでないので、回しても見えている形は動かない）。
pub fn current_rings(app: &AppState, rect: Rect) -> Option<Rings> {
    if app.view3d.view.pose != super::hide::ViewPose::Current {
        return None;
    }
    let s = app.view3d.pose.session.as_ref()?;
    let bone = s.selected?;
    rings(&s.rig, s.pose(), bone, &camera_view(app, rect))
}

/// 掴んだ点をポインタについて行かせる回転の向き（画面の単位の向き）と、1 ラジアンあたりの画素。掴んだ点での回転の向きは
/// 軸 × 中心からの向き（長さは半径なので、ε 進むと ε ラジアン）。それを画面へ写す。輪が真横を向いていて、掴んだ点が奥行きの
/// 向きへ動く（画面ではほとんど動かない）ときは、中心を囲む向き（中心からポインタへの向きに直交する向き）と、中心からポインタ
/// までの画素で代える。
#[doc(hidden)]
pub fn grab_motion(
    view: &CameraView,
    axis: Vec3,
    center: Vec3,
    center_screen: Vec2,
    grabbed: Vec3,
    pointer: Vec2,
) -> (Vec2, f32) {
    let t = axis.cross(grabbed - center);
    let eps = 1e-3;
    match (view.to_screen(grabbed), view.to_screen(grabbed + t * eps)) {
        (Some(s0), Some(s1)) if (s1 - s0).length() / eps > 1.0 => {
            ((s1 - s0).normalize(), (s1 - s0).length() / eps)
        }
        _ => {
            let d = pointer - center_screen;
            (
                Vec2::new(-d.y, d.x).normalize_or_zero(),
                d.length().max(1.0),
            )
        }
    }
}

/// 左ボタンを押した（ポーズのモード）: 輪の上ならドラッグを始め、外なら面をいちばん動かす骨を選ぶ。
pub fn press(app: &mut AppState, rect: Rect, at: Pos2) {
    if app.is_stroking() {
        return;
    }
    let p = local(rect, at);
    let view = camera_view(app, rect);
    if let Some(r) = current_rings(app, rect) {
        if let Some((axis, grabbed)) = pick_ring(&r, p) {
            let Some(s) = app.view3d.pose.session.as_ref() else {
                return;
            };
            let a = r.axes[axis];
            let world = match s.rig.world_matrices(s.pose()) {
                Ok(w) => w,
                Err(e) => {
                    let e: super::model::ViewError = e.into();
                    app.notify(
                        e.notice_kind(),
                        crate::notice::Source::Pose,
                        app.lang.view_error(&e),
                    );
                    return;
                }
            };
            let start = s.pose().clone();
            let (tangent, ppr) = grab_motion(&view, a, r.center, r.center_screen, grabbed, p);
            if let Err(e) = pose::begin_edit(&mut app.view3d) {
                app.notify(
                    e.notice_kind(),
                    crate::notice::Source::Pose,
                    app.lang.view_error(&e),
                );
                return;
            }
            app.view3d.pose.drag = Some(GizmoDrag {
                bone: r.bone,
                axis,
                axis_world: a,
                tangent,
                pixels_per_radian: ppr,
                start_pointer: p,
                start,
                world,
                angle: 0.0,
            });
            return;
        }
    }
    // 輪の外: ボーンの丸が先、丸の外は面の下のボーンを選ぶ
    if let Some(bone) = super::bone_marks::bone_at(app, rect, at).or_else(|| bone_at(app, rect, at))
    {
        if let Some(s) = app.view3d.pose.session.as_mut() {
            s.selected = Some(bone);
            reveal(s, bone);
        }
    }
}

/// 画面の点の下の面のボーン（見えている形で当て、三角形の番号をスキンと同じ受けたままの形の番号へ直す。隠したマテリアルや
/// ボーンの影響で隠した面は見えないので当たらない）。
pub fn bone_at(app: &AppState, rect: Rect, at: Pos2) -> Option<usize> {
    let model = app.view3d.model.as_ref()?;
    let view = camera_view(app, rect);
    let hit = pick(&model.geometry, &view, local(rect, at))?;
    let triangle = app.view3d.full_triangle(hit.triangle)?;
    app.view3d
        .pose
        .session
        .as_ref()?
        .rig
        .bone_at_triangle(triangle, hit.barycentric)
}

/// 木で骨が見えるように、親を全部開く。
pub fn reveal(s: &mut pose::PoseSession, bone: usize) {
    let mut p = s.rig.bones()[bone].parent;
    while let Some(i) = p {
        s.expanded.insert(i as usize);
        p = s.rig.bones()[i as usize].parent;
    }
    s.reveal = Some(bone);
}

/// ドラッグの途中（snap は 5° 刻み）。
pub fn drag_to(app: &mut AppState, rect: Rect, at: Pos2, snap: bool) {
    let Some(d) = app.view3d.pose.drag.as_mut() else {
        return;
    };
    let moved = local(rect, at) - d.start_pointer;
    let mut angle = moved.dot(d.tangent) / d.pixels_per_radian;
    if snap {
        let step = SNAP_DEGREES.to_radians();
        angle = (angle / step).round() * step;
    }
    if angle == d.angle {
        return;
    }
    d.angle = angle;
    let Some(s) = app.view3d.pose.session.as_ref() else {
        return;
    };
    let mut next = d.start.clone();
    s.rig
        .rotate_bone_world(&mut next, &d.world, d.bone, d.axis_world, angle);
    if let Err(e) = pose::edit(&mut app.view3d, next) {
        app.notify(
            e.notice_kind(),
            crate::notice::Source::Pose,
            app.lang.view_error(&e),
        );
    }
}

/// ドラッグを終える（commit でなければ始まりへ戻す）。
pub fn release(app: &mut AppState, commit: bool) {
    if app.view3d.pose.drag.take().is_some() {
        pose::end_edit(&mut app.view3d, commit);
    }
}

/// ギズモと、選んだ骨の線（親と子へ）を描く。hover はポインタ（輪を強調する）。
pub fn draw(ui: &Ui, app: &mut AppState, rect: Rect, hover: Option<Pos2>) {
    let Some(r) = current_rings(app, rect) else {
        app.view3d.pose.hover_axis = None;
        return;
    };
    let painter = ui.painter_at(rect);
    let to = |s: Vec2| Pos2::new(rect.left() + s.x, rect.top() + s.y);
    let view = camera_view(app, rect);
    // 骨の線
    if let Some(s) = &app.view3d.pose.session {
        if let Ok(world) = s.rig.world_matrices(s.pose()) {
            let line = Stroke::new(1.5, Color32::from_white_alpha(170));
            let mut others: Vec<usize> =
                s.rig.children(r.bone).iter().map(|&c| c as usize).collect();
            others.extend(s.rig.bones()[r.bone].parent.map(|p| p as usize));
            for o in others {
                if let Some(e) = view.to_screen(Rig::bone_origin(&world, o)) {
                    painter.line_segment([to(r.center_screen), to(e)], line);
                    painter.circle_filled(to(e), 2.5, Color32::from_white_alpha(170));
                }
            }
        }
    }
    let active = app.view3d.pose.drag.as_ref().map(|d| d.axis);
    let hovered = if active.is_none() {
        hover.and_then(|h| pick_ring(&r, local(rect, h)).map(|(a, _)| a))
    } else {
        None
    };
    app.view3d.pose.hover_axis = hovered;
    // 後ろの半分を先に、薄く
    for pass in [false, true] {
        for (axis, pts) in r.points.iter().enumerate() {
            let strong = active == Some(axis) || hovered == Some(axis);
            let color = if active == Some(axis) {
                ACTIVE
            } else {
                AXIS_COLORS[axis]
            };
            let width = if strong { 3.0 } else { 2.0 };
            let mut run: Vec<Pos2> = Vec::new();
            let flush = |run: &mut Vec<Pos2>| {
                if run.len() > 1 {
                    let c = if pass {
                        color
                    } else {
                        color.gamma_multiply(0.3)
                    };
                    painter.add(Shape::line(std::mem::take(run), Stroke::new(width, c)));
                }
                run.clear();
            };
            for &(_, s, front) in pts {
                if front == pass {
                    run.push(to(s));
                } else {
                    flush(&mut run);
                }
            }
            flush(&mut run);
        }
    }
    painter.circle_filled(to(r.center_screen), 3.5, ACTIVE);
}
