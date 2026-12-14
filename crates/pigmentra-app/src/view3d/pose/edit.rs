//! ポーズの数値の編集と戻し（ボーンのインスペクター・BlendShape の戻し）。
//!
//! - どの変更も、ポーズの取り消しの並び（画素の取り消しとは別）の 1 段。数値の欄のドラッグは、押している間は続けて変える操作
//!   （`begin_edit`・`edit`）で、離したら 1 段にまとめる。打ち込んだ値・戻しは 1 回で 1 段。変わらなければ積まない。
//! - 戻し先は、骨ごとのファイルにあったときの変換（`Bone::rest`）と、BlendShape の初めの重み（`Rig::rest_pose`）。
//! - 回転の表示は Unity のインスペクターと同じ並びのオイラー角（度。Z・X・Y の順に当てる）。数値で入れた角は、同じ回転を別の角の
//!   組へ読み替えて見せない（`EulerHint`。入れた回転のままなら入れた角を見せ、ギズモや取り消しで回転が替わったら回転から求め直す）。
//! - 描いている最中は変えない（ポーズの決まり。理由を知らせる）。

use pigmentra_core::glam::{EulerRot, Quat, Vec3};
use pigmentra_core::skin::{BoneTransform, Pose, Rig};

use super::{begin_edit, edit, end_edit, set_pose, PoseSession};
use crate::state::AppState;

/// 骨の変換の 1 項目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Position,
    Rotation,
    Scale,
}

/// 戻す範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reset {
    /// 骨 1 つの 1 項目（位置だけ・回転だけ・大きさだけ）。
    Part(usize, Part),
    /// 骨 1 つ（位置・回転・大きさ）。
    Bone(usize),
    /// 骨とその子孫の全部。
    Subtree(usize),
    /// 全部の骨（BlendShape はそのまま）。
    AllBones,
    /// BlendShape 1 つ（メッシュの番号・メッシュの中の番号）。
    Shape(usize, usize),
    /// 全部の BlendShape（骨はそのまま）。
    AllShapes,
}

/// 入れたオイラー角（度、X・Y・Z の欄の値）と、そこから作った回転。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EulerHint {
    pub bone: usize,
    pub rotation: Quat,
    pub degrees: [f32; 3],
}

/// 回転 → Unity のインスペクターと同じ並びのオイラー角（度。−0 は 0）。
pub fn rotation_to_degrees(q: Quat) -> [f32; 3] {
    let (y, x, z) = q.to_euler(EulerRot::YXZ);
    [x, y, z].map(|r| {
        let d = r.to_degrees();
        if d == 0.0 {
            0.0
        } else {
            d
        }
    })
}

/// オイラー角（度）→ 回転（Unity の Quaternion.Euler と同じ順）。
pub fn rotation_from_degrees(d: [f32; 3]) -> Quat {
    Quat::from_euler(
        EulerRot::YXZ,
        d[1].to_radians(),
        d[0].to_radians(),
        d[2].to_radians(),
    )
    .normalize()
}

/// 欄に見せる骨のオイラー角（入れた回転のままなら入れた角、でなければ回転から）。
pub fn euler_degrees(s: &PoseSession, bone: usize) -> [f32; 3] {
    let q = s.pose().locals[bone].rotation;
    match s.euler_hint {
        Some(h) if h.bone == bone && h.rotation == q => h.degrees,
        _ => rotation_to_degrees(q),
    }
}

/// 戻したあとのポーズ。
pub fn apply_reset(rig: &Rig, pose: &Pose, what: Reset) -> Pose {
    let rest = rig.rest_pose();
    let mut next = pose.clone();
    let mut part = |bone: usize, which: Option<Part>| {
        let (Some(local), Some(base)) = (next.locals.get_mut(bone), rest.locals.get(bone)) else {
            return;
        };
        match which {
            Some(Part::Position) => local.translation = base.translation,
            Some(Part::Rotation) => local.rotation = base.rotation,
            Some(Part::Scale) => local.scale = base.scale,
            None => *local = *base,
        }
    };
    match what {
        Reset::Part(bone, which) => part(bone, Some(which)),
        Reset::Bone(bone) => part(bone, None),
        Reset::Subtree(bone) => {
            for (i, on) in rig.subtree(bone).into_iter().enumerate() {
                if on {
                    part(i, None);
                }
            }
        }
        Reset::AllBones => next.locals.clone_from(&rest.locals),
        Reset::Shape(m, k) => {
            if let (Some(w), Some(base)) = (
                next.blend_weights.get_mut(m).and_then(|v| v.get_mut(k)),
                rest.blend_weights.get(m).and_then(|v| v.get(k)),
            ) {
                *w = *base;
            }
        }
        Reset::AllShapes => next.blend_weights.clone_from(&rest.blend_weights),
    }
    next
}

