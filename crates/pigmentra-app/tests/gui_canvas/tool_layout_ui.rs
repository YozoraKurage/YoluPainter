//! ツールの並びの画面（左のツールの列の右クリック・ドラッグ、ブラシのグループのタブ、「＋」のウィンドウ）の操作と見た目（egui_kittest）。
//! 並びの操作そのもの（画面を描かない）は `headless/tool_layout.rs`。
use crate::common;
use crate::common::drive::Drive;

use common::*;
use egui::{pos2, vec2, Event, Modifiers, PointerButton, Rect};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use pigmentra_app::brushes::{BrushAction, BrushKey};
use pigmentra_app::lang::Lang;
use pigmentra_app::m2::UiOp;
use pigmentra_app::state::{Action, AppState, Tool};
use pigmentra_app::toolset::catalog::{CatalogItem, Kind};
use pigmentra_app::toolset::{SlotId, ToolsetAction};
use pigmentra_app::PigmentraApp;

type H = Harness<'static, PigmentraApp>;

fn st(h: &H) -> &AppState {
    h.app()
}

fn b(id: &'static str) -> BrushKey {
    BrushKey::Builtin(id)
}

fn language(h: &mut H, lang: Lang) {
    h.act(Action::M2Ui(UiOp::Language(lang)));
    h.run();
}

fn tools(h: &mut H, action: ToolsetAction) {
    h.act(Action::Tools(action));
    h.run();
}

/// ツールの列のボタンの矩形（前のフレームに描いた所）。
fn button(h: &H, slot: SlotId) -> Rect {
    st(h)
        .ui()
        .toolset_slot_rects
        .iter()
        .find(|(s, _)| *s == slot)
        .map(|(_, r)| *r)
        .expect("ツールの列のボタン")
}

fn right_click(h: &mut H, at: egui::Pos2) {
    press(h, at, PointerButton::Secondary);
    h.step();
    release(h, at, PointerButton::Secondary);
    h.run();
}

/// 試しの並び: インクのツール（ペンのアイコン・前に区切り・2 つのグループ）と、名前を変えたグループ・足したグループ。
fn customize(h: &mut H) {
    let s = h.app_mut();
    let brush = s.toolset().set.first_of(Tool::Brush).unwrap();
    s.act(Action::Tools(ToolsetAction::Add {
        tool: Tool::Brush,
        after: Some(s.toolset().set.first_of(Tool::Eraser).unwrap()),
    }));
    let ink = s.toolset().set.active().unwrap();
    s.act(Action::Tools(ToolsetAction::Rename(
        ink,
        s.lang().pick("インク", "Ink").into(),
    )));
    s.act(Action::Tools(ToolsetAction::SetIcon(ink, "stylus")));
    s.act(Action::Tools(ToolsetAction::ToggleGap(ink)));
    let first = s.toolset().set.slot(ink).unwrap().groups[0].id;
    s.act(Action::Tools(ToolsetAction::RenameGroup(
        first,
        s.lang().pick("線画", "Line Art").into(),
    )));
    s.act(Action::Brush(BrushAction::AddFrom(vec![
        CatalogItem::Builtin("ink-pen"),
        CatalogItem::Builtin("pencil"),
        CatalogItem::Builtin("marker"),
    ])));
    s.act(Action::Tools(ToolsetAction::AddGroup(ink)));
    s.toolset_mut().ui.renaming = None;
    s.act(Action::Tools(ToolsetAction::ShowGroup(first)));
    s.act(Action::Tools(ToolsetAction::Select(ink)));
    // ブラシのツールにもグループを足す（タブが 2 段になる）
    for _ in 0..3 {
        s.act(Action::Tools(ToolsetAction::AddGroup(brush)));
    }
    s.toolset_mut().ui.renaming = None;
    h.run();
}

