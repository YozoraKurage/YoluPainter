//! 見た目の設定の欄（右のドックの「マテリアル」のパネル）: 種類の切り替え・節の値・テクスチャのスロット・ひな形・Undo（egui_kittest）。
use crate::common;
use crate::common::drive::Drive;

use common::*;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use pigmentra_app::lang::Lang;
use pigmentra_app::look::LookOp;
use pigmentra_app::state::Action;
use pigmentra_app::PigmentraApp;
use pigmentra_core::look::LookValue;

/// 欄の下の方の行までウィンドウに入る高さで（右の欄はウィンドウの高さで切れる。マテリアルのパネルはプロパティの組の中なので、列の高さのうち組の取り分の分だけ高くしてある）。
fn harness_sized(lang: Lang, height: f32) -> Harness<'static, PigmentraApp> {
    let mut h = app(1500.0, height * 1.4, 64);
    h.set_lang(lang);
    // 右のドックの「マテリアル」のパネル
    open_material(&mut h);
    h
}

fn texts(shape: &egui::epaint::Shape, out: &mut Vec<(egui::Pos2, String)>) {
    match shape {
        egui::epaint::Shape::Vec(shapes) => {
            for s in shapes {
                texts(s, out);
            }
        }
        egui::epaint::Shape::Text(t) => out.push((t.pos, t.galley.job.text.clone())),
        _ => {}
    }
}

fn set_value(h: &mut Harness<'_, PigmentraApp>, name: &'static str, value: f32) {
    h.state_mut().apply(Action::Look(LookOp::Value {
        name,
        value: LookValue::Float(value),
        drag: false,
    }));
}

#[test]
fn every_section_with_every_feature_on_shows_names_only_in_both_languages() {
    for lang in [Lang::Ja, Lang::En] {
        let mut h = harness_sized(lang, 2400.0);
        for toggle in [
            "_UseMain2ndTex",
            "_UseMain3rdTex",
            "_UseShadow",
            "_UseRimShade",
            "_UseEmission",
            "_UseEmission2nd",
            "_UseBumpMap",
            "_UseBump2ndMap",
            "_UseAnisotropy",
            "_Anisotropy2Reflection",
            "_UseBacklight",
            "_UseReflection",
            "_ApplyReflection",
            "_UseMatCap",
            "_UseMatCap2nd",
            "_MatCapCustomNormal",
            "_UseRim",
            "_UseGlitter",
            "_Main2ndTexIsDecal",
        ] {
            set_value(&mut h, toggle, 1.0);
        }
        h.state_mut().apply(Action::Look(LookOp::Outline(true)));
        h.state_mut().apply(Action::Look(LookOp::Mode(
            pigmentra_app::look::liltoon::RenderMode::Transparent,
        )));
        set_value(&mut h, "_AlphaMaskMode", 1.0);
        h.run();
        let sections: Vec<&str> = [
            ("基本設定", "Base Setting"),
            ("ライティング・明るさ設定", "Lighting"),
            ("UV設定", "UV Setting"),
            ("メインカラー / 透過設定", "Main Color / Alpha"),
            ("影設定", "Shadow"),
            ("リムシェード", "RimShade"),
            ("発光設定", "Emission"),
            ("ノーマルマップ設定", "Normal Map"),
            ("逆光ライト", "Backlight"),
            ("光沢設定", "Reflections"),
            ("マットキャップ設定", "MatCap"),
            ("リムライト設定", "Rim Light"),
            ("ラメ設定", "Glitter"),
            ("輪郭線設定", "Outline"),
            ("距離フェード", "Distance Fade"),
        ]
        .iter()
        .map(|(ja, en)| lang.pick(*ja, *en))
        .collect();
        let mut seen = std::collections::BTreeSet::new();
        // 1 つずつ開いて、その節の文言を見る（全部を開くとウィンドウに入らない）
        for name in &sections {
            let header = h
                .get_all_by_label(name)
                .find(|n| n.accesskit_node().role() != egui::accesskit::Role::CheckBox)
                .unwrap()
                .rect();
            click(&mut h, header.center());
            h.run();
            let look = h.get_by_label(lang.pick("見た目", "Look")).rect();
            let mut all = Vec::new();
            for shape in &h.output().shapes {
                texts(&shape.shape, &mut all);
            }
            for (p, text) in all {
                if p.x >= look.left() - 4.0 && p.x <= look.right() + 4.0 && p.y >= look.top() - 2.0
                {
                    assert_plain("見た目の欄（全部の機能）", &text);
                    if lang == Lang::En {
                        assert!(!has_japanese(&text), "{name}: {text}");
                    }
                    seen.insert(text);
                }
            }
            // 閉じて次へ
            let header = h
                .get_all_by_label(name)
                .find(|n| n.accesskit_node().role() != egui::accesskit::Role::CheckBox)
                .unwrap()
                .rect();
            click(&mut h, header.center());
            h.run();
        }
        // 足した機能の名前が欄に出る
        for want in [
            lang.pick("メインカラー2nd", "Main Color 2nd"),
            lang.pick("ミラーモード", "Mirror Mode"),
            lang.pick("ノーマルマップ2nd", "Normal Map 2nd"),
            lang.pick("異方性反射", "Anisotropy"),
            lang.pick("光沢のタイプ", "Specular Mode"),
            lang.pick("指向性", "Directivity"),
            lang.pick("パーティクルサイズ", "Particle Size"),
            lang.pick("ハイライト", "Highlight"),
            lang.pick("開始距離", "Start Distance"),
            lang.pick("カスタムノーマルマップ", "Custom normal map"),
        ] {
            assert!(
                seen.iter().any(|s| s.contains(want)),
                "{want} が無い: {seen:?}"
            );
        }
    }
}
