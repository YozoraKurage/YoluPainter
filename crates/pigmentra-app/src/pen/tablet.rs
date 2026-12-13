//! macOS のタブレットの点を `PenSample` に直す（純粋な部分）。OS の呼び出し（アプリの NSEvent の監視）は `mac_tablet`。ここは macOS 専用にせず、Linux でも単体試験できる。
//!
//! Wacom・XP-Pen などのドライバーは、ペンの動きを普通の NSEvent にして流す: マウスのイベント（左・右・その他のボタンの押し・ドラッグ・離しと移動）に、
//! `subtype` が「タブレットの点」で付き、`pressure`（0〜1）・`tilt`（各軸 −1〜1）・`rotation`（度）・`buttonMask`（ペン先・サイドボタン）が入る。
//! ペンが近づいた・離れたは `tabletProximity` で、ペン先か消しゴムの端かが `pointingDeviceType` で分かる。動かさずに押した直後などは、マウスのイベントが無く
//! `tabletPoint` のイベントだけが来る。メーカーごとの SDK は使わない。
//!
//! 値の直し方:
//! - 位置: `locationInWindow` は点で、原点は左下。ビューの高さで上下を返し、ウィンドウの倍率（`backingScaleFactor`）を掛けて、クライアント領域の物理の画素（左上が原点）にする。
//!   数でない位置の点は、位置を 0 にして詰めずに捨てる（呼ぶ側が、マウスの今の位置から取り直してからここへ渡す）。
//! - 傾き: `tilt` の各軸は −1〜1 に正規化された値。度に直す倍率は 60（傾きの範囲を ±60° と見た値。ドライバーが −1〜1 に正規化する元の角度は確かめていない）。
//!   x は右へ倒すと正で、Windows の `tiltX` と同じ。y は符号を返す: Windows の `tiltY` は「利用者の側（タブレットの下側）へ倒すと正」で、Apple の文書は `tilt.y` が正なら
//!   下（利用者の側）とあるので、文書の向きのままなら Windows と同じになる。ここでは文書とは逆の向き（符号を返した値）にしている。広く使われている別の実装が符号を返していて、
//!   ドライバーが実際に送る向きは文書と食い違うとみたため。**実機では未確認**。
//! - 回転: `rotation` は反時計回りの度とみて、時計回りの 0〜360 にする（未確認）。送らないペンは 0 なので、0 は None（core も回転が 0 のときは「情報なし」と見なす）。
//! - 消しゴムの端: `tabletProximity` で近づいたときの `pointingDeviceType` を `deviceID` ごとに覚え、次の点から付ける。離れたら忘れる。
//! - 触れている: 左ボタンの押し・ドラッグは触れている、離しは触れていない、移動は浮いている。右・その他のボタンと `tabletPoint` は `buttonMask` のペン先
//!   （`tabletPoint` はさらに、左ボタンを押している間。ウィンドウの枠のドラッグなどの入れ子の追跡では、離しのイベントが監視に届かないので、移動で押していない印に戻し、
//!   OS の今の左ボタンの状態も合わせて見る）。サイドボタンは `buttonMask` の下・上のサイドボタン、または右・その他のボタンの押し（ドライバーがサイドボタンに
//!   割り当てたクリック）。

use std::collections::HashMap;

use super::PenSample;
use crate::engine::Tilt;

/// NSEvent の `buttonMask` のビット（`NSEventButtonMask`）。
pub const MASK_TIP: u64 = 1;
pub const MASK_LOWER_SIDE: u64 = 2;
pub const MASK_UPPER_SIDE: u64 = 4;

/// 正規化された傾き（1.0）が指す角度（度）。
pub const TILT_DEGREES: f32 = 60.0;

/// `NSEventType`・`NSEventSubtype` の値（macOS の試験が objc2-app-kit の定数と同じであることを確かめる）。
pub mod ns {
    pub const LEFT_MOUSE_DOWN: u64 = 1;
    pub const LEFT_MOUSE_UP: u64 = 2;
    pub const RIGHT_MOUSE_DOWN: u64 = 3;
    pub const RIGHT_MOUSE_UP: u64 = 4;
    pub const MOUSE_MOVED: u64 = 5;
    pub const LEFT_MOUSE_DRAGGED: u64 = 6;
    pub const RIGHT_MOUSE_DRAGGED: u64 = 7;
    pub const TABLET_POINT: u64 = 23;
    pub const TABLET_PROXIMITY: u64 = 24;
    pub const OTHER_MOUSE_DOWN: u64 = 25;
    pub const OTHER_MOUSE_UP: u64 = 26;
    pub const OTHER_MOUSE_DRAGGED: u64 = 27;
    pub const SUBTYPE_TABLET_POINT: i16 = 1;
    pub const SUBTYPE_TABLET_PROXIMITY: i16 = 2;
}

