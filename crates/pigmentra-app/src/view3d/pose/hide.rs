//! ボーンの影響で面を隠す。隠すのは 3D ビューの見え方と当たりだけ（描く・範囲のツール・スポイト・ブラシのカーソルは、隠した面を見ない）。
//! 2D のキャンバス・保存・書き出し・ポーズは変わらない。`.pgt` にも入れない。
//!
//! - 隠す面: 骨（子を含められる）の影響の重み（面の 3 頂点が、その骨の組に掛けているウェイトの平均。core の
//!   `Rig::triangle_bone_weights`）がしきい値以上の面（0 の面は隠さない）。項目ごとにしきい値を持ち、項目どうしは和。
//! - 隠し方は 2 つの組み合わせ: 手で足した項目（`HideState::entries`。骨の番号で持つ）と、入れているプリセット（`HideState::presets`。
//!   名前つきで個人の設定のフォルダに残る。骨は名前の道で持つので、同じ骨の名前の組のモデルへ持ち越せる。合わない項目は、理由を
//!   残して飛ばす）。プリセットは複数を同時に入れられ、全部の和で隠す。
//! - 全部の面が隠れてしまう隠し方は断る（3D ビューに何も残さない状態にしない）。描いている最中は変えない。
//! - 隠し方は 3D ビューごと（`ViewState::hide` の `bones`。操作は今のビューへ当たる）。見せる形への入れ方は `view3d::hide::refresh_view`
//!   （UV アイランドで隠した面との和を `View3dState::set_view_face_mask` へ。三角形の番号はマテリアルを隠す前の形のもの）。

pub mod store;

use pigmentra_core::skin::{BonePathError, Rig};

use self::store::{PresetEntry, Presets};
use crate::lang::Lang;
use crate::notice::Source;
use crate::state::AppState;
use crate::view3d::model::ViewError;

/// 新しい項目のしきい値の既定（面の 3 頂点のウェイトの平均が半分以上なら隠す）。
pub const DEFAULT_THRESHOLD: f32 = 0.5;

/// 隠す面の印（受けたままの形の三角形の通し番号ごと）。
#[derive(Debug, PartialEq)]
pub struct FaceMask {
    hidden: Vec<bool>,
    count: usize,
}

impl FaceMask {
    pub fn new(hidden: Vec<bool>) -> FaceMask {
        let count = hidden.iter().filter(|h| **h).count();
        FaceMask { hidden, count }
    }
    /// 三角形の数。
    pub fn len(&self) -> usize {
        self.hidden.len()
    }
    pub fn is_empty(&self) -> bool {
        self.hidden.is_empty()
    }
    /// 隠す三角形の数。
    pub fn hidden_count(&self) -> usize {
        self.count
    }
    pub fn is_hidden(&self, triangle: usize) -> bool {
        self.hidden.get(triangle).copied().unwrap_or(false)
    }
}

/// 隠し方の項目 1 つ（骨とその子の影響）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HideEntry {
    pub bone: usize,
    /// 0〜1。
    pub threshold: f32,
    /// 子孫の骨の影響も含めるか。
    pub children: bool,
}

/// プリセットの項目を今のモデルへ対応させられなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// 骨の名前の道に合う骨が無い。
    NotFound,
    /// 同じ名前の骨が同じ親の下に複数ある。
    Ambiguous,
}

/// 飛ばしたプリセットの項目。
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
        };
        format!("{}: {} ({reason})", self.preset, self.path)
    }
}

/// セッションの隠し方。
#[derive(Clone, Debug, PartialEq)]
pub struct HideState {
    /// 手で足した項目。
    pub entries: Vec<HideEntry>,
    /// 入れているプリセット（番号）。
    pub presets: Vec<u32>,
    /// 次に足す項目のしきい値と、子を含めるか（欄の値）。
    pub threshold: f32,
    pub children: bool,
    /// 入れているプリセットの項目のうち、今のモデルへ対応させられず飛ばしたもの。
    pub skipped: Vec<Skipped>,
}

impl Default for HideState {
    fn default() -> Self {
        HideState {
            entries: Vec::new(),
            presets: Vec::new(),
            threshold: DEFAULT_THRESHOLD,
            children: true,
            skipped: Vec::new(),
        }
    }
}

impl HideState {
    /// 何も隠していないか。
    pub fn is_clear(&self) -> bool {
        self.entries.is_empty() && self.presets.is_empty()
    }
}

