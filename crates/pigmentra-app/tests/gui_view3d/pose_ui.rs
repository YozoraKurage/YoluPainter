//! ポーズの欄（ドックのタブ「ポーズ」）の試験（egui_kittest。描画は wgpu のソフトの描画）: タブの置き場・別のウィンドウ・節の開閉・日英
//! （英語に日本語が残らない・文字が切れない・「…」に詰められない）、ボーンのインスペクター（数値・項目ごと・ボーン・ボーンと子・全部の戻し・
//! 取り消しの段・描いている間は断る）、BlendShape の戻し、ボーンの影響で面を隠す（ボタン・描かれず当たらない・項目の外し・保存したプリセットを
//! 入れる/外す・消す・合わないボーンの理由）。試験のモデルは試しの人形（ユーザーの FBX は使わない）。
use crate::common;
use crate::common::drive::Drive;

use common::*;
use egui::accesskit::Role;
use egui::{pos2, vec2, Event, Key, Modifiers, Pos2, Rect};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use pigmentra_app::pen::PenInput;
use pigmentra_app::state::{Action, AppState};
use pigmentra_app::view3d::pose::{self, PoseAction};
use pigmentra_app::{PigmentraApp, Tab};

type H = Harness<'static, PigmentraApp>;

/// 試しの人形を読んだウィンドウ（ポーズのタブはドックの隅のまま）。
fn figure(doc: u32) -> H {
    let mut h = app(1280.0, 860.0, doc);
    h.state_mut().apply(Action::Pose(PoseAction::LoadFigure));
    h.run();
    h
}

/// ポーズのタブを外すときに渡す矩形（egui_dock は外したウィンドウの大きさをこの 0.8 倍にする）。
fn float_rect() -> Rect {
    Rect::from_min_size(pos2(8.0, 40.0), vec2(400.0, 980.0))
}

/// ポーズのタブをドックから外して、左の上に浮いたウィンドウにする（egui_dock は外したウィンドウの大きさを渡した矩形の 0.8 倍にする。ドックの隅の狭い場所では節がスクロールになるので、欄が広く見えるように）。
fn float_pose_tab(h: &mut H) {
    {
        let dock = &mut h.state_mut().dock;
        let path = dock.find_tab(&Tab::Pose).expect("ポーズのタブ");
        dock.detach_tab(path, float_rect());
    }
    h.run();
}

fn session(h: &H) -> &pose::PoseSession {
    h.view3d().pose.session.as_ref().unwrap()
}

fn bone(h: &H, name: &str) -> usize {
    session(h)
        .rig
        .bones()
        .iter()
        .position(|b| b.name == name)
        .unwrap()
}

/// 木で選んだことにする（ボーンの欄が出る）。
fn select(h: &mut H, name: &str) -> usize {
    let b = bone(h, name);
    {
        let s = h.view3d_mut().pose.session.as_mut().unwrap();
        s.selected = Some(b);
        pigmentra_app::view3d::gizmo::reveal(s, b);
    }
    h.run();
    b
}

fn full(h: &H) -> usize {
    h.view3d().full_model().unwrap().triangle_count()
}

fn shown(h: &H) -> usize {
    h.view3d().model.as_ref().unwrap().triangle_count()
}

fn disabled(h: &H, label: &str) -> bool {
    h.get_by_label(label).accesskit_node().is_disabled()
}

/// 数の欄を押して打つ欄にし、全部選んで書き換えて Enter。
fn type_over(h: &mut H, at: Pos2, text: &str) {
    click(h, at);
    key(h, Key::A, Modifiers::COMMAND);
    h.step();
    h.event(Event::Text(text.to_owned()));
    h.step();
    key(h, Key::Enter, Modifiers::NONE);
    h.run();
}

// ───────── タブ ─────────

// ───────── インスペクター ─────────

// ───────── 面を隠す ─────────

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pigmentra-pose-ui-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    crate::common::tmp::clean_up_after_test(&dir);
    dir
}

