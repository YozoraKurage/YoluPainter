//! 重なった UV の画面: ベイクのウィンドウの「重なった UV」の欄（決め方・0〜1 の外のアイランド・手で選んだアイランドの一覧・UV の見取り図とアイランドのメニュー）、
//! ポリゴン塗りつぶしの右クリックのアイランドのメニュー（2D・3D）、2D のキャンバスの重なりの色とアイランドの縁、表示のメニューの入切、設定の色の並び、
//! 描いたときの知らせ。日本語と英語の絵。操作の中身（焼いた値・保存・選び替え）は `headless/overlap_uv.rs`。
use crate::common;
use crate::common::drive::Drive;

use common::*;
use egui_kittest::Harness;
use pigmentra_app::bake::window::Page;
use pigmentra_app::bake::BakeAction;
use pigmentra_app::lang::Lang;
use pigmentra_app::state::Action;
use pigmentra_app::view3d::model::ViewModel;
use pigmentra_app::PigmentraApp;
use pigmentra_core::geometry::{ModelMesh, Submesh};
use pigmentra_core::glam::{Vec2, Vec3};

fn quad(name: &str, x: [f32; 2], y: [f32; 2], uv: [f32; 4]) -> ModelMesh {
    let p = |x: f32, y: f32| Vec3::new(x, y, 0.0);
    ModelMesh {
        name: name.into(),
        positions: vec![p(x[0], y[0]), p(x[1], y[0]), p(x[0], y[1]), p(x[1], y[1])],
        normals: Vec::new(),
        uvs: vec![
            Vec2::new(uv[0], uv[1]),
            Vec2::new(uv[2], uv[1]),
            Vec2::new(uv[0], uv[3]),
            Vec2::new(uv[2], uv[3]),
        ],
        submeshes: vec![Submesh {
            material: 0,
            indices: vec![0, 2, 1, 2, 3, 1],
        }],
    }
}

/// ミラーの両側を同じ UV に重ね（左右の四角）、離れたアイランドを足したモデル。
fn mirrored() -> ViewModel {
    let square = [0.25, 0.25, 0.75, 0.75];
    ViewModel::new(
        "鏡",
        vec![
            quad("左", [-2.0, -1.0], [0.0, 1.0], square),
            quad("右", [1.0, 3.0], [0.0, 2.0], square),
            quad("離れ", [5.0, 6.0], [0.0, 1.0], [0.0, 0.0, 0.2, 0.2]),
        ],
        vec![Some("材".into())],
        1,
    )
    .expect("モデル")
}

fn apply(h: &mut Harness<'_, PigmentraApp>, action: Action) {
    h.act(action);
    h.run();
}

fn with_model(lang: Lang) -> Harness<'static, PigmentraApp> {
    let mut h = app(1280.0, 860.0, 64);
    h.app_mut().set_language(lang);
    {
        let s = h.app_mut();
        s.view3d_mut().set_model(mirrored());
    }
    h.run();
    h
}

/// 2D のキャンバスに重なりを出したモデル（表示は既定で切なので入れる）。
fn shown_model(lang: Lang) -> Harness<'static, PigmentraApp> {
    let mut h = with_model(lang);
    h.prefs_mut().settings.uv_overlap = true;
    h.run();
    h
}

/// 重なりを数え終えるまでフレームを回す。
fn counted(h: &mut Harness<'_, PigmentraApp>) {
    let start = std::time::Instant::now();
    loop {
        h.step();
        let s = h.app();
        if !s.uv_overlap().is_counting() && s.uv_overlap().built().is_some() {
            break;
        }
        assert!(start.elapsed().as_secs() < 60, "重なりを数え終わらない");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    h.run();
}

/// ウィンドウと開いているポップアップを合わせた所だけを撮る。
fn shot_with_popup(h: &mut Harness<'_, PigmentraApp>, window: &str, name: &str) {
    let mut rect = pigmentra_app::windows::window_rect(&h.ctx, window)
        .unwrap_or_else(|| panic!("{window} を描いていない"));
    if let Some(p) = h.popup() {
        rect = rect.union(p.state.rect);
    }
    // 端は切り捨て（大きさも切り捨て）で、ウィンドウとポップアップを合わせた所を撮る
    let rect = egui::Rect::from_min_size(rect.min.floor(), rect.size().floor());
    crate::common::shot::region(h, name, rect);
}

fn island_menu(h: &Harness<'_, PigmentraApp>) -> Option<(usize, bool, bool)> {
    match h.popup().as_ref().map(|p| p.kind) {
        Some(pigmentra_app::state::PopupKind::BakeIsland {
            island,
            map,
            surface,
            ..
        }) => Some((island, map, surface)),
        _ => None,
    }
}

/// ウィンドウの「重なった UV」の項目を出し、モデルの入力（アイランド）を作り終えるまで回す。
fn overlap_page(lang: Lang) -> Harness<'static, PigmentraApp> {
    let mut h = shown_model(lang);
    counted(&mut h);
    apply(&mut h, Action::Bake(BakeAction::OpenWindow));
    h.bake_mut().window.as_mut().unwrap().page = Page::Overlap;
    h.app_mut().bake_input().unwrap();
    h.run();
    h
}