/// 今の隠し方の項目の全部（手で足した項目と、入れているプリセットの項目を、骨の名前の道で今のモデルへ対応させたもの）と、
/// 対応させられず飛ばした項目。番号が無くなったプリセットは読み飛ばす。
pub fn effective(
    rig: &Rig,
    state: &HideState,
    presets: &Presets,
) -> (Vec<HideEntry>, Vec<Skipped>) {
    let mut entries: Vec<HideEntry> = state
        .entries
        .iter()
        .filter(|e| e.bone < rig.bones().len())
        .copied()
        .collect();
    let mut skipped = Vec::new();
    for id in &state.presets {
        let Some(preset) = presets.get(*id) else {
            continue;
        };
        for e in &preset.entries {
            match rig.resolve_bone_path(&e.path) {
                Ok(bone) => {
                    let entry = HideEntry {
                        bone,
                        threshold: e.threshold,
                        children: e.children,
                    };
                    if !entries.contains(&entry) {
                        entries.push(entry);
                    }
                }
                Err(err) => skipped.push(Skipped {
                    preset: preset.name.clone(),
                    path: e.path_text(),
                    reason: match err {
                        BonePathError::Ambiguous { .. } => SkipReason::Ambiguous,
                        _ => SkipReason::NotFound,
                    },
                }),
            }
        }
    }
    (entries, skipped)
}

/// 項目の和で隠す面（項目が無ければ None）。
pub fn mask_for(rig: &Rig, entries: &[HideEntry]) -> Option<FaceMask> {
    if entries.is_empty() {
        return None;
    }
    let mut hidden = vec![false; rig.triangle_count()];
    for e in entries {
        let selected = if e.children {
            rig.subtree(e.bone)
        } else {
            let mut one = vec![false; rig.bones().len()];
            if let Some(slot) = one.get_mut(e.bone) {
                *slot = true;
            }
            one
        };
        for (h, w) in hidden.iter_mut().zip(rig.triangle_bone_weights(&selected)) {
            if w > 0.0 && w >= e.threshold {
                *h = true;
            }
        }
    }
    Some(FaceMask::new(hidden))
}

/// 今のビューの、ボーンで隠す項目とプリセットを変えて面の印を作り直す（`view3d::hide::change`。描いている最中・全部の面が隠れる変え方は
/// 断って、元の隠し方へ戻す）。ボーンのあるモデルが無ければ何もしない。変えられたら true。
fn change(app: &mut AppState, f: impl FnOnce(&mut HideState)) -> bool {
    if app.view3d.pose.session.is_none() {
        return false;
    }
    let id = app.view3d.active_view();
    crate::view3d::hide::change_from(app, id, Source::Pose, |h| f(&mut h.bones))
}

/// 隠す項目を足す（同じ骨の項目があれば、しきい値と子を含めるかを入れ替える）。足した項目が単独で隠す面を 1 つも持たないときだけ知らせる
/// （すでに隠している同じ項目をもう一度足しても、面は隠れているので知らせない）。
pub fn hide_bone(app: &mut AppState, bone: usize) {
    let lang = app.lang;
    let Some(s) = app.view3d.pose.session.as_ref() else {
        return;
    };
    if bone >= s.rig.bones().len() {
        return;
    }
    let next = &app.view3d.view.hide.bones;
    let entry = HideEntry {
        bone,
        threshold: next.threshold,
        children: next.children,
    };
    let changed = change(app, |h| {
        match h.entries.iter_mut().find(|e| e.bone == bone) {
            Some(e) => *e = entry,
            None => h.entries.push(entry),
        }
    });
    if !changed {
        return;
    }
    let alone_hides_nothing = app.view3d.pose.session.as_ref().is_some_and(|s| {
        mask_for(&s.rig, std::slice::from_ref(&entry)).is_none_or(|m| m.hidden_count() == 0)
    });
    if alone_hides_nothing {
        app.warn(Source::Pose, lang.t("view3d-no-surfaces-to-hide"));
    }
}

/// 今のビューで今隠している面の数（見せる形に入れた印。UV アイランドで隠した面も数える）。
pub fn hidden_total(app: &AppState) -> usize {
    app.view3d.face_mask().map_or(0, |m| m.hidden_count())
}

