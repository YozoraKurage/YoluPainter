//! 塗りつぶしレイヤーの画像と投影・デカール・形のギズモ・グラデーションのツールを、ウィンドウ（egui_kittest。描画は wgpu のソフトの描画）で本物のポインタとキーで
//! 操作する試験。画面なしの試験は `fillfx.rs`。マップ（位置・法線）は、立方体を CPU で焼いた結果を文書の効果の入力へ足して使う。
use crate::common;
use crate::common::drive::Drive;

use common::*;
use egui::{vec2, Pos2, Rect};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use pigmentra_app::bake::{BakeAction, BakeBackend};
use pigmentra_app::engine::Channel;
use pigmentra_app::fillfx::{inputs, FillOp};
use pigmentra_app::state::Action;
use pigmentra_app::{PigmentraApp, Tab};
use pigmentra_core::fill_image::ProjectionMode;
use pigmentra_core::generator::MapState;
use pigmentra_core::mesh_maps::MeshMapKind;
use pigmentra_core::MapInput;

fn quad() -> Vec<u8> {
    vec![
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
    ]
}

/// 試しの立方体を焼いて（位置・法線）文書の入力へ足し、3D のタブを前へ出したウィンドウ。右（+X）と手前（−Z）の面が見えるカメラ。
fn window() -> (Harness<'static, PigmentraApp>, Rect) {
    let mut h = app(1280.0, 1500.0, 64);
    {
        let s = h.app_mut();
        s.bake_mut().backend = BakeBackend::Cpu;
        s.act(Action::LoadDemoModel);
        s.bake_mut().settings.maps = vec![MeshMapKind::WorldNormal, MeshMapKind::Position];
        s.bake_mut().settings.padding = 4;
        s.act(Action::Bake(BakeAction::Start));
        s.wait_bake();
        let mut inputs = s.doc().effect_inputs().clone();
        for kind in [MeshMapKind::Position, MeshMapKind::WorldNormal] {
            let map = s.sets().current().mesh_maps.get(kind).unwrap().clone();
            inputs = inputs
                .with_map(MapInput::from_baked(&map, MapState::Current).unwrap())
                .unwrap();
        }
        s.doc_mut().set_effect_inputs(inputs).unwrap();
        s.view3d_mut().view.camera.yaw = -40.0;
        s.view3d_mut().view.camera.pitch = 15.0;
    }
    click_tab(&mut h, Tab::View3d);
    // 右上の組はテクスチャセットが前なので、棚（アセット）のタブを前へ出す
    click_tab(&mut h, Tab::Assets);
    h.run();
    let rect = h.state().view3d_rect().expect("3D のタブを描いた");
    (h, rect)
}