/// 戻す余地があるか（今のポーズが戻し先と違うか。ボタンを押せるかの判断）。
pub fn can_reset(rig: &Rig, pose: &Pose, what: Reset) -> bool {
    apply_reset(rig, pose, what) != *pose
}

/// 戻す（取り消しの並びに 1 段。変わらなければ積まない）。描いている最中と、続けて変える操作の途中は断る。
pub fn reset(app: &mut AppState, what: Reset) {
    if app.is_stroking() {
        app.refuse(
            crate::notice::Source::Pose,
            app.lang.view_error(&super::ViewError::Stroking),
        );
        return;
    }
    let Some(s) = app.view3d.pose.session.as_ref() else {
        return;
    };
    if s.is_editing() {
        return;
    }
    let next = apply_reset(&s.rig, s.pose(), what);
    if let Err(e) = set_pose(&mut app.view3d, next) {
        app.notify(
            e.notice_kind(),
            crate::notice::Source::Pose,
            app.lang.view_error(&e),
        );
    }
}

/// インスペクターの欄の値の変更。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    Position(Vec3),
    /// X・Y・Z の度。
    Rotation([f32; 3]),
    Scale(Vec3),
}

/// 骨の変換の 1 項目を入れる（続けて変える操作の途中。欄のドラッグの間は同じ操作で、離したら `finish_live_edit` が 1 段にする）。
/// 描いている最中は断って理由を知らせる。
pub fn set_field(app: &mut AppState, bone: usize, field: Field) {
    if app.is_stroking() {
        app.refuse(
            crate::notice::Source::Pose,
            app.lang.view_error(&super::ViewError::Stroking),
        );
        return;
    }
    let Some(s) = app.view3d.pose.session.as_ref() else {
        return;
    };
    if bone >= s.pose().locals.len() {
        return;
    }
    let mut next = s.pose().clone();
    let hint = {
        let local: &mut BoneTransform = &mut next.locals[bone];
        match field {
            Field::Position(v) => {
                local.translation = v;
                None
            }
            Field::Rotation(d) => {
                local.rotation = rotation_from_degrees(d);
                Some(EulerHint {
                    bone,
                    rotation: local.rotation,
                    degrees: d,
                })
            }
            Field::Scale(v) => {
                local.scale = v;
                None
            }
        }
    };
    if next == *s.pose() {
        return;
    }
    live_edit(app, next);
    if let (Some(hint), Some(s)) = (hint, app.view3d.pose.session.as_mut()) {
        if s.pose().locals[bone].rotation == hint.rotation {
            s.euler_hint = Some(hint);
        }
    }
}

fn live_edit(app: &mut AppState, next: Pose) {
    let started = app
        .view3d
        .pose
        .session
        .as_ref()
        .is_some_and(|s| s.is_editing());
    let result = if started {
        Ok(())
    } else {
        begin_edit(&mut app.view3d)
    }
    .and_then(|()| edit(&mut app.view3d, next));
    if let Err(e) = result {
        app.notify(
            e.notice_kind(),
            crate::notice::Source::Pose,
            app.lang.view_error(&e),
        );
    }
}

/// 続けて変える操作を、ポインタのボタンが離れていれば確定する（欄のドラッグを離した・打ち込んだ値）。ギズモのドラッグは自分で終える。
pub fn finish_live_edit(app: &mut AppState, pointer_down: bool) {
    // G/R/S の途中は、決める・やめるときに自分で終える
    if pointer_down || app.view3d.pose.drag.is_some() || crate::objects::transforming(app) {
        return;
    }
    if app
        .view3d
        .pose
        .session
        .as_ref()
        .is_some_and(|s| s.is_editing())
    {
        end_edit(&mut app.view3d, true);
    }
}