/// 点の出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointKind {
    /// 左ボタンの押し・ドラッグ（ペン先で触れている）。
    LeftDown,
    LeftUp,
    /// 右・その他のボタンの押し・ドラッグ・離し（ドライバーがサイドボタンに割り当てたクリックなど）。
    OtherDown,
    OtherUp,
    /// ボタンを押さない移動（浮いている）。
    Hover,
    /// `tabletPoint` のイベント（マウスのイベントを伴わない点）。
    Tablet,
}

/// 受けたイベントの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Point(PointKind),
    Proximity,
}

/// イベントの種類から扱いを決める。タブレットのイベントでなければ None（マウスのイベントは、`subtype` がタブレットの点・近づいた離れたのときだけ）。
/// `subtype` はマウスのイベントのときだけ読む（ほかの種類のイベントには無い）ので、関数で渡す。
pub fn classify(event_type: u64, subtype: impl FnOnce() -> i16) -> Option<Input> {
    let kind = match event_type {
        ns::TABLET_POINT => return Some(Input::Point(PointKind::Tablet)),
        ns::TABLET_PROXIMITY => return Some(Input::Proximity),
        ns::LEFT_MOUSE_DOWN | ns::LEFT_MOUSE_DRAGGED => PointKind::LeftDown,
        ns::LEFT_MOUSE_UP => PointKind::LeftUp,
        ns::RIGHT_MOUSE_DOWN
        | ns::RIGHT_MOUSE_DRAGGED
        | ns::OTHER_MOUSE_DOWN
        | ns::OTHER_MOUSE_DRAGGED => PointKind::OtherDown,
        ns::RIGHT_MOUSE_UP | ns::OTHER_MOUSE_UP => PointKind::OtherUp,
        ns::MOUSE_MOVED => PointKind::Hover,
        _ => return None,
    };
    match subtype() {
        ns::SUBTYPE_TABLET_POINT => Some(Input::Point(kind)),
        ns::SUBTYPE_TABLET_PROXIMITY => Some(Input::Proximity),
        _ => None,
    }
}

/// NSEvent から読んだ、タブレットの点 1 つ（値は OS のまま。直しは `TabletState::point`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub kind: PointKind,
    /// ビュー（ウィンドウの内容）の中の位置（点）。原点は左下。
    pub location: [f64; 2],
    /// ビューの高さ（点）。
    pub height: f64,
    /// ウィンドウの倍率（`backingScaleFactor`）。
    pub scale: f64,
    pub pressure: f32,
    /// −1〜1。
    pub tilt: [f32; 2],
    /// 反時計回りの度。
    pub rotation: f32,
    /// `buttonMask`。
    pub buttons: u64,
    /// OS の今の左ボタンの状態（`NSEvent.pressedMouseButtons` の最下位のビット）。`tabletPoint` の「左ボタンを押している間」を確かめる。
    pub left_pressed: bool,
    pub device: u64,
    /// 起動してからの秒。
    pub timestamp: f64,
}

/// クライアント領域の物理の画素（左上が原点）の位置。数でない値（位置・高さ・倍率）があれば None。
pub fn client_position(location: [f64; 2], height: f64, scale: f64) -> Option<[f32; 2]> {
    let finite = [location[0], location[1], height, scale]
        .iter()
        .all(|v| v.is_finite());
    (finite && scale > 0.0).then(|| {
        [
            (location[0] * scale) as f32,
            ((height - location[1]) * scale) as f32,
        ]
    })
}

/// 正規化された傾き（各軸 −1〜1）を度にする。x は右へ倒すと正。y は Apple の文書とは逆の向き（符号を返す）で、Windows の `tiltY`（利用者の側へ倒すと正）に
/// 合わせたつもりの向き。実機では未確認。
pub fn tilt_degrees(tilt: [f32; 2]) -> Tilt {
    let axis = |v: f32| {
        if v.is_finite() {
            v.clamp(-1.0, 1.0) * TILT_DEGREES
        } else {
            0.0
        }
    };
    Tilt {
        x: axis(tilt[0]),
        // Apple の文書（y が正なら下＝利用者の側）とは逆の向きにしている（実機では未確認）
        y: -axis(tilt[1]),
    }
}

