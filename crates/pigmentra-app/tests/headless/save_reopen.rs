//! プロジェクト（.pgt）の保存と開き直し: 描いた画素・フィルター・マスク・Anchor が残り、開いた文書を編集してまた保存できる。

use crate::common::drive::Drive;
use pigmentra_app::engine::DVec2;
use pigmentra_app::fx::{FilterKind, FxOp};
use pigmentra_app::m2::Edit;
use pigmentra_app::state::{Action, AppState};
use pigmentra_core::{AnchorPlacement, FilterTarget};

fn add_filter(app: &mut AppState, target: FilterTarget, kind: FilterKind) {
    app.act(Action::Fx(FxOp::AddFilter { target, kind }));
}

/// 効果の数（画素とマスクの段・Anchor）。
fn effect_counts(app: &AppState) -> (usize, usize, usize) {
    let (mut stages, mut mask_stages) = (0, 0);
    for l in app.doc().layers() {
        stages += l.filters().len();
        mask_stages += l.mask().map_or(0, |m| m.filters().len());
    }
    (stages, mask_stages, app.doc().anchors().len())
}

fn composite(app: &AppState) -> Vec<u8> {
    app.doc().composite(app.doc().bounds()).unwrap()
}

fn open(path: &std::path::Path) -> AppState {
    let mut s = AppState::new(64, 64);
    s.act(Action::OpenProject(path.to_path_buf()));
    assert!(s.read_only_reason().is_none(), "{}", s.message());
    s
}

#[test]
fn a_project_survives_save_and_reopen_and_can_be_edited_and_saved_again() {
    let dir = std::env::temp_dir().join(format!("pigmentra-save-reopen-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    crate::common::tmp::clean_up_after_test(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("project.pgt");

    let mut s = AppState::new(64, 64);
    let base = s.selected_layer().unwrap();
    let brush = s.stroke_settings(false);
    let mut stroke = s.doc_mut().begin_stroke(base, &brush).unwrap();
    for x in [8.0, 24.0, 40.0] {
        stroke
            .add_point(s.doc_mut(), x, 20.0, 1.0, DVec2::ZERO)
            .unwrap();
    }
    s.doc_mut().end_stroke(stroke).unwrap();
    add_filter(&mut s, FilterTarget::Content, FilterKind::Blur);
    add_filter(&mut s, FilterTarget::Content, FilterKind::Levels);
    s.act(Action::Fx(FxOp::AddAnchor {
        layer: base,
        placement: AnchorPlacement::Layer,
    }));
    s.act(Action::M2(Edit::AddMask(base)));
    add_filter(&mut s, FilterTarget::Mask, FilterKind::Sharpen);
    assert_eq!(effect_counts(&s), (2, 1, 1));
    let pixels = composite(&s);
    assert!(pixels.iter().any(|&b| b != 0), "描いた画素がある");

    s.act(Action::SaveProjectAs(path.clone()));
    assert!(s.message().starts_with("保存しました"), "{}", s.message());
    assert!(!s.modified());

    let mut again = open(&path);
    assert_eq!(effect_counts(&again), (2, 1, 1));
    assert_eq!(composite(&again), pixels, "開き直した絵が保存前と違う");

    // 開いた文書を編集し、また保存して開ける。
    let layer = again.doc().layers()[0].id();
    again.set_selected_layer(Some(layer));
    add_filter(&mut again, FilterTarget::Content, FilterKind::Invert);
    assert_eq!(effect_counts(&again).0, 3, "{}", again.message());
    let edited = composite(&again);
    again.act(Action::SaveProject);
    assert!(
        again.message().starts_with("保存しました"),
        "{}",
        again.message()
    );
    let third = open(&path);
    assert_eq!(effect_counts(&third), (3, 1, 1), "{}", third.message());
    assert_eq!(composite(&third), edited);
}