#[test]
fn the_fill_panel_draws_in_both_languages_without_clipped_text() {
    for lang in [pigmentra_app::lang::Lang::Ja, pigmentra_app::lang::Lang::En] {
        let (mut h, _) = window();
        {
            let s = h.app_mut();
            s.act(Action::M2Ui(pigmentra_app::m2::UiOp::Language(lang)));
            s.act(Action::M2(pigmentra_app::m2::Edit::NewFill));
            let layer = s.selected_layer().unwrap();
            let rid = s
                .shelf_mut()
                .add_image(lang, "tile", &quad(), 2, 2)
                .unwrap();
            let id = inputs::image_id(&rid).unwrap();
            s.act(Action::Fill(FillOp::Image {
                layer,
                channel: Channel::Color,
                image: Some(id),
            }));
            s.act(Action::Fill(FillOp::ProjectionMode {
                layer,
                mode: ProjectionMode::Decal,
            }));
            s.act(Action::M2Ui(pigmentra_app::m2::UiOp::PaintChannel(
                Channel::Roughness,
            )));
            s.act(Action::Fill(FillOp::AddGradient {
                layer,
                channel: Channel::Roughness,
            }));
            for key in ["fill-image", "fill-projection", "fill-gradient"] {
                s.ui_mut().sections.insert(key, true);
            }
            s.m2_mut().props_scroll = 0.0;
        }
        h.run();
        let want = lang.pick("投影", "Projection");
        assert!(
            h.query_all_by_label(want).next().is_some(),
            "{lang:?}: {want}"
        );
        // 描いた全部の文字が、その部品の描く範囲の中に収まる
        let mut clipped = Vec::new();
        for shape in &h.output().shapes {
            collect_clipped(&shape.shape, shape.clip_rect, &mut clipped);
        }
        assert!(clipped.is_empty(), "{lang:?}: {clipped:?}");
        // 英語の画面に日本語が残らない（画面の文言。ユーザーの付けた名前を除く）
        if lang == pigmentra_app::lang::Lang::En {
            for shape in &h.output().shapes {
                let mut texts = Vec::new();
                collect_texts(&shape.shape, &mut texts);
                for t in texts {
                    assert!(
                        !common::has_japanese(&t) || t.contains("tile"),
                        "英語の画面に日本語: {t}"
                    );
                }
            }
        }
        for (k, scroll) in [0.0f32, 420.0, 900.0].into_iter().enumerate() {
            h.message_mut().clear();
            h.m2_mut().props_scroll = scroll;
            h.run();
            // 右の列（プロパティ）に描いた文字は、行の名前・状態・短い理由だけ（使い方の説明・開発用の数・長い文が無い）
            let mut shown = 0;
            for shape in &h.output().shapes {
                let mut texts = Vec::new();
                collect_texts_at(&shape.shape, &mut texts);
                for (at, text) in texts {
                    if at.x > rx() + 20.0
                        && shape
                            .clip_rect
                            .intersects(Rect::from_min_size(at, vec2(1.0, 1.0)))
                    {
                        common::assert_plain(&format!("{lang:?} 欄 {k}"), &text);
                        shown += 1;
                    }
                }
            }
            assert!(
                shown > 15,
                "{lang:?} {k}: 欄の文字を集められていない（{shown}）"
            );
            // 棚の素材の絵は別のスレッドで作る。できるまで待ってから撮る
            h.shelf_mut().wait_inspections();
            h.run();
            // 英語の絵は撮らない（欄の並びは文字の長さで変わらない。英語の画面に日本語が残らないことは上で確かめる）
            if lang == pigmentra_app::lang::Lang::Ja {
                let rect = crate::common::shot::group(&h, pigmentra_app::Tab::Properties);
                common::shot::region(&mut h, &format!("fillfx_panel_ja_{k}"), rect);
            }
        }
    }
}

fn collect_texts_at(shape: &egui::epaint::Shape, out: &mut Vec<(Pos2, String)>) {
    match shape {
        egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| collect_texts_at(s, out)),
        egui::epaint::Shape::Text(t) => out.push((t.pos, t.galley.job.text.clone())),
        _ => {}
    }
}

fn collect_texts(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
    match shape {
        egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| collect_texts(s, out)),
        egui::epaint::Shape::Text(t) => out.push(t.galley.job.text.clone()),
        _ => {}
    }
}

fn collect_clipped(shape: &egui::epaint::Shape, clip: Rect, out: &mut Vec<String>) {
    match shape {
        egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| collect_clipped(s, clip, out)),
        egui::epaint::Shape::Text(t) => {
            let bounds = Rect::from_min_size(t.pos, t.galley.size());
            // 横に切れる文字を見る（縦はスクロールで欄の端に半分かかることがある）。見える行の文字は、全部が横に収まっていること
            let visible = clip.intersects(bounds);
            if visible
                && bounds.width() > 0.0
                && (bounds.left() < clip.left() - 1.0 || bounds.right() > clip.right() + 1.0)
            {
                out.push(format!("{} {:?} {:?}", t.galley.job.text, bounds, clip));
            }
        }
        _ => {}
    }
}