/// 反時計回りの度を、時計回りの 0〜360 にする。0 は送らないペン（None）。
pub fn clockwise_rotation(rotation: f32) -> Option<f32> {
    if !rotation.is_finite() || rotation == 0.0 {
        return None;
    }
    Some((360.0 - rotation).rem_euclid(360.0))
}

/// 起動してからの秒を、ミリ秒（u32。Windows の `dwTime` と同じく 2^32 で一周する）にする。
pub fn milliseconds(timestamp: f64) -> u32 {
    if !timestamp.is_finite() || timestamp < 0.0 {
        return 0;
    }
    ((timestamp * 1000.0) as u64 & 0xFFFF_FFFF) as u32
}

#[derive(Default)]
struct Device {
    /// 近づいたときの種類が消しゴムの端か。
    eraser: bool,
    /// 左ボタンを押している（`tabletPoint` の「触れている」に使う）。
    left_down: bool,
    /// 触れている最後の点と、それを詰めた先の目印（離れたとき、離しの点を作る）。
    touching: Option<(usize, PenSample)>,
}

/// ペンごとの状態（近づいたときの種類・触れているか）。`deviceID` で分ける。
#[derive(Default)]
pub struct TabletState {
    devices: HashMap<u64, Device>,
}

#[doc(hidden)]
pub fn release(owner: usize, sample: PenSample) -> (usize, PenSample) {
    (
        owner,
        PenSample {
            contact: false,
            pressure: 0.0,
            barrel: false,
            ..sample
        },
    )
}

impl TabletState {
    /// ペンが近づいた・離れた。種類（消しゴムの端か）は近づいたときに覚え、離れたら忘れる。触れたままの点があれば、その離しの点（と、詰めた先の目印）を返す
    /// （離しのイベントが届かなかったとき、ペンの押しが残らないように）。
    pub fn proximity(
        &mut self,
        device: u64,
        entering: bool,
        eraser: bool,
    ) -> Option<(usize, PenSample)> {
        let previous = self.devices.remove(&device);
        if entering {
            self.devices.insert(
                device,
                Device {
                    eraser,
                    ..Device::default()
                },
            );
        }
        previous
            .and_then(|d| d.touching)
            .map(|(owner, sample)| release(owner, sample))
    }

    /// 点を `PenSample` にする。`owner` は詰める先の目印（離れたときの離しの点を同じ先へ返す）。位置が数でない点は詰めない（None）。ただし触れていた点への
    /// 触れていない点なら、最後の位置の離しの点を返す（離しの点が来なくて、ペンの押しが残らないように）。
    pub fn point(&mut self, owner: usize, point: &Point) -> Option<PenSample> {
        let device = self.devices.entry(point.device).or_default();
        match point.kind {
            PointKind::LeftDown => device.left_down = true,
            // 移動は、左ボタンを押していない印（入れ子の追跡で離しが届かなかったときの残りを消す）。`tabletPoint` は OS の今の状態と合わせる
            PointKind::LeftUp | PointKind::Hover => device.left_down = false,
            PointKind::Tablet => device.left_down &= point.left_pressed,
            PointKind::OtherDown | PointKind::OtherUp => {}
        }
        let tip = point.buttons & MASK_TIP != 0;
        let contact = match point.kind {
            PointKind::LeftDown => true,
            PointKind::LeftUp | PointKind::Hover => false,
            PointKind::OtherDown | PointKind::OtherUp => tip,
            PointKind::Tablet => tip || device.left_down,
        };
        let barrel = point.buttons & (MASK_LOWER_SIDE | MASK_UPPER_SIDE) != 0
            || point.kind == PointKind::OtherDown;
        let pressure = if point.pressure.is_finite() {
            point.pressure.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let Some(pos) = client_position(point.location, point.height, point.scale) else {
            return if contact {
                None
            } else {
                device
                    .touching
                    .take()
                    .map(|(owner, last)| release(owner, last).1)
            };
        };
        let sample = PenSample {
            pos,
            pressure,
            tilt: tilt_degrees(point.tilt),
            rotation: clockwise_rotation(point.rotation),
            contact,
            eraser: device.eraser,
            barrel,
            pointer_id: point.device as u32,
            time_ms: milliseconds(point.timestamp),
        };
        device.touching = contact.then_some((owner, sample));
        Some(sample)
    }

    /// 触れている全部のペンの離しの点（機能を切ったとき、ペンの押しが残らないように）。状態は触れていないことにする。
    pub fn release_all(&mut self) -> Vec<(usize, PenSample)> {
        self.devices
            .values_mut()
            .filter_map(|d| {
                d.left_down = false;
                d.touching.take()
            })
            .map(|(owner, sample)| release(owner, sample))
            .collect()
    }
}
