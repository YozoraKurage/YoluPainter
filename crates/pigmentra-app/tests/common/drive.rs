//! テストの運転の口。テストは AppState の欄を直に触らず、この口を通す（`h.doc()`・`h.doc_mut()`・`h.act(…)`）。AppState の欄の置き場が
//! 変わっても（状態を切り分けるなど）、直すのはこのファイルだけで、テストの本文は変わらない。画面のテスト（`Harness<PigmentraApp>`）にも、
//! 画面なしのテスト（`AppState`）にも付く。
//!
//! - 操作は、`Action` があれば `act` で当てる（使う人の操作と同じ道を通る）。
//! - 欄の口は名前だけの口（読む `x()` と書く `x_mut()`。小さな値は `x()` が値を返し、`set_x(v)` で書く）。
//! - `app()`・`app_mut()` は AppState のメソッドを呼ぶため（`h.app().is_stroking()` など）にだけ使い、欄には使わない。
//! - モードの切り替えは確かめ付きの `AppState::set_mode`（`h.app_mut().set_mode(…)`）を使う（`set_mode` の欄の口は作らない）。

use egui_kittest::Harness;
use pigmentra_app::state::{Action, AppState};
use pigmentra_app::PigmentraApp;

pub trait Drive {
    /// AppState（メソッドを呼ぶため。欄は下の口を通す）。
    fn app(&self) -> &AppState;
    fn app_mut(&mut self) -> &mut AppState;

    /// 操作を当てる（`AppState::apply`）。
    fn act(&mut self, action: Action) {
        self.app_mut().apply(action);
    }

    /// 今の知らせの文（`AppState::message`）。
    fn message(&self) -> &str {
        &self.app().message
    }
    fn message_mut(&mut self) -> &mut String {
        &mut self.app_mut().message
    }

    // ───────── 欄の口（AppState の欄の並びの順）─────────
    fn lang(&self) -> pigmentra_app::lang::Lang {
        self.app().lang
    }
    fn set_lang(&mut self, value: pigmentra_app::lang::Lang) {
        self.app_mut().lang = value;
    }
    fn m2_mut(&mut self) -> &mut pigmentra_app::m2::M2State {
        &mut self.app_mut().m2
    }
    fn doc(&self) -> &pigmentra_app::engine::Document {
        &self.app().session.doc
    }
    fn doc_mut(&mut self) -> &mut pigmentra_app::engine::Document {
        &mut self.app_mut().session.doc
    }
    fn selected_layer(&self) -> Option<pigmentra_app::engine::LayerId> {
        self.app().session.selected_layer
    }
    fn set_selected_layer(&mut self, value: Option<pigmentra_app::engine::LayerId>) {
        self.app_mut().session.selected_layer = value;
    }
    fn modified(&self) -> bool {
        self.app().session.is_modified()
    }
    fn set_modified(&mut self, value: bool) {
        if value {
            self.app_mut().session.mark_modified();
        } else {
            self.app_mut().session.clear_modified();
        }
    }
    fn brush_mut(&mut self) -> &mut pigmentra_app::state::BrushState {
        &mut self.app_mut().brush
    }
    fn color_mut(&mut self) -> &mut pigmentra_app::state::ColorState {
        &mut self.app_mut().color
    }
    fn view(&self) -> &pigmentra_app::canvas::view::ViewState {
        &self.app().view
    }
    fn ui(&self) -> &pigmentra_app::state::UiState {
        &self.app().ui
    }
    fn ui_mut(&mut self) -> &mut pigmentra_app::state::UiState {
        &mut self.app_mut().ui
    }
    fn popup(&self) -> &Option<pigmentra_app::state::OpenPopup> {
        &self.app().ui.popup
    }
    fn sets(&self) -> &pigmentra_app::sets::TextureSets {
        &self.app().session.sets
    }
    fn link(&self) -> &pigmentra_app::livelink::LinkView {
        &self.app().services.link
    }
    fn link_mut(&mut self) -> &mut pigmentra_app::livelink::LinkView {
        &mut self.app_mut().services.link
    }
    fn project(&self) -> &Option<pigmentra_app::project::ProjectFile> {
        &self.app().session.project
    }
    fn view3d(&self) -> &pigmentra_app::view3d::View3dState {
        &self.app().view3d
    }
    fn view3d_mut(&mut self) -> &mut pigmentra_app::view3d::View3dState {
        &mut self.app_mut().view3d
    }
    fn shelf_mut(&mut self) -> &mut pigmentra_app::shelf::ShelfState {
        &mut self.app_mut().shelf
    }
    fn library(&self) -> &pigmentra_app::library::LibraryState {
        &self.app().library
    }
    fn library_mut(&mut self) -> &mut pigmentra_app::library::LibraryState {
        &mut self.app_mut().library
    }
    fn bake(&self) -> &pigmentra_app::bake::BakeState {
        &self.app().bake
    }
    fn bake_mut(&mut self) -> &mut pigmentra_app::bake::BakeState {
        &mut self.app_mut().bake
    }
    fn export_mut(&mut self) -> &mut pigmentra_app::export::ExportState {
        &mut self.app_mut().export
    }
    fn psd(&self) -> &pigmentra_app::psd::PsdState {
        &self.app().psd
    }
    fn path_mut(&mut self) -> &mut pigmentra_app::pathtool::PathState {
        &mut self.app_mut().path
    }
    fn fillfx(&self) -> &pigmentra_app::fillfx::FillFxState {
        &self.app().fillfx
    }
    fn rulers(&self) -> &pigmentra_app::rulers::RulerState {
        &self.app().rulers
    }
    fn rulers_mut(&mut self) -> &mut pigmentra_app::rulers::RulerState {
        &mut self.app_mut().rulers
    }
    fn prefs(&self) -> &pigmentra_app::prefs::PrefsState {
        &self.app().prefs
    }
    fn prefs_mut(&mut self) -> &mut pigmentra_app::prefs::PrefsState {
        &mut self.app_mut().prefs
    }
    fn uv_overlap(&self) -> &pigmentra_app::uv_wireframe::overlap::OverlapState {
        &self.app().uv_overlap
    }
    fn brushes(&self) -> &pigmentra_app::brushes::BrushesState {
        &self.app().brushes
    }
    fn brushes_mut(&mut self) -> &mut pigmentra_app::brushes::BrushesState {
        &mut self.app_mut().brushes
    }
    fn recovery(&self) -> &pigmentra_app::recovery::RecoveryState {
        &self.app().services.recovery
    }
    fn recovery_mut(&mut self) -> &mut pigmentra_app::recovery::RecoveryState {
        &mut self.app_mut().services.recovery
    }
}