#[test]
fn the_strip_follows_the_layout_and_its_menu_adds_renames_and_removes_tools() {
    let mut h = app(1280.0, 800.0, 128);
    let brush = st(&h).toolset().set.first_of(Tool::Brush).unwrap();
    // ツールの列のボタンは、ツールの並びの数だけ。押すとツールが替わる
    assert_eq!(st(&h).ui().toolset_slot_rects.len(), Tool::ALL.len());
    let fill = st(&h).toolset().set.first_of(Tool::Fill).unwrap();
    let at = button(&h, fill).center();
    click(&mut h, at);
    assert_eq!(st(&h).tool(), Tool::Fill);
    assert_eq!(st(&h).toolset().set.active(), Some(fill));
    // 右クリックのメニュー: ツールを追加 ▸ ブラシ
    let at = button(&h, brush).center();
    right_click(&mut h, at);
    h.get_by_label("ツールを追加").click();
    h.run();
    h.get_by_label("ブラシ").click();
    h.run();
    let added = st(&h).toolset().set.active().unwrap();
    assert_ne!(added, brush);
    assert_eq!(st(&h).toolset().set.slot_index(added), Some(1));
    assert_eq!(st(&h).ui().toolset_slot_rects.len(), Tool::ALL.len() + 1);
    // 名前を変更: 列の右に入力欄が出る
    let at = button(&h, added).center();
    right_click(&mut h, at);
    h.get_by_label("名前を変更").click();
    h.run();
    assert_eq!(
        st(&h).toolset().ui.renaming,
        Some(pigmentra_app::toolset::ui::Renaming::Slot(added))
    );
    h.event(Event::Text("水彩".into()));
    h.run();
    key(&h, egui::Key::Enter, Modifiers::NONE);
    h.run();
    let renamed = st(&h).toolset().set.slot(added).unwrap().name.clone();
    assert!(
        renamed.as_deref().is_some_and(|n| n.contains("水彩")),
        "{renamed:?}"
    );
    // このツールを削除
    let at = button(&h, added).center();
    right_click(&mut h, at);
    h.get_by_label("このツールを削除").click();
    h.run();
    assert!(st(&h).toolset().set.slot(added).is_none());
    // 最後のブラシのツールは削除できない（押せない）
    let at = button(&h, brush).center();
    right_click(&mut h, at);
    let item = h.get_by_label("このツールを削除");
    assert!(item.accesskit_node().is_disabled());
    key(&h, egui::Key::Escape, Modifiers::NONE);
    h.run();
}

#[test]
fn dragging_a_tool_button_moves_it_in_the_strip() {
    let mut h = app(1280.0, 800.0, 128);
    let brush = st(&h).toolset().set.first_of(Tool::Brush).unwrap();
    let fill = st(&h).toolset().set.first_of(Tool::Fill).unwrap();
    let from = button(&h, fill).center();
    let to = button(&h, brush);
    drag(
        &mut h,
        &[
            from,
            pos2(from.x, from.y - 8.0),
            pos2(to.center().x, to.top() + 3.0),
        ],
    );
    assert_eq!(st(&h).toolset().set.slot_index(fill), Some(0));
    assert!(!st(&h).doc().can_undo(), "並べ替えは文書ではない");
}

#[test]
fn the_plus_tab_adds_a_group_and_a_brush_dragged_onto_a_tab_moves_there() {
    // （一覧の行が全部入る高さで）
    let mut h = app(1280.0, 1100.0, 128);
    let brush = st(&h).toolset().set.first_of(Tool::Brush).unwrap();
    let before = st(&h).toolset().set.slot(brush).unwrap().groups.len();
    h.get_by_label("グループを追加").click();
    h.run();
    let groups = st(&h).toolset().set.slot(brush).unwrap().groups.clone();
    assert_eq!(groups.len(), before + 1);
    let added = groups.last().unwrap().id;
    // 足したグループの名前の入力欄が出る（Enter で決める）
    h.event(Event::Text("2".into()));
    h.run();
    key(&h, egui::Key::Enter, Modifiers::NONE);
    h.run();
    let renamed = st(&h)
        .toolset()
        .set
        .group(added)
        .unwrap()
        .1
        .name
        .clone()
        .unwrap();
    assert!(renamed.contains('2'), "{renamed}");
    // ペンのタブへ戻り、インクペンの行を足したグループのタブへドラッグ
    tools(&mut h, ToolsetAction::ShowGroup(groups[0].id));
    let row = rect_of(&h, "インクペン", |r| {
        r.left() < 340.0 && r.width() > 200.0
    });
    let tab = rect_of(&h, &renamed, |r| r.left() < 340.0 && r.top() < 140.0);
    drag(
        &mut h,
        &[
            pos2(row.left() + 30.0, row.center().y),
            pos2(row.left() + 30.0, row.center().y - 8.0),
            tab.center(),
        ],
    );
    assert_eq!(st(&h).toolset().set.group_of(b("ink-pen")), Some(added));
}

