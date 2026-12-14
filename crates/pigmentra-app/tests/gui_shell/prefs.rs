//! 設定のウィンドウ（言語・書き出しのパディング・メモリの予算・CPU のスレッド・表示の合成・棚の場所・退避を残す数）: 値の選びが画面の状態・文書の予算に効くこと、
//! 設定のファイルへの保存と起動での復元、壊れた値の理由、ウィンドウの操作と日英。`headless_` で始まる試験は画面を描かず、Wine でも回る。
use crate::common;
use crate::common::drive::Drive;

use std::path::{Path, PathBuf};

use common::*;
use egui::{vec2, Rect};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use pigmentra_app::lang::Lang;
use pigmentra_app::pen::PenInput;
use pigmentra_app::prefs::{self, Category, PrefsAction};
use pigmentra_app::state::Action;
use pigmentra_app::PigmentraApp;

const MIB: u64 = 1024 * 1024;

// ───────── ウィンドウと設定のファイル ─────────

fn settings_dir(tag: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/prefs-tests")
        .join(std::process::id().to_string())
        .join(tag);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 機械によらないキャッシュの置き場所（ウィンドウの絵に出る）と、そこの空きとして見せる量（自動のディスクの上限はその半分の 50 GiB）。
fn fixed_cache_folder() -> PathBuf {
    PathBuf::from(if cfg!(windows) { "C:\\Cache" } else { "/Cache" })
}
const FIXED_CACHE_FREE: u64 = 100 * 1024 * MIB;

fn app_with_settings(path: &Path, size: egui::Vec2) -> Harness<'static, PigmentraApp> {
    let path = path.to_path_buf();
    let mut h = common::gpu_thread::builder()
        .with_size(size)
        .with_pixels_per_point(1.0)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(120)
        .renderer(common::shared_gpu::renderer())
        .build_eframe(move |cc| {
            PigmentraApp::for_context_with_settings(&cc.egui_ctx, Some(path), PenInput::detached())
                .with_render_state(cc.wgpu_render_state.as_ref())
        });
    h.prefs_mut().ram_mib = 16384;
    h.prefs_mut().cores = 8;
    // 作るときのフレームで測った値があれば置き換える
    let free = &mut h.prefs_mut().cache_free;
    free.retain(|(f, _)| *f != fixed_cache_folder());
    free.push((fixed_cache_folder(), Some(FIXED_CACHE_FREE)));
    // 中央は 1 つの組（`common::app` と同じ並び）
    h.state_mut().dock = common::tabbed_center_dock(size.x);
    h.run();
    h
}

/// 左の区分を選ぶ（設定のウィンドウが開いている）。
fn choose(h: &mut Harness<'static, PigmentraApp>, category: Category) {
    h.act(Action::Prefs(PrefsAction::Choose(category)));
    h.run();
}

/// 左の区分の矩形（ウィンドウの左の列にある、その名前のもの）。
fn side_rect(h: &Harness<'_, PigmentraApp>, category: Category) -> Rect {
    let window = window_rect(h);
    let label = category.label(h.lang());
    rect_of(h, label, |r| {
        window.contains_rect(r) && r.left() < window.left() + 220.0
    })
}

fn window_rect(h: &Harness<'_, PigmentraApp>) -> Rect {
    prefs::last_rect(&h.ctx).expect("設定のウィンドウが開いている")
}

// ───────── ウィンドウの収まり・メニューの位置とキー・3D ビューの視点の中心 ─────────

/// 設定のウィンドウが描いた文字（ウィンドウの地を描いたあとの文字だけ。後ろのパネルの文字は入れない）。
fn window_texts(h: &Harness<'_, PigmentraApp>) -> Vec<(String, Rect)> {
    use egui::epaint::Shape;
    let window = window_rect(h);
    let shapes = &h.output().shapes;
    let start = shapes
        .iter()
        .rposition(|s| matches!(&s.shape, Shape::Rect(r) if r.rect == window))
        .expect("ウィンドウの地を描いた");
    let mut out = Vec::new();
    fn walk(shape: &Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, clip, out)),
            Shape::Text(t) => {
                let r = t.galley.rect.translate(t.pos.to_vec2());
                out.push((t.galley.job.text.clone(), r.intersect(clip)));
            }
            _ => {}
        }
    }
    for s in &shapes[start..] {
        walk(&s.shape, s.clip_rect, &mut out);
    }
    out
}

fn english(h: &mut Harness<'static, PigmentraApp>, lang: Lang) {
    h.set_lang(lang);
    h.run();
}

