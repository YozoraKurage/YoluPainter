//! ポーズのプリセット: 今のポーズ（骨ごとの位置・回転・大きさ）に名前を付けて、個人の設定のフォルダに残し、あとで当てる。
//! 保存の形と置き場は `store`、左右の名前の決まりは `mirror`。ここは、ポーズ ⇄ 項目の変換と、メニューや欄からの操作。
//!
//! - 項目は骨ごとの「休みの形（`Bone::rest`）からの差」。休みの形と違う骨だけを持つ: 平行移動は差（足し算）、回転は骨のローカルの差
//!   （休みの回転の逆 × 今の回転。当てるときは 休みの回転 × 差）、大きさは比。骨は名前の道で持つので、骨の名前の組が同じモデルへ
//!   当てられる。BlendShape の重みは持たない（当てても今のまま）。
//! - 当てるのは「休みの形 + 項目」: 項目に無い骨は休みの形へ戻る（保存したポーズそのもの）。合わない骨（名前の道に合う骨が無い・同じ
//!   名前が並ぶ）は飛ばして理由を残し（欄の知らせ）、1 つも合わないときはポーズを変えない。当てるのはポーズの取り消しの 1 段。描いている
//!   最中と、続けて変える操作の途中は当てない。
//! - 左右を反転して当てる: 名前の決まり（`mirror`）で対になる骨へ、差の x を反転して（平行移動は x の符号、回転は y・z の符号）当てる。
//!   対にならない骨はそのまま当てる。左右の休みの形が鏡像でない対（ローカルの軸の向きが鏡像でないリグ）は、取り違えないよう理由つきで
//!   飛ばす。親の鎖が左右対称なリグが前提（親の骨の休みの形までは確かめない）。

pub mod mirror;
pub mod store;

use pigmentra_core::glam::{Quat, Vec3};
use pigmentra_core::skin::{BonePathError, BoneTransform, Pose, Rig};

use self::store::PoseEntry;
use crate::lang::Lang;
use crate::notice::Source;
use crate::state::AppState;
use crate::view3d::model::ViewError;

/// 名前を付けないで保存したときの名前。
pub fn default_name(lang: Lang) -> &'static str {
    lang.t("view3d-pose")
}

/// 項目を骨に対応させられなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// 骨の名前の道に合う骨が無い。
    NotFound,
    /// 同じ名前の骨が同じ親の下に複数ある。
    Ambiguous,
    /// 左右反転の相手の骨が無い。
    MirrorNotFound,
    /// 左右反転の相手の名前の骨が複数ある。
    MirrorAmbiguous,
    /// 左右の骨の休みの形が鏡像でない。
    MirrorAsymmetric,
    /// 同じ骨へ当てる項目が 2 つ以上ある（先のものを当てた）。
    Overlap,
    /// ファイルのポーズの BlendShape に、メッシュの名前と名前の組が合うものが無い。
    ShapeNotFound,
    /// ファイルのポーズの BlendShape に、メッシュの名前と名前の組が合うものが複数ある。
    ShapeAmbiguous,
    /// ファイルのポーズの欄のテイクが、モデルに無い。
    TakeNotFound,
}

/// 飛ばした項目。
#[derive(Clone, Debug, PartialEq)]
pub struct Skipped {
    pub preset: String,
    pub path: String,
    pub reason: SkipReason,
}

impl Skipped {
    pub fn describe(&self, lang: Lang) -> String {
        let reason = match self.reason {
            SkipReason::NotFound => lang.t("view3d-bone-not-found"),
            SkipReason::Ambiguous => lang.t("view3d-several-bones-share-the-name"),
            SkipReason::MirrorNotFound => lang.t("view3d-no-mirrored-bone"),
            SkipReason::MirrorAmbiguous => lang.t("view3d-several-bones-share-the-mirrored"),
            SkipReason::MirrorAsymmetric => lang.t("view3d-rest-poses-are-not-mirror"),
            SkipReason::Overlap => lang.t("view3d-two-entries-target-the-same"),
            SkipReason::ShapeNotFound => lang.t("view3d-blendshape-not-found"),
            SkipReason::ShapeAmbiguous => lang.t("view3d-several-blendshapes-share-the-name"),
            SkipReason::TakeNotFound => lang.t("view3d-take-not-found"),
        };
        format!("{}: {} ({reason})", self.preset, self.path)
    }
}

