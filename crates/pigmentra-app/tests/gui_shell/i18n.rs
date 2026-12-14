//! 日英の対象パネル・通知・失敗時の保存契約。
use crate::common;
use crate::common::drive::Drive;
use common::*;
use egui::{epaint::Shape, vec2, Rect};
use egui_kittest::Harness;
use pigmentra_app::{
    brushes::{Category, Group},
    lang::Lang,
    pen::PenInput,
    state::{Action, AppState},
    ui::widgets,
    view3d::pose::PoseAction,
    PigmentraApp, Tab,
};

// ───────── 英語の画面に日本語が残っていない ─────────

fn english_app_sized(width: f32, height: f32, lang: Lang) -> Harness<'static, PigmentraApp> {
    let mut h = common::gpu_thread::builder()
        .with_size(vec2(width, height))
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(120)
        .renderer(common::shared_gpu::renderer())
        .build_eframe(move |cc| {
            with_render_state_cpu_canvas(
                PigmentraApp::for_context(
                    &cc.egui_ctx,
                    AppState::new_in(64, 64, lang),
                    PenInput::detached(),
                ),
                cc.wgpu_render_state.as_ref(),
            )
        });
    // 中央は 1 つの組（`common::app` と同じ並び）
    h.state_mut().dock = common::tabbed_center_dock(width);
    h.run();
    h
}

/// 描いた文字が、描く先のクリップの中に収まっている（切れていない）。
fn clipped_texts(h: &Harness<'_, PigmentraApp>) -> Vec<String> {
    fn walk(shape: &Shape, clip: Rect, out: &mut Vec<String>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, clip, out)),
            Shape::Text(text) => {
                let bounds = Rect::from_min_size(text.pos, text.galley.size());
                // 見えている行（スクロールで外に出ている行は除く）が、横にはみ出して切れていない
                let visible = clip.y_range().contains(bounds.center().y);
                if visible
                    && (bounds.left() < clip.left() - 1.0 || bounds.right() > clip.right() + 1.0)
                {
                    out.push(format!(
                        "{}: {bounds:?} clip={clip:?}",
                        text.galley.job.text
                    ));
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for shape in &h.output().shapes {
        walk(&shape.shape, shape.clip_rect, &mut out);
    }
    out
}

// ───────── 言語の選択の保存と復元（アプリの配線） ─────────

/// ウィンドウの中の代表の状態を順に出して、そのつど `visit` に見せる（初めの画面・全部のタブ・試しのモデル・ポーズのパネル・メニュー）。
fn walk_states(
    lang: Lang,
    width: f32,
    height: f32,
    mut visit: impl FnMut(&mut Harness<'static, PigmentraApp>, &str),
) {
    let mut h = english_app_sized(width, height, lang);
    visit(&mut h, "default");
    for tab in [
        Tab::SubTools,
        Tab::Assets,
        Tab::Color,
        Tab::Channels,
        Tab::TextureSets,
        Tab::Layers,
        Tab::Properties,
        Tab::Material,
        Tab::View3d,
        Tab::Canvas,
    ] {
        click_tab(&mut h, tab);
        visit(&mut h, tab.title_in(lang));
    }
    // ツールプロパティの「塗るチャンネル」を開いた画面
    open_paint_channels(&mut h);
    visit(&mut h, "paint channels");
    // ブラシの一覧（全グループ）と詳細のウィンドウ（全カテゴリ）
    click_tab(&mut h, Tab::SubTools);
    for group in Group::ALL {
        h.app_mut().show_brush_group(group);
        h.run();
        visit(&mut h, group.name(lang));
    }
    h.brushes_mut().ui.detail.open = true;
    for category in Category::ALL {
        h.brushes_mut().ui.detail.category = category;
        h.brushes_mut().ui.detail.scroll = 0.0;
        h.run();
        visit(&mut h, category.name(lang));
    }
    h.brushes_mut().ui.detail.open = false;
    h.app_mut().show_brush_group(Group::Pen);
    h.run();
    h.act(Action::LoadDemoModel);
    h.run();
    visit(&mut h, "test cube");
    h.act(Action::Pose(PoseAction::LoadFigure));
    h.run();
    h.run();
    visit(&mut h, "pose panel");
    for (i, title) in lang
        .pick(
            ["ファイル", "編集", "レイヤー", "表示", "ヘルプ"],
            ["File", "Edit", "Layer", "View", "Help"],
        )
        .into_iter()
        .enumerate()
    {
        let at = menu_title(&h, title).center();
        if i == 0 {
            click(&mut h, at);
        } else {
            move_to(&h, at);
            h.run();
        }
        visit(&mut h, title);
    }
}

/// 固定の文字（部品が幅に合わせて「…」に詰める `w::fit` の文字）が詰められた記録を、落ち着いた 1 フレームだけから集める。
/// `w::fit` は描く文字を必ず幅に収めるので、描いた文字だけを見ても詰められたことは分からない。詰めた記録（元の文字）を見る。
struct Truncations;
impl Truncations {
    fn start() -> Self {
        widgets::record_truncations(true);
        Truncations
    }
    /// 今の状態の、詰められた文字（起動直後の寸法が決まる前のフレームは含めない）。
    fn settled(&self, h: &mut Harness<'_, PigmentraApp>) -> Vec<String> {
        widgets::take_truncations();
        h.step();
        widgets::take_truncations()
    }
}
impl Drop for Truncations {
    fn drop(&mut self) {
        widgets::record_truncations(false);
    }
}

#[test]
fn fixed_text_is_not_truncated_at_ordinary_window_sizes_in_both_languages() {
    gpu_thread::run(fixed_text_is_not_truncated_at_ordinary_window_sizes_in_both_languages_gpu);
}

fn fixed_text_is_not_truncated_at_ordinary_window_sizes_in_both_languages_gpu() {
    let truncations = Truncations::start();
    // 既定のウィンドウ（main.rs の with_inner_size）と、ふつうのノート PC の大きさ
    for (width, height) in [(1600.0, 960.0), (1280.0, 800.0)] {
        for lang in [Lang::Ja, Lang::En] {
            walk_states(lang, width, height, |h, what| {
                let clipped = clipped_texts(h);
                assert!(
                    clipped.is_empty(),
                    "{lang:?} {width}x{height} {what}: {clipped:#?}"
                );
                let truncated = truncations.settled(h);
                assert!(
                    truncated.is_empty(),
                    "{lang:?} {width}x{height} {what}: 「…」に詰められた文字 {truncated:#?}"
                );
            });
        }
    }
}