#[test]
fn presets_save_apply_combine_and_delete_from_the_tab_and_survive_a_restart() {
    let dir = temp_dir("presets");
    let mut h = figure(256);
    h.view3d_mut().pose.hide_presets.attach(dir.clone());
    float_pose_tab(&mut h);
    let total = full(&h);
    // 頭を隠して、名前をつけて保存
    select(&mut h, "頭");
    h.get_by_label("選んだボーンの面を隠す").click();
    h.run();
    let head_hidden = total - shown(&h);
    assert!(head_hidden > 0);
    assert!(!disabled(&h, "保存"));
    let save = h.get_by_label("保存").rect();
    type_over(&mut h, pos2(save.left() - 80.0, save.center().y), "頭だけ");
    assert_eq!(h.view3d().pose.hide_name, "頭だけ");
    h.get_by_label("保存").click();
    h.run();
    let presets = &h.view3d().pose.hide_presets;
    assert_eq!(presets.items().len(), 1);
    assert_eq!(presets.items()[0].name, "頭だけ");
    assert_eq!(
        presets.items()[0].entries[0]
            .path
            .last()
            .map(String::as_str),
        Some("頭")
    );
    assert!(
        h.view3d().pose.hide_name.is_empty(),
        "保存したら名前の欄は空へ"
    );
    assert!(
        std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".pghide")),
        "個人の設定のフォルダに書いた"
    );
    // 手の項目を足して、もう 1 つ保存（名前が同じなら番号が付く）
    select(&mut h, "右手");
    h.get_by_label("選んだボーンの面を隠す").click();
    h.run();
    h.get_by_label("保存").click();
    h.run();
    let names: Vec<String> = h
        .view3d()
        .pose
        .hide_presets
        .items()
        .iter()
        .map(|p| p.name.clone())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert_eq!(names[1], "隠し方", "名前の欄が空なら既定の名前");
    // すべて表示 → プリセットを入れる
    h.get_by_label("すべて表示する").click();
    h.run();
    assert_eq!(shown(&h), total);
    let first = h
        .get_by_role_and_label(Role::CheckBox, "頭だけ")
        .rect()
        .center();
    click(&mut h, first);
    assert_eq!(
        total - shown(&h),
        head_hidden,
        "入れたプリセットの分だけ隠れる"
    );
    // もう 1 つ入れると和（頭 ∪ 頭と手）
    let second = h
        .get_by_role_and_label(Role::CheckBox, "隠し方")
        .rect()
        .center();
    click(&mut h, second);
    assert!(total - shown(&h) > head_hidden, "全部の和");
    assert_eq!(h.view3d().view.hide.bones.presets.len(), 2);
    // 外す
    click(&mut h, second);
    assert_eq!(total - shown(&h), head_hidden);
    // 再起動: 同じフォルダを読む別のアプリで、同じプリセット
    let mut again = PigmentraApp::for_context(
        &egui::Context::default(),
        AppState::new(64, 64),
        PenInput::detached(),
    );
    again.view3d_mut().pose.hide_presets.attach(dir.clone());
    assert_eq!(
        again.view3d().pose.hide_presets.items(),
        h.view3d().pose.hide_presets.items()
    );
    // 消す（入れているものは外れる）
    let delete: Vec<Rect> = h
        .get_all_by_label("この隠し方を消す")
        .map(|n| n.rect())
        .collect();
    assert_eq!(delete.len(), 2);
    click(&mut h, delete[0].center());
    assert_eq!(h.view3d().pose.hide_presets.items().len(), 1);
    assert_eq!(
        shown(&h),
        total,
        "入れていたプリセットを消したら隠すのをやめる"
    );
    assert!(h
        .query_by_role_and_label(Role::CheckBox, "頭だけ")
        .is_none());
    assert_eq!(
        std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".pghide"))
            .count(),
        1
    );
    std::fs::remove_dir_all(dir).unwrap();
}

// ───────── ポーズのプリセット ─────────

// ───────── 日英・文字の収まり ─────────

// ───────── 読み込み中の行 ─────────
