//! 保存ダイアログの初期フォルダ（未保存の新規プロジェクトで FBX を読んでいる場合はそのフォルダから開く）。

use crate::common::drive::Drive;
use pigmentra_app::dialog::places::{Place, Rule};
use pigmentra_app::dialog::start_folder_with;
use pigmentra_app::state::{Action, AppState};

fn make_dir(root: &std::path::Path, name: &str) -> std::path::PathBuf {
    let dir = root.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn save_dialog_starts_in_loaded_model_folder_for_unsaved_project() {
    let root = crate::common::tmp::test_dir("dialog-model-folder");
    let model_dir = make_dir(&root, "models");
    let remembered_dir = make_dir(&root, "remembered");
    let docs_dir = make_dir(&root, "docs");
    let saved_dir = make_dir(&root, "saved");
    let preferred_dir = make_dir(&root, "preferred");

    let mut s = AppState::new(64, 64);
    s.places.remember(Place::Project, &remembered_dir);
    s.np.model_file = Some(model_dir.join("avatar.fbx"));

    // 未保存 + モデルあり: Save はモデルのフォルダ、Open は記憶したフォルダのまま
    assert_eq!(
        start_folder_with(&s, Place::Project, Rule::Save, Some(&docs_dir)),
        Some(model_dir.clone())
    );
    assert_eq!(
        start_folder_with(&s, Place::Project, Rule::Open, Some(&docs_dir)),
        Some(remembered_dir.clone())
    );

    // モデルのフォルダが存在しなければ記憶したフォルダへ戻る
    s.np.model_file = Some(root.join("missing").join("avatar.fbx"));
    assert_eq!(
        start_folder_with(&s, Place::Project, Rule::Save, Some(&docs_dir)),
        Some(remembered_dir.clone())
    );

    // ネットワークのパスは参照しない
    s.np.model_file = Some(std::path::PathBuf::from(r"\\server\share\avatar.fbx"));
    assert_eq!(s.model_folder(), None);
    assert_eq!(
        start_folder_with(&s, Place::Project, Rule::Save, Some(&docs_dir)),
        Some(remembered_dir)
    );

    // 保存済み（.pgt あり）の文書は .pgt のフォルダを優先
    s.np.model_file = Some(model_dir.join("avatar.fbx"));
    let pgt = saved_dir.join("work.pgt");
    s.act(Action::SaveProjectAs(pgt));
    assert!(s.session.project.as_ref().is_some_and(|p| p.is_file()));
    assert_eq!(
        start_folder_with(&s, Place::Project, Rule::Save, Some(&docs_dir)),
        Some(saved_dir)
    );

    // 退避を開いた文書は元のフォルダ（save_folder）を優先
    s.session.save_folder = Some(preferred_dir.clone());
    assert_eq!(
        start_folder_with(&s, Place::Project, Rule::Save, Some(&docs_dir)),
        Some(preferred_dir)
    );
}
