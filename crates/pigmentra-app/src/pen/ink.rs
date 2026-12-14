//! Windows Ink（`POINTER_PEN_INFO`）の履歴の点 1 つを、ペンの 1 点の値に直す（OS に依らない純粋な部分）。
//! `GetPointerPenInfoHistory` などの呼び出しとクライアントの位置への変換（`ScreenToClient`）は `win_ink`（Windows だけ）。ここは Linux でも単体テストできる
//! （`wintab` と `win_tab` の分け方と同じ）。
//!
//! 値の直し方:
//! - 位置: 機器の矩形と画面の矩形が読めて、機器の矩形に広さがあれば、himetric の位置を画面の矩形へ f64 で写す（整数の画素より細かい）。
//!   そうでなければ `ptPixelLocation`（整数の画素）。
//! - 筆圧: `PEN_MASK_PRESSURE` があれば `pressure / 1024` を 0〜1 に丸める。無ければ 1。
//! - 傾き: `PEN_MASK_TILT_X`・`PEN_MASK_TILT_Y` ごとに、あればその値（度）、無ければ 0。
//! - 回転: `PEN_MASK_ROTATION` があれば `rotation % 360`、無ければ None。
//! - 触れている: `POINTER_FLAG_INCONTACT`。消しゴムの端: `PEN_FLAG_ERASER` か `PEN_FLAG_INVERTED`。サイドボタン: `PEN_FLAG_BARREL`。
//! - 時刻: `dwTime`。

use super::PenSample;
use crate::engine::Tilt;

// ───────── 定数（winuser.h・winuser の POINTER_FLAG_*。`win_ink` が `windows` クレートの値と同じことをビルドのときに確かめる） ─────────

pub const PEN_FLAG_BARREL: u32 = 0x0000_0001;
pub const PEN_FLAG_INVERTED: u32 = 0x0000_0002;
pub const PEN_FLAG_ERASER: u32 = 0x0000_0004;
pub const PEN_MASK_PRESSURE: u32 = 0x0000_0001;
pub const PEN_MASK_ROTATION: u32 = 0x0000_0002;
pub const PEN_MASK_TILT_X: u32 = 0x0000_0004;
pub const PEN_MASK_TILT_Y: u32 = 0x0000_0008;
pub const POINTER_FLAG_INCONTACT: u32 = 0x0000_0004;

/// 矩形（`RECT` と同じ並び）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InkRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// 履歴の点 1 つの生の値（`POINTER_PEN_INFO` と `POINTER_INFO` から、`win_ink` が写す）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InkPoint {
    /// `ptHimetricLocation`。
    pub himetric: [i32; 2],
    /// `ptPixelLocation`（画面の整数の画素）。
    pub pixel: [i32; 2],
    /// `GetPointerDeviceRects` が成功したときの（機器の矩形、画面の矩形）。失敗したときは None。
    pub rects: Option<(InkRect, InkRect)>,
    /// `penMask`。
    pub pen_mask: u32,
    /// `pressure`（0〜1024）。
    pub pressure: u32,
    pub tilt_x: i32,
    pub tilt_y: i32,
    /// `rotation`（度）。
    pub rotation: u32,
    /// `pointerInfo.pointerFlags`。
    pub pointer_flags: u32,
    /// `penFlags`。
    pub pen_flags: u32,
    /// メッセージのポインタの番号。
    pub pointer_id: u32,
    /// `pointerInfo.dwTime`。
    pub time_ms: u32,
}

/// `PenSample` のうち位置以外の値（位置はクライアントの位置に直してから `with_pos` で付ける）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkValues {
    pub pressure: f32,
    pub tilt: Tilt,
    pub rotation: Option<f32>,
    pub contact: bool,
    pub eraser: bool,
    pub barrel: bool,
    pub pointer_id: u32,
    pub time_ms: u32,
}

impl InkValues {
    /// クライアントの位置 `pos` を付けて `PenSample` にする。
    pub fn with_pos(self, pos: [f32; 2]) -> PenSample {
        PenSample {
            pos,
            pressure: self.pressure,
            tilt: self.tilt,
            rotation: self.rotation,
            contact: self.contact,
            eraser: self.eraser,
            barrel: self.barrel,
            pointer_id: self.pointer_id,
            time_ms: self.time_ms,
        }
    }
}

/// 点の画面の位置（仮想スクリーンの物理の画素、f64）。
pub fn screen_position(p: &InkPoint) -> [f64; 2] {
    if let Some((device, display)) = p.rects {
        if device.right > device.left && device.bottom > device.top {
            let rx = (display.right - display.left) as f64 / (device.right - device.left) as f64;
            let ry = (display.bottom - display.top) as f64 / (device.bottom - device.top) as f64;
            return [
                display.left as f64 + p.himetric[0] as f64 * rx,
                display.top as f64 + p.himetric[1] as f64 * ry,
            ];
        }
    }
    [p.pixel[0] as f64, p.pixel[1] as f64]
}

/// 履歴の点 1 つを、位置以外の値と画面の位置にする。
pub fn read(p: &InkPoint) -> (InkValues, [f64; 2]) {
    let pressure = if p.pen_mask & PEN_MASK_PRESSURE != 0 {
        (p.pressure as f32 / 1024.0).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let tilt = Tilt {
        x: if p.pen_mask & PEN_MASK_TILT_X != 0 {
            p.tilt_x as f32
        } else {
            0.0
        },
        y: if p.pen_mask & PEN_MASK_TILT_Y != 0 {
            p.tilt_y as f32
        } else {
            0.0
        },
    };
    let values = InkValues {
        pressure,
        tilt,
        rotation: (p.pen_mask & PEN_MASK_ROTATION != 0).then_some((p.rotation % 360) as f32),
        contact: p.pointer_flags & POINTER_FLAG_INCONTACT != 0,
        eraser: p.pen_flags & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED) != 0,
        barrel: p.pen_flags & PEN_FLAG_BARREL != 0,
        pointer_id: p.pointer_id,
        time_ms: p.time_ms,
    };
    (values, screen_position(p))
}