impl Drive for Harness<'_, PigmentraApp> {
    fn app(&self) -> &AppState {
        &self.state().state
    }
    fn app_mut(&mut self) -> &mut AppState {
        &mut self.state_mut().state
    }
}

/// 画面のテスト（`Harness<PigmentraApp>`）だけの口: ドックの並びとタブの矩形、3D ビューごとの表示域と描き先、3D の描きの数・待ち。
pub trait DriveApp {
    fn dock(&self) -> &egui_dock::DockState<pigmentra_app::Tab>;
    fn dock_mut(&mut self) -> &mut egui_dock::DockState<pigmentra_app::Tab>;
    /// このタブの見出しの真ん中（このフレームに描いたもの）。
    fn tab_center(&self, tab: &pigmentra_app::Tab) -> egui::Pos2;
    fn view3d_rect(&self) -> Option<egui::Rect>;
    fn view3d_rect_of(&self, id: pigmentra_app::view3d::ViewId) -> Option<egui::Rect>;
    fn view3d_target_views(&self) -> Vec<pigmentra_app::view3d::ViewId>;
    fn add_view3d_tab(&mut self) -> Option<pigmentra_app::view3d::ViewId>;
    fn view3d_stats(&self) -> Option<pigmentra_app::view3d::render::View3dStats>;
    fn view3d_adapter(&self) -> Option<String>;
    fn view3d_wait_gpu(&self);
    fn set_other_cap(&mut self, cap: u32);
    /// ペンの点を 1 つ送る（OS のペンの入力と同じ道。次のフレームで読まれる）。
    fn push_pen(&mut self, sample: pigmentra_app::pen::PenSample);
    /// ポインタを `at` に置いて、ファイルを落とす（落とした 1 フレームだけ進める。OS のドロップと同じ `dropped_files`）。
    fn drop_files_at(&mut self, at: egui::Pos2, files: &[&std::path::Path]);
}

/// 落としたファイル（パスだけ。中身はファイルから読む）。
#[derive(Debug)]
struct DroppedPath(std::path::PathBuf);

impl egui::DroppedFile for DroppedPath {
    fn path(&self) -> &std::path::Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

impl DriveApp for Harness<'_, PigmentraApp> {
    fn dock(&self) -> &egui_dock::DockState<pigmentra_app::Tab> {
        &self.state().dock
    }
    fn dock_mut(&mut self) -> &mut egui_dock::DockState<pigmentra_app::Tab> {
        &mut self.state_mut().dock
    }
    fn tab_center(&self, tab: &pigmentra_app::Tab) -> egui::Pos2 {
        self.state().tab_rects[tab].center()
    }
    fn view3d_rect(&self) -> Option<egui::Rect> {
        self.view3d_rect_of(pigmentra_app::view3d::ViewId::FIRST)
    }
    fn view3d_rect_of(&self, id: pigmentra_app::view3d::ViewId) -> Option<egui::Rect> {
        self.state().view3d_rect_of(id)
    }
    fn view3d_target_views(&self) -> Vec<pigmentra_app::view3d::ViewId> {
        self.state().view3d_target_views()
    }
    fn add_view3d_tab(&mut self) -> Option<pigmentra_app::view3d::ViewId> {
        self.state_mut().add_view3d_tab()
    }
    fn view3d_stats(&self) -> Option<pigmentra_app::view3d::render::View3dStats> {
        self.state().view3d_stats()
    }
    fn view3d_adapter(&self) -> Option<String> {
        self.state().view3d_adapter()
    }
    fn view3d_wait_gpu(&self) {
        self.state().view3d_wait_gpu()
    }
    fn set_other_cap(&mut self, cap: u32) {
        self.state_mut().view3d_set_other_cap(cap)
    }
    fn push_pen(&mut self, sample: pigmentra_app::pen::PenSample) {
        PigmentraApp::pen(self.state()).push(sample);
    }
    fn drop_files_at(&mut self, at: egui::Pos2, files: &[&std::path::Path]) {
        self.event(egui::Event::PointerMoved(at));
        self.step();
        for f in files {
            self.input_mut()
                .dropped_files
                .push(std::sync::Arc::new(DroppedPath(f.to_path_buf())));
        }
        self.step();
    }
}

impl Drive for AppState {
    fn app(&self) -> &AppState {
        self
    }
    fn app_mut(&mut self) -> &mut AppState {
        self
    }
}