/// 休みの形からの差を、骨の変換の形で。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Delta {
    translation: Vec3,
    rotation: Quat,
    scale: Vec3,
}

/// 大きさの比（休みの大きさが 0 の軸は、比を表せないので 1）。
fn ratio(value: f32, base: f32) -> f32 {
    if base.abs() > 1.0e-8 {
        value / base
    } else {
        1.0
    }
}

/// 休みの形から今の変換への差。
fn delta_of(rest: &BoneTransform, local: &BoneTransform) -> Delta {
    let mut rotation = (rest.rotation.inverse() * local.rotation).normalize();
    if rotation.w < 0.0 {
        // q と -q は同じ回転（ファイルの値を 1 通りに）
        rotation = -rotation;
    }
    Delta {
        translation: local.translation - rest.translation,
        rotation,
        scale: Vec3::new(
            ratio(local.scale.x, rest.scale.x),
            ratio(local.scale.y, rest.scale.y),
            ratio(local.scale.z, rest.scale.z),
        ),
    }
}

/// 休みの形に差を重ねた変換。
fn compose(rest: &BoneTransform, d: &Delta) -> BoneTransform {
    BoneTransform {
        translation: rest.translation + d.translation,
        rotation: (rest.rotation * d.rotation).normalize(),
        scale: rest.scale * d.scale,
    }
}

/// 左右（x の符号）を反転した差。
fn mirrored(d: &Delta) -> Delta {
    Delta {
        translation: Vec3::new(-d.translation.x, d.translation.y, d.translation.z),
        rotation: Quat::from_xyzw(d.rotation.x, -d.rotation.y, -d.rotation.z, d.rotation.w),
        scale: d.scale,
    }
}

/// 左右の骨の休みの形が鏡像か（`source` を左右反転したものが `target` に近いか）。
fn rest_is_mirror(source: &BoneTransform, target: &BoneTransform) -> bool {
    let m = mirrored(&Delta {
        translation: source.translation,
        rotation: source.rotation,
        scale: source.scale,
    });
    let tolerance = 1.0e-3 * (1.0 + target.translation.length().max(source.translation.length()));
    (m.translation - target.translation).length() <= tolerance
        && m.rotation.dot(target.rotation).abs() >= 0.9999
        && (m.scale - target.scale).abs().max_element() <= 1.0e-3
}

/// 項目の変換（`Delta`）。
fn entry_delta(e: &PoseEntry) -> Delta {
    Delta {
        translation: e.translation,
        rotation: e.rotation,
        scale: e.scale,
    }
}

/// 休みの形と違う骨があるか（BlendShape は見ない）。
pub fn has_bone_changes(rig: &Rig, pose: &Pose) -> bool {
    pose.locals
        .iter()
        .zip(rig.bones())
        .any(|(local, bone)| *local != bone.rest)
}

/// 今のポーズの、休みの形と違う骨の項目（骨の並びの順）。名前の道が骨に決まらない骨（同じ親の下に同じ名前がある）は項目にできず、
/// その名前を返す。
pub fn entries_from_pose(rig: &Rig, pose: &Pose) -> (Vec<PoseEntry>, Vec<String>) {
    let mut entries = Vec::new();
    let mut unsaved = Vec::new();
    for (i, (local, bone)) in pose.locals.iter().zip(rig.bones()).enumerate() {
        if *local == bone.rest {
            continue;
        }
        let path = rig.bone_path(i);
        if rig.resolve_bone_path(&path) != Ok(i) {
            unsaved.push(bone.name.clone());
            continue;
        }
        let d = delta_of(&bone.rest, local);
        entries.push(PoseEntry {
            path,
            translation: d.translation,
            rotation: d.rotation,
            scale: d.scale,
        });
    }
    (entries, unsaved)
}

/// 項目を当てたポーズ。
#[derive(Debug)]
pub struct Built {
    pub pose: Pose,
    /// 骨へ当てた項目の数。
    pub applied: usize,
    pub skipped: Vec<Skipped>,
}

