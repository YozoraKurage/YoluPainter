//! 描き始めの確かめ: 文書を変える描き始め（ブラシ・消しゴム・図形・範囲のツール・選択範囲の塗り・グラデーション・パス）が通る確かめと、その断りの文。
//! 1 つの確かめに 1 つの関数を置き、2D のキャンバスと 3D ビュー・ツールの間で、同じ状態なら同じ文で断る（断りは呼ぶ側が `refuse` で知らせる）。
//!
//! 確かめの順（2D と 3D で同じ。3D だけの前提が先）:
//! 1. 3D だけ: モデル（無ければ何も言わない）→ 今のテクスチャセットがモデルに付いているか（`AppState::region_missing_reason`）
//! 2. 読むだけのテクスチャセット（[`read_only`]）
//! 3. 3D だけ: 押した面がほかのテクスチャセットのものか（[`other_set_face`]）
//! 4. ブラシ・消しゴムだけ: 選択ペン・クイックマスクへ回す（描くレイヤーは要らない）
//! 5. 描くレイヤー（[`selected`]。選んでいない・選んだレイヤーが文書に無いときは [`no_layer`]）→ 描けないレイヤー（[`blocker`]）
//! 6. ブラシだけ: クローンの元（3D）→ 対称と指先・クローン（[`symmetry_effect`]）→ ステンシル → core（失敗は [`cannot_paint`]）
//!
//! [`paint`] は 2 と 5（図形・範囲のツール・選択範囲の塗り）、[`layer`] は 5 だけ。

use crate::engine::{BrushEffect, LayerId, LayerKind};
use crate::lang::Lang;
use crate::rulers::Place;
use crate::state::AppState;

/// 読むだけのテクスチャセットなら、その断りの文（読むだけになった理由つき）。
#[doc(hidden)]
pub fn read_only(app: &AppState) -> Result<(), String> {
    match app.read_only_reason() {
        Some(reason) => Err(crate::lang::refusals::read_only_set(app.lang, reason)),
        None => Ok(()),
    }
}

/// 選んでいるレイヤー。選んでいない・選んだレイヤーが文書に無い（古い選び）ときは「描くレイヤーがありません」。
#[doc(hidden)]
pub fn selected(app: &AppState) -> Result<LayerId, String> {
    app.session
        .selected_layer
        .filter(|id| app.session.doc.layer(*id).is_some())
        .ok_or_else(|| no_layer(app.lang))
}

/// 選んでいるレイヤーに描けないときの短い理由（ラスターでない・描くチャンネルが無効）。選んでいない・文書に無いときは None（[`selected`] が断る）。
#[doc(hidden)]
pub fn blocker(app: &AppState) -> Option<String> {
    let id = app.session.selected_layer?;
    let layer = app.session.doc.layer(id)?;
    let lang = app.lang;
    if app.m2.edit_mask {
        return None;
    }
    if layer.kind() != LayerKind::Raster {
        return Some(lang.with_reason(
            lang.t("stroke_gate-cannot-paint-on-this-layer"),
            crate::m2::layer_kind_label(lang, layer.kind()),
        ));
    }
    let channel = app.m2.paint_channel;
    // マテリアルで塗るなら、無効のチャンネルは core が有効にする
    if !app.mat.enabled && layer.surface(channel).is_some() && !layer.is_channel_enabled(channel) {
        let channel = crate::m2::channel_name(lang, &app.session.doc, channel);
        return Some(lang.f(
            "stroke_gate-the-channel-is-off-on",
            &[("channel", &channel)],
        ));
    }
    None
}

/// 描くレイヤー（[`selected`] → [`blocker`]）。
#[doc(hidden)]
pub fn layer(app: &AppState) -> Result<LayerId, String> {
    let id = selected(app)?;
    match blocker(app) {
        Some(reason) => Err(reason),
        None => Ok(id),
    }
}

/// 塗る・消すの前の確かめ（[`read_only`] → [`layer`]）。返すのは描くレイヤー。
#[doc(hidden)]
pub fn paint(app: &AppState) -> Result<LayerId, String> {
    read_only(app)?;
    layer(app)
}

/// 「描くレイヤーがありません」。
#[doc(hidden)]
pub fn no_layer(lang: Lang) -> String {
    lang.t("stroke_gate-no-layer-to-paint-on").into()
}

/// 押した面がほかのテクスチャセット（`name`）のものだという断り。
#[doc(hidden)]
pub fn other_set_face(lang: Lang, name: &str) -> String {
    let name = lang.quote(name);
    lang.f(
        "stroke_gate-this-face-belongs-to-another",
        &[("name", &name)],
    )
}

/// 対称が効いているときに、指先・クローンで描き始めない（写しごとに読み元と動きが要るので、core も断る）。`place` は描くビュー、`drawing` は
/// 描くレイヤー、`erase` は消す側か（消す側は効果を使わず色を塗る側なので断らない）。
///
/// 2D のキャンバスで効く対称は、2D の対称定規と、今のテクスチャセットの面のモデルがあるときの 3D の対称定規（core の `Brush::validate` と同じ条件）。
/// 3D ビューで効く対称は、3D の対称定規と 2D の対称定規（UV の平面）。
#[doc(hidden)]
pub fn symmetry_effect(
    app: &AppState,
    place: Place,
    drawing: LayerId,
    erase: bool,
) -> Result<(), String> {
    let effect = matches!(
        app.m2.brush.effect,
        BrushEffect::Smudge { .. } | BrushEffect::Clone { .. }
    );
    if erase || !effect {
        return Ok(());
    }
    let active = app.rulers_active_for(place, Some(drawing));
    let canvas = active.canvas_symmetry.is_some_and(|s| s.enabled());
    let surface = active.surface_symmetry.is_some_and(|s| s.enabled())
        && (place == Place::View3d || app.region_model().is_some());
    if canvas || surface {
        return Err(app.lang.t("stroke_gate-smudge-and-clone-do-not").into());
    }
    Ok(())
}

/// 描き始めが断られた・失敗したときの文（「描けません（理由）」）。
#[doc(hidden)]
pub fn cannot_paint(lang: Lang, reason: &str) -> String {
    lang.with_reason(lang.t("stroke_gate-cannot-paint"), reason)
}
