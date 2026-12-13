//! ファイルを落とした場所（ウィンドウの中の egui の点）。
//!
//! winit 0.30 は、Windows と macOS のファイルのドロップで、落とした点を渡さない（`DroppedFile`・`HoveredFile` はファイルのパスだけで、点を持たない）。
//! ほかのアプリからドラッグしてくると、カーソルは一度ウィンドウの外へ出るので、egui のポインタの位置（`latest_pos`）も無い。
//! そこで、egui の位置があればそれを使い、無いときだけ OS のカーソルの位置をそのビューポートの egui の点に直して使う。
//! 落としていない間（`dropped_files` も `hovered_files` も空）は OS を呼ばない。
//! Linux は OS の位置を持たず、egui の位置だけ。座標の計算は OS を呼ばない純粋な関数に分けてある。

use egui::{Pos2, Rect};

/// ファイルを落とした場所（落としている間でなければ、egui のポインタの位置）。
pub fn drop_point(ctx: &egui::Context) -> Option<Pos2> {
    let (egui_pos, dropping) = ctx.input(|i| {
        (
            i.pointer.latest_pos(),
            !i.raw.dropped_files.is_empty() || !i.raw.hovered_files.is_empty(),
        )
    });
    choose(egui_pos, dropping, || os_point(ctx))
}

/// egui の位置が先。無く、ファイルを落としている間だけ OS の位置を取りに行く。
#[doc(hidden)]
pub fn choose(
    egui_pos: Option<Pos2>,
    dropping: bool,
    os: impl FnOnce() -> Option<Pos2>,
) -> Option<Pos2> {
    match egui_pos {
        Some(p) => Some(p),
        None if dropping => os(),
        None => None,
    }
}

/// Windows のカーソル（画面の物理の画素）を、ウィンドウの内側の左上を原点にした egui の点にする。
/// egui-winit の `inner_rect`（内側の位置の画素 ÷ pixels_per_point）と同じ単位。内側の矩形が分からなければ None。
#[cfg_attr(not(windows), allow(dead_code))]
#[doc(hidden)]
pub fn windows_point(
    cursor_px: [i32; 2],
    pixels_per_point: f32,
    inner: Option<Rect>,
) -> Option<Pos2> {
    let inner = inner?;
    if !(pixels_per_point.is_finite() && pixels_per_point > 0.0) {
        return None;
    }
    Some(
        Pos2::new(
            cursor_px[0] as f32 / pixels_per_point,
            cursor_px[1] as f32 / pixels_per_point,
        ) - inner.min.to_vec2(),
    )
}

/// macOS の contentView の点（原点は反転していなければ左下）を、上が原点の egui の点にする。
/// egui の点 = ビューの点 ÷ 拡大率（`zoom_factor`）。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[doc(hidden)]
pub fn mac_point(view_point: [f64; 2], height: f64, flipped: bool, zoom: f32) -> Option<Pos2> {
    if !(view_point[0].is_finite() && view_point[1].is_finite() && zoom.is_finite() && zoom > 0.0) {
        return None;
    }
    let y = if flipped {
        view_point[1]
    } else {
        height - view_point[1]
    };
    Some(Pos2::new(view_point[0] as f32 / zoom, y as f32 / zoom))
}

#[cfg(windows)]
fn os_point(ctx: &egui::Context) -> Option<Pos2> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let mut at = POINT::default();
    // SAFETY: 出力の POINT への参照だけを渡す。
    unsafe { GetCursorPos(&mut at) }.ok()?;
    windows_point(
        [at.x, at.y],
        ctx.pixels_per_point(),
        ctx.input(|i| i.viewport().inner_rect),
    )
}

#[cfg(target_os = "macos")]
fn os_point(ctx: &egui::Context) -> Option<Pos2> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSEvent, NSWindow};

    let mtm = MainThreadMarker::new()?;
    let at = NSEvent::mouseLocation();
    // カーソルの下のウィンドウ（ほかのアプリのウィンドウなら、このアプリの表に無いので None）
    let number = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(at, 0, mtm);
    let window = NSApplication::sharedApplication(mtm).windowWithWindowNumber(number)?;
    let view = window.contentView()?;
    let local = view.convertPoint_fromView(window.convertPointFromScreen(at), None);
    mac_point(
        [local.x, local.y],
        view.bounds().size.height,
        view.isFlipped(),
        ctx.zoom_factor(),
    )
}

#[cfg(not(any(windows, target_os = "macos")))]
fn os_point(_ctx: &egui::Context) -> Option<Pos2> {
    None
}