/// 休みの形に項目を重ねたポーズ（BlendShape の重みは `current` のまま）。合わない項目は飛ばして理由を `skipped` へ。
pub fn build_pose(
    rig: &Rig,
    current: &Pose,
    preset: &str,
    entries: &[PoseEntry],
    mirror: bool,
) -> Built {
    let mut pose = rig.rest_pose();
    pose.blend_weights = current.blend_weights.clone();
    let mut taken = vec![false; rig.bones().len()];
    let mut applied = 0;
    let mut skipped = Vec::new();
    for e in entries {
        let target_path = if mirror {
            mirror::mirror_path(&e.path)
        } else {
            None
        };
        let flipped = target_path.is_some();
        let path = target_path.as_deref().unwrap_or(&e.path);
        let skip = |reason| Skipped {
            preset: preset.to_owned(),
            path: e.path_text(),
            reason,
        };
        let bone = match rig.resolve_bone_path(path) {
            Ok(b) => b,
            Err(err) => {
                let ambiguous = matches!(err, BonePathError::Ambiguous { .. });
                skipped.push(skip(match (flipped, ambiguous) {
                    (false, false) => SkipReason::NotFound,
                    (false, true) => SkipReason::Ambiguous,
                    (true, false) => SkipReason::MirrorNotFound,
                    (true, true) => SkipReason::MirrorAmbiguous,
                }));
                continue;
            }
        };
        let mut d = entry_delta(e);
        if flipped {
            // 左右の休みの形が鏡像でなければ、反転した差は別の向きの回転になる（元の骨が今のモデルにあるときだけ確かめられる）
            if let Ok(source) = rig.resolve_bone_path(&e.path) {
                if !rest_is_mirror(&rig.bones()[source].rest, &rig.bones()[bone].rest) {
                    skipped.push(skip(SkipReason::MirrorAsymmetric));
                    continue;
                }
            }
            d = mirrored(&d);
        }
        if taken[bone] {
            skipped.push(skip(SkipReason::Overlap));
            continue;
        }
        taken[bone] = true;
        pose.locals[bone] = compose(&rig.bones()[bone].rest, &d);
        applied += 1;
    }
    Built {
        pose,
        applied,
        skipped,
    }
}

/// ポーズを変えている最中（ギズモのドラッグ・欄のドラッグ）か。
fn is_editing(app: &AppState) -> bool {
    app.view3d.pose.drag.is_some()
        || app
            .view3d
            .pose
            .session
            .as_ref()
            .is_some_and(|s| s.is_editing())
}

/// 今のポーズを名前を付けてプリセットに保存する（名前が空なら既定の名前。同じ名前があれば番号を付ける）。名前の道が決まらない骨は
/// 保存できない（知らせる）。保存できたらその番号。
pub fn save_preset(app: &mut AppState, name: &str) -> Option<u32> {
    let lang = app.lang;
    let s = app.view3d.pose.session.as_ref()?;
    if is_editing(app) {
        return None;
    }
    let (entries, unsaved) = entries_from_pose(&s.rig, s.pose());
    let name = if name.trim().is_empty() {
        default_name(lang)
    } else {
        name
    };
    match app.view3d.pose.pose_presets.add(name, entries) {
        Ok(id) => {
            if !unsaved.is_empty() {
                let names = unsaved.join(lang.t("view3d-text"));
                app.warn(
                    Source::Pose,
                    lang.with_reason(lang.t("view3d-some-bones-are-not-saved"), names),
                );
            }
            Some(id)
        }
        Err(e) => {
            app.fail(Source::Pose, crate::lang::pose_preset_save_error(lang, &e));
            None
        }
    }
}