/// 低い画面（960 × 400）では右の欄の中身が収まらないので、区分ごとに共通のスクロールで送る: ホイールで一番下まで送ると最後の行がウィンドウの中に入り、
/// つまみを掴んで一番上へ戻せる。ウィンドウは画面の中に縮み、文字は横にはみ出さない。日英。
#[test]
fn every_row_scrolls_into_view_in_a_low_window_in_both_languages() {
    let dir = settings_dir("small");
    let path = dir.join("Pigmentra").join("settings.conf");
    for lang in [Lang::Ja, Lang::En] {
        let mut h = app_with_settings(&path, vec2(960.0, 400.0));
        // 「ペン」の区分（macOS のタブレットの筆圧と、Windows のペンの入力）も並べた形で確かめる
        h.prefs_mut().tablet_row = true;
        h.prefs_mut().pen_input_row = true;
        // 小さいウィンドウでは編集のメニューも長くてポップアップの中で送るので、ウィンドウはキーで開く
        key(&h, egui::Key::Comma, egui::Modifiers::COMMAND);
        h.run();
        assert!(h.prefs().open);
        english(&mut h, lang);
        choose(&mut h, Category::Pen);
        let window = window_rect(&h);
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(960.0, 400.0));
        assert!(screen.contains_rect(window), "{lang:?}: {window:?}");
        // 横: どの文字もウィンドウの幅に収まる（見える所だけ）
        for (text, r) in window_texts(&h)
            .into_iter()
            .filter(|(_, r)| r.height() > 0.0 && window.contains(r.center()))
        {
            assert!(
                r.left() >= window.left() - 0.5 && r.right() <= window.right() + 0.5,
                "{lang:?}: ウィンドウの横からはみ出す「{text}」{r:?} {window:?}"
            );
        }
        // 縦: 低い画面では中身が欄に収まらないので、つまみがある。ホイールで一番下まで送ると、最後の行がウィンドウの中に入る
        let bar_in = |h: &Harness<'static, PigmentraApp>| {
            h.query_all_by_role(egui::accesskit::Role::ScrollBar)
                .map(|n| n.rect())
                // ウィンドウの後ろのパネルのつまみも、ウィンドウの矩形の中に入る。右の欄のつまみだけを見る
                .find(|r| window.contains_rect(*r) && r.left() > window.right() - 30.0)
        };
        let bar = bar_in(&h).unwrap_or_else(|| {
            panic!(
                "{lang:?}: 収まらないのに、ウィンドウの中につまみが無い {:?} {window:?} {:?}",
                h.query_all_by_role(egui::accesskit::Role::ScrollBar)
                    .map(|n| n.rect())
                    .collect::<Vec<_>>(),
                prefs::drawn_content_height(&h.ctx)
            )
        });
        assert!(bar.height() > 100.0, "{bar:?}");
        let last_row = lang.pick("既定", "Default");
        h.event(egui::Event::PointerMoved(
            window.center() + vec2(100.0, 0.0),
        ));
        h.step();
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -5000.0),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
        });
        h.run();
        h.run();
        let last = h.get_by_label(last_row).rect();
        assert!(
            window.contains_rect(last),
            "{lang:?}: 一番下の行 {last:?} がウィンドウ {window:?} の外"
        );
        // つまみを掴んで一番上へ戻せる
        let bar = bar_in(&h).expect("ウィンドウのつまみ");
        let grab = egui::pos2(bar.center().x, bar.bottom() - 6.0);
        drag(&mut h, &[grab, egui::pos2(grab.x, bar.top() - 50.0)]);
        h.run();
        let name = lang.pick("ペンの入力: Windows Ink", "Pen input: Windows Ink");
        assert!(
            window_texts(&h)
                .iter()
                .any(|(t, r)| t.starts_with(lang.pick("ペンの入力", "Pen input"))
                    && window.contains(r.center())),
            "{lang:?}: 一番上へ戻すと最初の行（{name}）が見える"
        );
        // 区分ごとに送る: 一番下まで送ってから別の区分を押して戻ると、右の欄は先頭から
        h.event(egui::Event::PointerMoved(
            window.center() + vec2(100.0, 0.0),
        ));
        h.step();
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -5000.0),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
        });
        h.run();
        h.run();
        let pen_side = side_rect(&h, Category::Pen);
        let display_side = side_rect(&h, Category::Display);
        click(&mut h, display_side.center());
        assert_eq!(h.prefs().category, Category::Display);
        let first = h
            .get_by_label(lang.pick("表示の合成: 自動", "Display compositing: Automatic"))
            .rect();
        assert!(window.contains_rect(first), "{lang:?}: {first:?}");
        click(&mut h, pen_side.center());
        h.run();
        let top = h
            .query_all_by_label_contains(lang.pick("ペンの入力", "Pen input"))
            .next()
            .expect("最初の行")
            .rect();
        assert!(window.contains_rect(top), "{lang:?}: 先頭から {top:?}");
        // ショートカットを開くと、左の区分が 16 行（ショートカットの区分つき）になって、低いウィンドウからはみ出す。はみ出した行は描かない
        choose(&mut h, Category::Shortcuts);
        for (text, r) in window_texts(&h)
            .into_iter()
            .filter(|(_, r)| r.height() > 0.0)
        {
            assert!(
                window.expand(1.0).contains_rect(r),
                "{lang:?}: ウィンドウの外に描く「{text}」{r:?} {window:?}"
            );
        }
    }
}