#[test]
fn the_catalog_window_lists_kinds_searches_and_adds_the_selected_brushes() {
    let mut h = app(1280.0, 800.0, 128);
    h.get_by_label("ブラシを追加").click();
    h.run();
    assert!(st(&h).toolset().catalog.open);
    h.get_by_label("組み込み").click();
    h.run();
    for name in ["チョーク", "マーカー"] {
        let at = in_catalog(&h, name).center();
        click(&mut h, at);
    }
    assert_eq!(st(&h).toolset().catalog.selected.len(), 2);
    h.get_by_label("2 個を追加").click();
    h.run();
    let current = st(&h).brushes().lib.current();
    assert!(current.is_user(), "並びにある組み込みは写しになる");
    assert!(st(&h).toolset().catalog.selected.is_empty());
    // 自分のブラシに、写しが出る
    h.get_by_label("自分のブラシ").click();
    h.run();
    assert_eq!(st(&h).toolset().catalog.kind, Kind::Mine);
    let _ = in_catalog(&h, "チョーク");
}

/// 「＋」のウィンドウの中の、この名前の部品。
fn in_catalog(h: &H, label: &str) -> Rect {
    let window =
        pigmentra_app::ui::window::last_rect(&h.ctx, pigmentra_app::panels::brush_catalog::id())
            .expect("「＋」のウィンドウ");
    rect_of(h, label, |r| window.contains(r.center()))
}

#[test]
fn snapshot_tool_strip_menu_in_both_languages() {
    for (lang, name) in [
        (Lang::Ja, "tool_layout_menu_ja"),
        (Lang::En, "tool_layout_menu_en"),
    ] {
        let mut h = app(1280.0, 800.0, 128);
        language(&mut h, lang);
        let brush = st(&h).toolset().set.first_of(Tool::Brush).unwrap();
        let at = button(&h, brush).center();
        right_click(&mut h, at);
        let add = rect_of(&h, lang.pick("ツールを追加", "Add Tool"), |_| true);
        move_to(&h, add.center());
        for _ in 0..10 {
            h.step();
        }
        // メニューと、開いている「ツールを追加」の入れ子（ツールの列のボタンの右）
        let rect = crate::common::shot::with_popup(&h, button(&h, brush));
        common::shot::region(&mut h, name, rect);
    }
}

#[test]
fn snapshot_a_customized_layout_in_both_languages() {
    for (lang, name) in [
        (Lang::Ja, "tool_layout_custom_ja"),
        (Lang::En, "tool_layout_custom_en"),
    ] {
        let mut h = app(1280.0, 800.0, 128);
        language(&mut h, lang);
        customize(&mut h);
        // 英語の絵は撮らない（並びは文字の長さで変わらない）
        if lang == Lang::Ja {
            let rect = crate::tool_panels(&h);
            crate::common::shot::clean_region(&mut h, name, rect);
        }
    }
}

#[test]
fn snapshot_the_group_tab_menu_and_rename_in_both_languages() {
    for (lang, name) in [
        (Lang::Ja, "tool_layout_group_menu_ja"),
        (Lang::En, "tool_layout_group_menu_en"),
    ] {
        let mut h = app(1280.0, 800.0, 128);
        language(&mut h, lang);
        let tab = rect_of(&h, lang.pick("筆", "Brush"), |r| {
            r.left() < 340.0 && r.top() < 140.0 && r.width() < 120.0
        });
        right_click(&mut h, tab.center());
        let rect = crate::common::shot::with_popup(&h, tab);
        common::shot::region(&mut h, name, rect);
    }
}

