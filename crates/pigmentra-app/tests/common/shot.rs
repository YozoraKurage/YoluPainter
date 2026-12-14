//! 画面のスクリーンショットのテストの撮る口。ウィンドウ全体は `window`（並びの見本だけに使う）、ほかは `region` で、部品・パネルの
//! 切り抜きを撮る。切り抜きにすると、ある部品の見た目を変えたときに変わる絵が、その部品の絵だけになる。
//!
//! 切り抜きの範囲は、その部品・パネルの範囲ちょうどにする（外へ余白を足さず、端は隣の画素を入れない向きに丸める）。範囲は、
//! 組は `group`（ドックの組の実際の範囲）、ポップアップは `popup`・`with_popup`、知らせは `toast_strip`、ウィンドウは `window_shot` で取る。

use egui::Rect;
use egui_kittest::Harness;
use pigmentra_app::{PigmentraApp, Tab};

/// 画面の範囲 `rect`（論理の点）を切り抜いて撮る。範囲は画面の中に丸める（外にはみ出した分は撮らない）。
pub fn region<State>(harness: &mut Harness<'_, State>, name: &str, rect: Rect) {
    let image = harness.render().expect("画面を描く");
    let cropped = crop(&image, rect, harness.ctx.pixels_per_point());
    egui_kittest::image_snapshot(&cropped, name);
}

/// ドックの組（タブの帯と中身）の範囲。`tab` を含む主の面の組で、egui_dock が毎フレーム控える実際の範囲（組と組の間の分け目は含まない）。
pub fn group(h: &Harness<'_, PigmentraApp>, tab: Tab) -> Rect {
    h.state()
        .dock
        .main_surface()
        .iter()
        .find_map(|node| match node {
            egui_dock::Node::Leaf(leaf) if leaf.tabs().contains(&tab) => Some(leaf.rect()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{tab:?} の組が無い"))
}

/// 描いた画像 `image` から、論理の点の範囲 `rect` を切り抜く（拡大率 `pixels_per_point`）。端の画素が範囲に半分しか掛からないときは、
/// その画素を入れない（左上は切り上げ・右下は切り捨て）。範囲が空なら 1×1 にする。
pub fn crop(image: &image::RgbaImage, rect: Rect, pixels_per_point: f32) -> image::RgbaImage {
    let (w, h) = (image.width(), image.height());
    // 浮動小数の誤差（0.1 を 3 倍して 0.30000001 になる類）で、ちょうど画素の境の端が 1 画素ずれないようにする
    const EPS: f32 = 1e-3;
    let lo =
        |v: f32, limit: u32| (((v * pixels_per_point) - EPS).ceil().max(0.0) as u32).min(limit);
    let hi =
        |v: f32, limit: u32| (((v * pixels_per_point) + EPS).floor().max(0.0) as u32).min(limit);
    let (x0, y0) = (lo(rect.min.x, w), lo(rect.min.y, h));
    let (x1, y1) = (
        hi(rect.max.x, w).max(x0 + 1).min(w),
        hi(rect.max.y, h).max(y0 + 1).min(h),
    );
    image::imageops::crop_imm(
        image,
        x0.min(w - 1),
        y0.min(h - 1),
        x1 - x0.min(w - 1),
        y1 - y0.min(h - 1),
    )
    .to_image()
}