/// 見取り図の上の、UV の点（拡大 1。0〜1 の正方形のまわりに 10 点の余白）。
fn map_point(h: &Harness<'_, PigmentraApp>, u: f32, v: f32) -> egui::Pos2 {
    let r = h.bake().window.as_ref().unwrap().map.rect.shrink(10.0);
    egui::pos2(r.left() + u * r.width(), r.bottom() - v * r.height())
}

#[test]
fn the_uv_map_of_the_overlap_page_opens_the_island_menu_and_cycles_the_overlapped_islands() {
    for lang in [Lang::Ja, Lang::En] {
        let mut h = overlap_page(lang);
        let r = h.bake().window.as_ref().unwrap().map.rect;
        assert!(
            r.width() >= 160.0 && (r.width() - r.height()).abs() < 0.5,
            "{r:?}"
        );
        // 重ならないアイランドを優先に、片側を焼かないにしておく（絵に優先の縁と斜線が出る）
        let apart = map_point(&h, 0.1, 0.1);
        click(&mut h, apart);
        assert_eq!(island_menu(&h), Some((4, true, false)), "離れたアイランド");
        let item = popup_item(&h, lang.pick("優先する", "Prefer")).center();
        click(&mut h, item);
        assert!(h.doc().bake_priority().preferred().contains(&4));
        assert_eq!(h.doc().undo_count(), 1, "1 回の Undo");
        // 重なった所: 押すと番号の小さい側のアイランド、続けて押すと次のアイランド
        let at = map_point(&h, 0.5, 0.4);
        click(&mut h, at);
        assert_eq!(island_menu(&h), Some((0, true, false)));
        click(&mut h, at);
        assert_eq!(
            island_menu(&h),
            Some((2, true, false)),
            "続けて押すと次のアイランド"
        );
        // メニューを開いているアイランドは、キャンバスでも強調する（同じアイランドの UV の輪郭）
        assert!(h.app().region_hover_len().is_some());
        let skip = popup_item(&h, lang.pick("焼かない", "Skip"));
        h.event(egui::Event::PointerMoved(skip.center()));
        h.step();
        shot_with_popup(
            &mut h,
            "bake",
            &format!("bake_overlap_map_menu_{}", lang.pick("ja", "en")),
        );
        click(&mut h, skip.center());
        assert!(h.doc().bake_priority().skipped().contains(&2));
        // もう一度押すと最初のアイランドへ戻る。「外す」は一覧に無いアイランドでは選べない
        click(&mut h, at);
        assert_eq!(island_menu(&h), Some((0, true, false)));
        let entries =
            pigmentra_app::shell::popup_entries(h.app(), h.popup().as_ref().unwrap().kind);
        let remove = entries
            .iter()
            .find(|e| e.label() == Some(lang.pick("外す", "Remove")))
            .expect("外す");
        assert!(matches!(
            remove,
            pigmentra_app::ui::menu::Entry::Item { enabled: false, .. }
        ));
        key(&h, egui::Key::Escape, egui::Modifiers::NONE);
        h.run();
        // 焼かないアイランドを外す（続けて押した次のアイランド）
        click(&mut h, at);
        assert_eq!(island_menu(&h), Some((2, true, false)));
        let item = popup_item(&h, lang.pick("外す", "Remove")).center();
        click(&mut h, item);
        assert!(h.doc().bake_priority().skipped().is_empty());
        // ポインタを置いたアイランドは、ウィンドウの外でも強調するアイランド
        move_to(&h, apart);
        h.run();
        assert_eq!(h.bake().map_hover, Some(4));
        // ホイールは見取り図の拡大（ポインタの下の UV は動かない）。右の欄は送らない
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 3.0),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
        });
        h.run();
        let zoom = h.bake().window.as_ref().unwrap().map.zoom();
        assert!(zoom > 1.5, "{zoom}");
        assert_eq!(h.bake().map_hover, Some(4), "ポインタの下の UV は動かない");
        // ウィンドウを閉じると、強調するアイランドも無くなる
        apply(&mut h, Action::Bake(BakeAction::CloseWindow));
        assert_eq!(h.bake().map_hover, None);
    }
}