/// プリセットを今のポーズで上書きする（名前はそのまま）。上書きできたら true。
pub fn overwrite_preset(app: &mut AppState, id: u32) -> bool {
    let lang = app.lang;
    let Some(s) = app.view3d.pose.session.as_ref() else {
        return false;
    };
    if is_editing(app) || app.view3d.pose.pose_presets.get(id).is_none() {
        return false;
    }
    let (entries, unsaved) = entries_from_pose(&s.rig, s.pose());
    match app.view3d.pose.pose_presets.replace(id, entries) {
        Ok(()) => {
            let name = app
                .view3d
                .pose
                .pose_presets
                .get(id)
                .map(|p| p.name.clone())
                .unwrap_or_default();
            let mut text = lang.f("view3d-overwrote-pose-with-the-current", &[("name", &name)]);
            if unsaved.is_empty() {
                app.info(Source::Pose, text);
            } else {
                // 上書きしたが、保存できないボーンがある: 気をつけること
                let names = unsaved.join(lang.t("view3d-text"));
                text += lang.t("view3d-text-2");
                text += &lang.with_reason(lang.t("view3d-some-bones-are-not-saved"), names);
                app.warn(Source::Pose, text);
            }
            true
        }
        Err(e) => {
            app.fail(Source::Pose, crate::lang::pose_preset_save_error(lang, &e));
            false
        }
    }
}

/// プリセットの名前を変える（同じ名前があれば番号を付ける）。変えられたら true。
pub fn rename_preset(app: &mut AppState, id: u32, name: &str) -> bool {
    let lang = app.lang;
    match app.view3d.pose.pose_presets.rename(id, name) {
        Ok(_) => true,
        Err(e) => {
            app.fail(
                Source::Pose,
                lang.with_reason(lang.t("view3d-cannot-rename-the-pose"), e.describe(lang)),
            );
            false
        }
    }
}

/// プリセットを消す（ファイルも）。消せたら true。
pub fn delete_preset(app: &mut AppState, id: u32) -> bool {
    let lang = app.lang;
    match app.view3d.pose.pose_presets.remove(id) {
        Ok(()) => {
            if app.view3d.pose.preset_rename == Some(id) {
                app.view3d.pose.preset_rename = None;
            }
            true
        }
        Err(e) => {
            app.fail(
                Source::Pose,
                lang.with_reason(lang.t("view3d-cannot-delete-the-pose"), e.describe(lang)),
            );
            false
        }
    }
}

/// プリセットをポーズに当てる（`mirror` なら左右を反転して）。ポーズの取り消しの 1 段。描いている最中・変えている最中は当てない。
/// 1 つも合わない項目だけのプリセットは、ポーズを変えず理由だけ残す。当てられたら true。
pub fn apply_preset(app: &mut AppState, id: u32, mirror: bool) -> bool {
    let lang = app.lang;
    if app.is_stroking() {
        app.refuse(Source::Pose, lang.view_error(&ViewError::Stroking));
        return false;
    }
    if is_editing(app) {
        return false;
    }
    let Some(preset) = app.view3d.pose.pose_presets.get(id).cloned() else {
        return false;
    };
    let Some(s) = app.view3d.pose.session.as_ref() else {
        return false;
    };
    let built = build_pose(&s.rig, s.pose(), &preset.name, &preset.entries, mirror);
    let skipped = built.skipped.len();
    let nothing_fits = built.applied == 0 && !preset.entries.is_empty();
    let name = &preset.name;
    let tail = {
        let mut t = String::new();
        if mirror {
            t += lang.t("view3d-mirrored");
        }
        if skipped > 0 {
            t += &lang.f("view3d-skipped-bones", &[("skipped", &skipped)]);
        }
        t
    };
    let mut result = Ok(());
    if !nothing_fits {
        result = super::set_pose(&mut app.view3d, built.pose);
    }
    if let Some(s) = app.view3d.pose.session.as_mut() {
        s.preset_notes = built.skipped;
    }
    match result {
        Ok(()) if nothing_fits => {
            app.refuse(
                Source::Pose,
                lang.f(
                    "view3d-no-bone-fits-pose",
                    &[("name", &name), ("tail", &tail)],
                ),
            );
            false
        }
        Ok(()) => {
            // 飛ばしたボーンがあれば気をつけること
            let text = lang.f("view3d-applied-pose", &[("name", &name), ("tail", &tail)]);
            if skipped > 0 {
                app.warn(Source::Pose, text);
            } else {
                app.info(Source::Pose, text);
            }
            true
        }
        Err(e) => {
            app.notify(e.notice_kind(), Source::Pose, lang.view_error(&e));
            false
        }
    }
}