#[test]
fn snapshot_the_icon_grid_in_both_languages() {
    for (lang, name) in [
        (Lang::Ja, "tool_layout_icons_ja"),
        (Lang::En, "tool_layout_icons_en"),
    ] {
        let mut h = app(1280.0, 800.0, 128);
        language(&mut h, lang);
        let brush = st(&h).toolset().set.first_of(Tool::Brush).unwrap();
        tools(&mut h, ToolsetAction::PickIcon(Some(brush)));
        // 英語の絵は撮らない（アイコンの格子に文字は無い）
        if lang == Lang::Ja {
            // ツールの列のボタンから右へ開く、アイコンの格子
            let at = button(&h, brush);
            let rect =
                Rect::from_min_size(pos2(0.0, at.top() - 24.0), vec2(at.right() + 240.0, 200.0));
            crate::common::shot::clean_region(&mut h, name, rect);
        }
    }
}

#[test]
fn snapshot_the_catalog_window_in_both_languages() {
    for (lang, name, kind) in [
        (Lang::Ja, "tool_layout_catalog_ja", Kind::Builtin),
        (Lang::En, "tool_layout_catalog_en", Kind::Builtin),
        (Lang::Ja, "tool_layout_catalog_krita_ja", Kind::Krita),
        (Lang::En, "tool_layout_catalog_krita_en", Kind::Krita),
    ] {
        let mut h = app(1280.0, 800.0, 128);
        language(&mut h, lang);
        {
            let s = h.app_mut();
            s.toolset_mut().catalog.open = true;
            s.toolset_mut().catalog.kind = kind;
            match kind {
                Kind::Krita => {
                    let _ = pigmentra_app::brushes::store::krita();
                    s.toolset_mut().catalog.selected =
                        vec![CatalogItem::Krita(1), CatalogItem::Krita(3)];
                }
                _ => {
                    s.toolset_mut().catalog.selected =
                        vec![CatalogItem::Builtin("pencil"), CatalogItem::Builtin("oil")];
                }
            }
        }
        // 見本のストロークは別のスレッドで描くので、出そろうまで回す
        for _ in 0..40 {
            h.run();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let rect = pigmentra_app::ui::window::last_rect(
            &h.ctx,
            pigmentra_app::panels::brush_catalog::id(),
        )
        .expect("「＋」のウィンドウ");
        crate::common::shot::clean_region(&mut h, name, rect);
    }
}

#[test]
fn snapshot_wrapped_group_tabs_and_a_rename_field_in_both_languages() {
    for (lang, name) in [
        (Lang::Ja, "tool_layout_tabs_ja"),
        (Lang::En, "tool_layout_tabs_en"),
    ] {
        let mut h = app(1280.0, 800.0, 128);
        language(&mut h, lang);
        {
            let s = h.app_mut();
            let brush = s.toolset().set.first_of(Tool::Brush).unwrap();
            s.act(Action::Tools(ToolsetAction::AddGroup(brush)));
            let thick = *s
                .toolset()
                .set
                .slot(brush)
                .unwrap()
                .groups
                .last()
                .map(|g| &g.id)
                .unwrap();
            s.act(Action::Tools(ToolsetAction::RenameGroup(
                thick,
                lang.pick("厚塗りと質感", "Thick Paint").into(),
            )));
            s.act(Action::Brush(BrushAction::AddFrom(vec![
                CatalogItem::Builtin("oil"),
                CatalogItem::Builtin("gouache"),
            ])));
            s.act(Action::Tools(ToolsetAction::AddGroup(brush)));
        }
        h.run();
        h.run();
        // サブツールの組（グループのタブが折り返す・名前の入力欄）
        let rect = crate::common::shot::group(&h, pigmentra_app::Tab::SubTools);
        crate::common::shot::clean_region(&mut h, name, rect);
    }
}