/// 手で足した項目を外す。
pub fn remove_entry(app: &mut AppState, index: usize) {
    change(app, |h| {
        if index < h.entries.len() {
            h.entries.remove(index);
        }
    });
}

/// 今のビューですべて表示する（手で足した項目も、入れているプリセットも、UV アイランドで隠した面も外す。ハイドのモードの Alt+H と同じ）。
pub fn show_all(app: &mut AppState) {
    let id = app.view3d.active_view();
    crate::view3d::hide::change_from(app, id, Source::Pose, |h| {
        h.islands.clear();
        h.bones.entries.clear();
        h.bones.presets.clear();
    });
}

/// プリセットを入れる・外す（入れているプリセットは全部の和）。
pub fn toggle_preset(app: &mut AppState, id: u32) {
    if app.view3d.pose.hide_presets.get(id).is_none() {
        return;
    }
    change(app, |h| match h.presets.iter().position(|p| *p == id) {
        Some(at) => {
            h.presets.remove(at);
        }
        None => h.presets.push(id),
    });
}

/// 次に足す項目の欄の値。
pub fn set_next(app: &mut AppState, threshold: f32, children: bool) {
    let next = &mut app.view3d.view.hide.bones;
    next.threshold = threshold.clamp(0.0, 1.0);
    next.children = children;
}

/// 今の隠し方（手で足した項目と入れているプリセットの和）を、名前を付けてプリセットに保存する。骨の名前の道が決まらない骨は
/// 保存できない（知らせる）。保存できたらその番号。
pub fn save_preset(app: &mut AppState, name: &str) -> Option<u32> {
    let lang = app.lang;
    let s = app.view3d.pose.session.as_ref()?;
    let (entries, _) = effective(
        &s.rig,
        &app.view3d.view.hide.bones,
        &app.view3d.pose.hide_presets,
    );
    let mut saved: Vec<PresetEntry> = Vec::new();
    let mut unsaved: Vec<String> = Vec::new();
    for e in &entries {
        let path = s.rig.bone_path(e.bone);
        if s.rig.resolve_bone_path(&path) != Ok(e.bone) {
            unsaved.push(s.rig.bones()[e.bone].name.clone());
            continue;
        }
        let entry = PresetEntry {
            path,
            threshold: e.threshold,
            children: e.children,
        };
        if !saved.contains(&entry) {
            saved.push(entry);
        }
    }
    let fallback = lang.t("view3d-hide-set");
    let name = if name.trim().is_empty() {
        fallback
    } else {
        name
    };
    match app.view3d.pose.hide_presets.add(name, saved) {
        Ok(id) => {
            if !unsaved.is_empty() {
                let names = unsaved.join(lang.t("view3d-text"));
                app.warn(
                    Source::Pose,
                    lang.with_reason(lang.t("view3d-some-items-are-not-saved"), names),
                );
            }
            Some(id)
        }
        Err(e) => {
            app.fail(Source::Pose, crate::lang::hide_preset_save_error(lang, &e));
            None
        }
    }
}

/// プリセットを消す（入れていたら外す）。描いている最中は断り、ファイルにも一覧にも触らない。入れていたプリセットは、外せると
/// 決まってからファイルを消す（外せなければ、ファイルも一覧もそのまま）。
pub fn delete_preset(app: &mut AppState, id: u32) {
    let lang = app.lang;
    if app.is_stroking() {
        app.refuse(Source::Pose, lang.view_error(&ViewError::Stroking));
        return;
    }
    // 入れているビューから外す（外せないビューがあれば、どれも外さずファイルも残す）
    let users: Vec<crate::view3d::ViewId> = app
        .view3d
        .views()
        .filter(|v| v.hide.bones.presets.contains(&id))
        .map(|v| v.id)
        .collect();
    let mut taken = Vec::new();
    for view in users {
        if crate::view3d::hide::change_from(app, view, Source::Pose, |h| {
            h.bones.presets.retain(|p| *p != id)
        }) {
            taken.push(view);
        } else {
            for back in taken {
                let _ = crate::view3d::hide::change_from(app, back, Source::Pose, |h| {
                    h.bones.presets.push(id)
                });
            }
            return;
        }
    }
    if let Err(e) = app.view3d.pose.hide_presets.remove(id) {
        app.fail(
            Source::Pose,
            lang.with_reason(
                lang.t("view3d-cannot-delete-the-hide-set"),
                e.describe(lang),
            ),
        );
    }
}

