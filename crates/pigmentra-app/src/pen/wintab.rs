//! WinTab（Wacom などのタブレットのドライバーが `Wintab32.dll` で出す入力）のパケットを `PenSample` に直す（OS に依らない純粋な部分）。
//! `Wintab32.dll` の呼び出しとウィンドウのメッセージは `win_tab`（Windows だけ）。ここは Linux でも単体試験できる。
//!
//! 値の直し方（出どころは WinTab 1.1 の仕様の `wintab.h`・`pktdef.h` と、Wacom の Wintab のリファレンス・開発者サポート）:
//! - 文脈は `WTI_DEFSYSCTX`（システムのカーソルを動かす既定の文脈）から作る。パケットは状態・時刻・カーソル・ボタン・X・Y・筆圧・向きで、ボタンは押している物のビット
//!   （`lcPktMode` を 0 にした絶対の形）。`lcIn*`・`lcSys*`・`lcSysMode` は変えない（変えると、利用者がドライバーの設定で決めたタブレットの範囲と画面の割り当てを
//!   上書きする）。`lcOut*` だけを機器の広さ（`lcIn*`）にして、整数の画素に丸められる前の値を受ける。
//! - 位置: パケットの X・Y は `lcOut*` の範囲に対する割合 u・v（Y は機器の下が 0）に直し、画面の矩形へ f64 で写す（Y は反転）。画面の矩形の候補は、ドライバーが文脈に
//!   書いた `lcSys*`・各モニター・仮想デスクトップ。ドライバーが割り当てを隠す設定（モニターへの割り当て・マウスモード）があるので、1 回に読んだ点の最後の位置を OS のカーソルと
//!   比べる（`ScreenMap`）。今の候補はカーソルと 12 画素以内のあいだだけ使い、新しく掴む・替えるのは、離れた 2 か所で同じ候補が最も合ったときだけ（押しの途中では替えない）。
//!   合わない回の点はカーソルの位置に置く。相対モード（`lcSysMode`）は候補を試さず、いつもカーソルの位置。
//! - 押しの持ち主: ペンの 1 本の押しは、始まりの点が先に来た側（Windows Ink か WinTab）の物になり、離すまで替えない（`PressOwner`）。もう一方の側の点はその間入れない。
//! - 筆圧: `DVC_NPRESSURE` の最小・最大で 0〜1。筆圧を持たない機器・カーソルは、触れている間 1。
//! - 傾き: `PK_ORIENTATION` の方位（時計回り、機器の上が 0）と高さ（紙との角、垂直が最大。裏返しは負）を、Windows Ink と同じ意味の傾き（x は右へ倒すと正、y は利用者の側へ
//!   倒すと正、度）に直す。角度の数は `DVC_ORIENTATION` の `axResolution`（円周あたりの数、16.16 の固定小数）から求める。
//! - 回転: 向きのねじれ。ねじれの軸を持たない機器は None。
//! - 消しゴムの端: パケットの状態の `TPS_INVERT`、またはカーソルの種類の `CRC_INVERT`（裏返した向きを表す）。
//! - 触れている: 先のボタン（ビット 0）か筆圧 > 0。サイドボタン: 先以外のボタンのビット。
//! - 時刻: パケットの時刻（0 のときは受け取った時刻）。

use super::PenSample;
use crate::engine::Tilt;
use crate::lang::Lang;

// ───────── 定数（wintab.h） ─────────

pub const PK_CONTEXT: u32 = 0x0001;
pub const PK_STATUS: u32 = 0x0002;
pub const PK_TIME: u32 = 0x0004;
pub const PK_CURSOR: u32 = 0x0020;
pub const PK_BUTTONS: u32 = 0x0040;
pub const PK_X: u32 = 0x0080;
pub const PK_Y: u32 = 0x0100;
pub const PK_NORMAL_PRESSURE: u32 = 0x0400;
pub const PK_ORIENTATION: u32 = 0x1000;
pub const PK_ROTATION: u32 = 0x2000;

/// 文脈が送るパケットの内容（`RawPacket` の並びと同じ順）。
pub const PACKET_DATA: u32 = PK_STATUS
    | PK_TIME
    | PK_CURSOR
    | PK_BUTTONS
    | PK_X
    | PK_Y
    | PK_NORMAL_PRESSURE
    | PK_ORIENTATION;
/// パケットを作る変化（動き・筆圧・向き・ボタン）。
pub const MOVE_MASK: u32 = PK_BUTTONS | PK_X | PK_Y | PK_NORMAL_PRESSURE | PK_ORIENTATION;

pub const CXO_SYSTEM: u32 = 0x0001;
pub const CXO_MESSAGES: u32 = 0x0004;

/// パケットの状態（`pkStatus`）: カーソルが裏返っている。
pub const TPS_INVERT: u32 = 0x0010;
/// カーソルの種類の機能（`CSR_CAPABILITIES`）: 裏返した向きを表す。
pub const CRC_INVERT: u32 = 0x0004;

/// 単位: 円周。
pub const TU_CIRCLE: u32 = 3;

/// 文脈の重なりの状態（`WT_CTXOVERLAP` の `lParam`）。
pub const CXS_DISABLED: u32 = 0x0001;
pub const CXS_OBSCURED: u32 = 0x0002;
pub const CXS_ONTOP: u32 = 0x0004;

pub const WT_DEFBASE: u32 = 0x7FF0;
pub const WT_MAXOFFSET: u32 = 0xF;
/// メッセージの番号（`lcMsgBase` からの差）。
pub const WT_PACKET: u32 = 0;
pub const WT_CTXOPEN: u32 = 1;
pub const WT_CTXCLOSE: u32 = 2;
pub const WT_CTXUPDATE: u32 = 3;
pub const WT_CTXOVERLAP: u32 = 4;
pub const WT_PROXIMITY: u32 = 5;
pub const WT_INFOCHANGE: u32 = 6;
pub const WT_CSRCHANGE: u32 = 7;

/// `WTInfo` の分類と項目。
pub const WTI_INTERFACE: u32 = 1;
pub const IFC_WINTABID: u32 = 1;
pub const WTI_DEFSYSCTX: u32 = 4;
pub const WTI_DEVICES: u32 = 100;
pub const WTI_CURSORS: u32 = 200;
pub const IFC_NDEVICES: u32 = 4;
pub const DVC_NPRESSURE: u32 = 15;
pub const DVC_ORIENTATION: u32 = 17;
pub const CSR_NAME: u32 = 1;
pub const CSR_PKTDATA: u32 = 3;
pub const CSR_TYPE: u32 = 20;
pub const CSR_CAPABILITIES: u32 = 19;

/// ボタンのビット: 先（ビット 0）。それ以外はサイドボタンとして扱う。
pub const BUTTON_TIP: u32 = 1;

/// 点の `pointer_id`（WinTab の点はどれもこの番号。Windows Ink の点と同時には来ない）。
pub const POINTER_ID: u32 = 0x5754;

/// 今の写し先を使い続けてよい差（物理の画素、縦横の差の和）。パケットとカーソルの読みの時刻の違いによる動きの分だけ許す（これを越える差のまま描くと、ずれて描いて、替えたときに跳ぶ）。
pub const HOLD_TOLERANCE: f64 = 12.0;
/// 新しく写し先を掴むとき、同じ候補が最も合った 2 回のカーソルの位置が離れているべき差（縦横の差の和）。端や隅で複数の候補が同じ位置に写るのを、これで見分ける。
pub const GRAB_APART: f64 = 100.0;

// ───────── ドライバーとやり取りする形（`#[repr(C)]`） ─────────

/// `AXIS`。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Axis {
    pub min: i32,
    pub max: i32,
    pub units: u32,
    /// 1 単位あたりの数（16.16 の固定小数。円周なら円周あたりの数）。
    pub resolution: u32,
}

/// `ORIENTATION`（方位・高さ・ねじれ）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Orientation {
    pub azimuth: i32,
    pub altitude: i32,
    pub twist: i32,
}

/// パケット 1 つ（`PACKET_DATA` の項目。ドライバーが出すバイト列は `PacketLayout` で読む）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawPacket {
    pub status: u32,
    pub time: u32,
    pub cursor: u32,
    pub buttons: u32,
    pub x: i32,
    pub y: i32,
    pub pressure: u32,
    pub orientation: Orientation,
}

/// ドライバーが出すパケットのバイト列の並び。並びは文脈の `lcPktData` の印の順（`pktdef.h` の `PACKET`）で、項目は全部 4 バイトの整数
/// （向きは 3 つ並び）。文脈を開いたあとにドライバーが返した `lcPktData` で作り、要求した並びと違っても（印を外された）読めるようにする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PacketLayout {
    data: u32,
    size: usize,
}

impl PacketLayout {
    /// 取りうる並びのうち最大のパケットのバイト数（`PACKET_DATA` の全部の項目）。受け皿の大きさと、一度に頼む数の元（ドライバーが並びを変えても溢れない）。
    pub const MAX_SIZE: usize = 40;

    /// 並び（印）から。`PACKET_DATA` の外の印（文脈のハンドルは 8 バイトで詰め方に依る、ほかは使わない）を含むなら None。
    pub fn new(data: u32) -> Option<PacketLayout> {
        if data & !PACKET_DATA != 0 {
            return None;
        }
        let words = [
            PK_STATUS,
            PK_TIME,
            PK_CURSOR,
            PK_BUTTONS,
            PK_X,
            PK_Y,
            PK_NORMAL_PRESSURE,
        ]
        .iter()
        .filter(|&&bit| data & bit != 0)
        .count()
            + if data & PK_ORIENTATION != 0 { 3 } else { 0 };
        Some(PacketLayout {
            data,
            size: words * 4,
        })
    }

    /// パケット 1 つのバイト数。
    pub fn size(&self) -> usize {
        self.size
    }

    /// 位置が入っているか（入っていなければ使えない並び）。
    pub fn has_position(&self) -> bool {
        self.data & PK_X != 0 && self.data & PK_Y != 0
    }

    /// バイト列の先頭から 1 つ読む（無い項目は 0）。足りなければ None。
    pub fn read(&self, bytes: &[u8]) -> Option<RawPacket> {
        if bytes.len() < self.size {
            return None;
        }
        let mut at = 0;
        let mut word = |present: bool| -> u32 {
            if !present {
                return 0;
            }
            let value =
                u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
            at += 4;
            value
        };
        let status = word(self.data & PK_STATUS != 0);
        let time = word(self.data & PK_TIME != 0);
        let cursor = word(self.data & PK_CURSOR != 0);
        let buttons = word(self.data & PK_BUTTONS != 0);
        let x = word(self.data & PK_X != 0) as i32;
        let y = word(self.data & PK_Y != 0) as i32;
        let pressure = word(self.data & PK_NORMAL_PRESSURE != 0);
        let has_orientation = self.data & PK_ORIENTATION != 0;
        let orientation = Orientation {
            azimuth: word(has_orientation) as i32,
            altitude: word(has_orientation) as i32,
            twist: word(has_orientation) as i32,
        };
        Some(RawPacket {
            status,
            time,
            cursor,
            buttons,
            x,
            y,
            pressure,
            orientation,
        })
    }
}

/// `LOGCONTEXTA`（名前が 1 バイト文字の版。全部 4 バイトの項目なので、詰め方によらない並び）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct LogContext {
    pub name: [u8; 40],
    pub options: u32,
    pub status: u32,
    pub locks: u32,
    pub msg_base: u32,
    pub device: u32,
    pub pkt_rate: u32,
    pub pkt_data: u32,
    pub pkt_mode: u32,
    pub move_mask: u32,
    pub btn_dn_mask: u32,
    pub btn_up_mask: u32,
    pub in_org: [i32; 3],
    pub in_ext: [i32; 3],
    pub out_org: [i32; 3],
    pub out_ext: [i32; 3],
    pub sens: [u32; 3],
    pub sys_mode: i32,
    pub sys_org: [i32; 2],
    pub sys_ext: [i32; 2],
    pub sys_sens: [u32; 2],
}

impl LogContext {
    pub fn zeroed() -> LogContext {
        LogContext {
            name: [0; 40],
            options: 0,
            status: 0,
            locks: 0,
            msg_base: 0,
            device: 0,
            pkt_rate: 0,
            pkt_data: 0,
            pkt_mode: 0,
            move_mask: 0,
            btn_dn_mask: 0,
            btn_up_mask: 0,
            in_org: [0; 3],
            in_ext: [0; 3],
            out_org: [0; 3],
            out_ext: [0; 3],
            sens: [0; 3],
            sys_mode: 0,
            sys_org: [0; 2],
            sys_ext: [0; 2],
            sys_sens: [0; 2],
        }
    }

    /// 既定のシステムの文脈（`WTI_DEFSYSCTX`）から、こちらの文脈を作る。パケットの内容と、動きの印・ボタンの印を決め、出力の範囲を機器の広さにする。
    /// `lcIn*`・`lcSys*`・`lcSysMode` は変えない（利用者がドライバーで決めた範囲と画面の割り当てを上書きしないため）。
    pub fn ours(default: &LogContext) -> LogContext {
        let mut lc = *default;
        lc.name = [0; 40];
        let name = b"Pigmentra";
        lc.name[..name.len()].copy_from_slice(name);
        lc.options = default.options | CXO_SYSTEM | CXO_MESSAGES;
        lc.pkt_data = PACKET_DATA;
        lc.pkt_mode = 0;
        lc.move_mask = MOVE_MASK;
        lc.btn_dn_mask = u32::MAX;
        lc.btn_up_mask = u32::MAX;
        lc.out_org = default.in_org;
        lc.out_ext = default.in_ext;
        lc
    }
}

// ───────── メッセージ ─────────

/// ウィンドウのメッセージが WinTab のメッセージなら、`lcMsgBase` からの差（`WT_PACKET` など）。
pub fn message_offset(msg: u32, base: u32) -> Option<u32> {
    (msg >= base && msg - base <= WT_MAXOFFSET).then(|| msg - base)
}

// ───────── 位置 ─────────

/// 画面の矩形（物理の画素。左上が原点）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn new(left: i32, top: i32, width: i32, height: i32) -> Rect {
        Rect {
            left: left as f64,
            top: top as f64,
            width: width as f64,
            height: height as f64,
        }
    }

    pub fn is_valid(&self) -> bool {
        self.width > 0.0 && self.height > 0.0
    }
}

/// パケットの X・Y を、文脈の出力の範囲（`lcOut*`）に対する割合にする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputRange {
    pub org: [i32; 2],
    pub ext: [i32; 2],
}

impl OutputRange {
    pub fn of(lc: &LogContext) -> OutputRange {
        OutputRange {
            org: [lc.out_org[0], lc.out_org[1]],
            ext: [lc.out_ext[0], lc.out_ext[1]],
        }
    }

    /// 機器の左が u=0・右が 1、下が v=0・上が 1（範囲の外は端に寄せる）。広さが 0 なら None。
    /// 出力の範囲は、広さの符号によらず `org` から `org + |ext|`。広さが負なら、その軸は反転している（機器の下・左が範囲の終わり側）ので、割合を `1 - 割合` にする。
    pub fn fraction(&self, x: i32, y: i32) -> Option<[f64; 2]> {
        if self.ext[0] == 0 || self.ext[1] == 0 {
            return None;
        }
        let axis = |value: i32, org: i32, ext: i32| {
            let raw = (value as f64 - org as f64) / (ext as f64).abs();
            if ext < 0 {
                1.0 - raw
            } else {
                raw
            }
        };
        let u = axis(x, self.org[0], self.ext[0]);
        let v = axis(y, self.org[1], self.ext[1]);
        (u.is_finite() && v.is_finite()).then(|| [u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)])
    }
}

/// 割合を画面の矩形へ写す（Y は機器の下が 0 なので反転）。整数に丸めない。
pub fn to_screen(fraction: [f64; 2], rect: Rect) -> [f64; 2] {
    [
        rect.left + fraction[0] * rect.width,
        rect.top + (1.0 - fraction[1]) * rect.height,
    ]
}

/// 画面の位置の 1 成分を、整数の画素（切り下げ）と 0 以上 1 未満の端数に分ける（`ScreenToClient` が整数しか受けないので、端数は後で加える）。
/// 負の位置（主のモニターより左・上）でも端数は 0 以上で、`整数 + 端数` が元の値になる。数でない・整数に入らない値は None。
pub fn split_position(v: f64) -> Option<(i32, f32)> {
    let floor = v.floor();
    (v.is_finite() && floor >= i32::MIN as f64 && floor <= i32::MAX as f64)
        .then_some((floor as i32, (v - floor) as f32))
}

/// 写し先の矩形の出どころ（ログに出す）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapKind {
    /// ドライバーが文脈に書いた `lcSys*`。
    Driver,
    /// i 番目のモニター。
    Monitor(usize),
    /// 仮想デスクトップ全体。
    Desktop,
}

/// 画面への写し先を選ぶ。候補（ドライバーの `lcSys*`・各モニター・仮想デスクトップ）のうち、1 回に読んだ最後の点の位置が OS のカーソルと重なる物を使う。
///
/// - 今の候補は、カーソルとの差が `HOLD_TOLERANCE` 以内のあいだだけ使う。越えた回は、候補を残したまま、その回の点をカーソルの位置に置く
///   （一時の遅れで写しを失わない。マウスモードのように合わないままなら、毎回カーソルの位置になる）。
/// - 新しく掴む・替えるのは、候補のうち最も差が小さい物が `HOLD_TOLERANCE` 以内で、同じ候補が、`GRAB_APART` 以上離れたカーソルの位置で、間に合わない回を挟まずに
///   もう 1 度そうなったときだけ。1 か所の偶然（端・隅・マウスモードの重なり）では掴まない。押しの途中（`pressing`）は掴まず、替えない。
/// - 候補が無い（相対モード）ときは、いつも None。
#[derive(Clone, Debug)]
pub struct ScreenMap {
    candidates: Vec<(MapKind, Rect)>,
    current: Option<usize>,
    /// 1 回最も合った候補と、そのときのカーソルの位置（離れたもう 1 回で掴む）。
    pending: Option<(usize, [f64; 2])>,
}

impl ScreenMap {
    /// 候補は、ドライバー・モニター・仮想デスクトップの順（同じ程度に合うときは前を取る）。矩形になっていない候補は入れない。
    pub fn new(driver: Option<Rect>, monitors: &[Rect], desktop: Option<Rect>) -> ScreenMap {
        let mut candidates = Vec::new();
        if let Some(r) = driver.filter(Rect::is_valid) {
            candidates.push((MapKind::Driver, r));
        }
        for (i, r) in monitors.iter().enumerate() {
            if r.is_valid() {
                candidates.push((MapKind::Monitor(i), *r));
            }
        }
        if let Some(r) = desktop.filter(Rect::is_valid) {
            candidates.push((MapKind::Desktop, r));
        }
        ScreenMap {
            candidates,
            current: None,
            pending: None,
        }
    }

    /// 候補を持たない写し先（相対モード。点の位置はいつもカーソル）。
    pub fn none() -> ScreenMap {
        ScreenMap::new(None, &[], None)
    }

    /// 今の写し先。
    pub fn current(&self) -> Option<(MapKind, Rect)> {
        self.current.map(|i| self.candidates[i])
    }

    /// 候補は変えずに、選びと待っていた物を忘れる（画面の構成が読み直せなかったとき）。
    pub fn forget(&mut self) {
        self.current = None;
        self.pending = None;
    }

    /// 候補の先頭（カーソルが読めないときの、仮の写し先）。
    fn first(&self) -> Option<(MapKind, Rect)> {
        self.candidates.first().copied()
    }

    /// 割合 `fraction` の点が、OS のカーソル `cursor` と重なる写し先を決めて、この回に使う写し先を返す（合わなければ None）。
    pub fn settle(
        &mut self,
        fraction: [f64; 2],
        cursor: [f64; 2],
        pressing: bool,
    ) -> Option<(MapKind, Rect)> {
        let error = |rect: Rect| {
            let p = to_screen(fraction, rect);
            (p[0] - cursor[0]).abs() + (p[1] - cursor[1]).abs()
        };
        if let Some(i) = self.current {
            if error(self.candidates[i].1) <= HOLD_TOLERANCE {
                self.pending = None;
                return self.current();
            }
        }
        // 今の候補が合わない回。押しの途中は掴まない・替えない
        if pressing {
            self.pending = None;
            return None;
        }
        let mut best: Option<(usize, f64)> = None;
        for (i, (_, rect)) in self.candidates.iter().enumerate() {
            let e = error(*rect);
            if e <= HOLD_TOLERANCE && best.is_none_or(|(_, b)| e < b) {
                best = Some((i, e));
            }
        }
        let Some((best, _)) = best else {
            self.pending = None;
            return None;
        };
        match self.pending {
            Some((candidate, at))
                if candidate == best
                    && (at[0] - cursor[0]).abs() + (at[1] - cursor[1]).abs() >= GRAB_APART =>
            {
                self.current = Some(best);
                self.pending = None;
                self.current()
            }
            // 同じ候補が近くでもう 1 度合っただけなら、最初の位置を覚えたまま待つ
            Some((candidate, _)) if candidate == best => None,
            _ => {
                self.pending = Some((best, cursor));
                None
            }
        }
    }
}

/// 1 回に読んだ点の画面の位置。`cursor` は読んだ時点の OS のカーソル（読めなければ None）。`touching` は前の回から触れたままか。
/// 最後の点とカーソルで写し先を選び（`ScreenMap::settle`）、使える写し先があれば全部の点をそこへ写す（f64）。なければ、全部の点をカーソルの位置に置く。
/// カーソルが読めないときは、今の写し先（無ければ候補の先頭）で写す。
pub fn batch_positions(
    packets: &[RawPacket],
    range: &OutputRange,
    map: &mut ScreenMap,
    cursor: Option<[f64; 2]>,
    touching: bool,
) -> Vec<Option<[f64; 2]>> {
    let fractions: Vec<Option<[f64; 2]>> =
        packets.iter().map(|p| range.fraction(p.x, p.y)).collect();
    let last = fractions.last().copied().flatten();
    let pressing = touching
        || packets
            .iter()
            .any(|p| tip_down(p.buttons) || p.pressure > 0);
    let rect = match (cursor, last) {
        (Some(c), Some(f)) => map.settle(f, c, pressing).map(|(_, r)| r),
        (Some(_), None) => None,
        (None, _) => map.current().or_else(|| map.first()).map(|(_, r)| r),
    };
    fractions
        .iter()
        .map(|f| match (rect, f) {
            (Some(r), Some(f)) => Some(to_screen(*f, r)),
            _ => cursor,
        })
        .collect()
}

// ───────── 筆圧・向き・ボタン・時刻 ─────────

/// 筆圧を 0〜1 にする。範囲が使えない（最大が最小以下）なら None。
pub fn normalize_pressure(raw: u32, axis: &Axis) -> Option<f32> {
    let span = axis.max as f64 - axis.min as f64;
    if span <= 0.0 {
        return None;
    }
    Some(((raw as f64 - axis.min as f64) / span).clamp(0.0, 1.0) as f32)
}

/// 機器の向きの軸（円周あたりの数）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrientationAxes {
    /// 方位・高さの円周あたりの数。どちらかが 0 なら傾きを送れない機器。
    pub tilt_circle: Option<[f64; 2]>,
    /// ねじれの円周あたりの数。0 なら回転を送れない機器。
    pub twist_circle: Option<f64>,
}

impl OrientationAxes {
    /// `DVC_ORIENTATION`（方位・高さ・ねじれの 3 つ）から。方位・高さは、単位が円周（`TU_CIRCLE`）で解像度が正の軸だけ使う（違えば傾きを送れない機器）。
    pub fn from_axes(axes: &[Axis; 3]) -> OrientationAxes {
        let circle = |a: &Axis| {
            let c = a.resolution as f64 / 65536.0;
            (c.is_finite() && c > 0.0).then_some(c)
        };
        let angle = |a: &Axis| circle(a).filter(|_| a.units == TU_CIRCLE);
        OrientationAxes {
            tilt_circle: angle(&axes[0]).zip(angle(&axes[1])).map(|(a, b)| [a, b]),
            twist_circle: circle(&axes[2]),
        }
    }
}

/// 方位（時計回り、機器の上が 0）と高さ（紙との角。垂直が最大。裏返しは負）から、Windows Ink と同じ意味の傾き（度）にする。
/// 画面の右を x、利用者の側を y とすると、ペンの先から後ろの端へ向かう向きは (cos 高さ × sin 方位, -cos 高さ × cos 方位, sin 高さ) で、
/// 傾き x・y はそれぞれ x・y の成分と垂直の成分の角（x は右へ倒すと正、y は利用者の側へ倒すと正）。
/// 全部 0 の向きは、向きを送っていない（平らに寝たペンと区別できない）とみて、垂直。
pub fn tilt_degrees(o: &Orientation, circles: [f64; 2]) -> Tilt {
    if o.azimuth == 0 && o.altitude == 0 && o.twist == 0 {
        return Tilt::default();
    }
    let turn = std::f64::consts::TAU;
    let azimuth = o.azimuth as f64 / circles[0] * turn;
    let altitude = (o.altitude as f64).abs() / circles[1] * turn;
    let altitude = altitude.clamp(0.0, std::f64::consts::FRAC_PI_2);
    let along = altitude.sin();
    let across = altitude.cos();
    // 数値の誤差で 0 にならなかった成分は 0 にする（真横に寝かせたとき、もう一方の軸が ±90° に振れないように）
    let angle = |across_part: f64| {
        let across_part = if across_part.abs() < 1e-12 {
            0.0
        } else {
            across_part
        };
        let v = across_part.atan2(along);
        if v.is_finite() {
            v.to_degrees().clamp(-90.0, 90.0) as f32
        } else {
            0.0
        }
    };
    Tilt {
        x: angle(across * azimuth.sin()),
        y: angle(-across * azimuth.cos()),
    }
}

/// ねじれ（時計回り）を 0〜360 の度にする。
pub fn rotation_degrees(twist: i32, circle: f64) -> Option<f32> {
    let degrees = (twist as f64 / circle * 360.0).rem_euclid(360.0);
    degrees.is_finite().then_some(degrees as f32)
}

/// ボタンのビットから、先が押されているか。
pub fn tip_down(buttons: u32) -> bool {
    buttons & BUTTON_TIP != 0
}

/// ボタンのビットから、サイドボタン（先以外のボタン）が押されているか。
pub fn side_down(buttons: u32) -> bool {
    buttons & !BUTTON_TIP != 0
}

/// パケットの時刻（ミリ秒）。ドライバーが時刻を入れない（0）ときは、受け取った時刻。
pub fn packet_time(raw: u32, received: u32) -> u32 {
    if raw != 0 {
        raw
    } else {
        received
    }
}

/// カーソルの種類（ペン先・消しゴムの端など）ごとの情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorInfo {
    /// 裏返した向き（消しゴムの端）を表す種類。
    pub invert: bool,
    /// 筆圧を送る種類。
    pub pressure: bool,
    /// 向きを送る種類。
    pub orientation: bool,
}

impl Default for CursorInfo {
    /// 問い合わせが答えない種類は、機器の軸に任せる（筆圧・向きは送る物として扱う）。
    fn default() -> Self {
        CursorInfo {
            invert: false,
            pressure: true,
            orientation: true,
        }
    }
}

impl CursorInfo {
    /// `CSR_CAPABILITIES` と `CSR_PKTDATA` の答えから（答えが無ければ None）。
    pub fn from_info(capabilities: Option<u32>, packet_data: Option<u32>) -> CursorInfo {
        CursorInfo {
            invert: capabilities.is_some_and(|c| c & CRC_INVERT != 0),
            pressure: packet_data.is_none_or(|d| d & PK_NORMAL_PRESSURE != 0),
            orientation: packet_data.is_none_or(|d| d & PK_ORIENTATION != 0),
        }
    }
}

/// 消しゴムの端か（パケットの状態が裏返し、または裏返しを表すカーソルの種類）。
pub fn is_eraser(status: u32, cursor: &CursorInfo) -> bool {
    status & TPS_INVERT != 0 || cursor.invert
}

/// 文脈を開いたときに分かった、機器の筆圧・向きの軸。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Device {
    /// `DVC_NPRESSURE`。取れなかった・範囲が使えないなら None（筆圧を持たない機器）。
    pub pressure: Option<Axis>,
    /// `DVC_ORIENTATION`。取れなかったなら向きを送れない機器。
    pub orientation: OrientationAxes,
}

impl Device {
    pub const NONE: Device = Device {
        pressure: None,
        orientation: OrientationAxes {
            tilt_circle: None,
            twist_circle: None,
        },
    };
}

/// パケット 1 つを `PenSample` にする。`pos` はクライアント領域の位置（呼ぶ側が画面の位置から求める）。`received` はパケットを受け取った時刻（ミリ秒）。
pub fn sample_from_packet(
    packet: &RawPacket,
    pos: [f32; 2],
    device: &Device,
    cursor: &CursorInfo,
    received: u32,
) -> PenSample {
    let axis = device.pressure.filter(|_| cursor.pressure);
    let normalized = axis.and_then(|a| normalize_pressure(packet.pressure, &a));
    let contact = tip_down(packet.buttons) || normalized.is_some_and(|p| p > 0.0);
    let pressure = match normalized {
        Some(p) => p,
        None if contact => 1.0,
        None => 0.0,
    };
    let tilt = match device.orientation.tilt_circle {
        Some(circles) if cursor.orientation => tilt_degrees(&packet.orientation, circles),
        _ => Tilt::default(),
    };
    let rotation = device
        .orientation
        .twist_circle
        .filter(|_| cursor.orientation)
        .and_then(|c| rotation_degrees(packet.orientation.twist, c));
    PenSample {
        pos,
        pressure,
        tilt,
        rotation,
        contact,
        eraser: is_eraser(packet.status, cursor),
        barrel: side_down(packet.buttons),
        pointer_id: POINTER_ID,
        time_ms: packet_time(packet.time, received),
    }
}

// ───────── 触れている間の記録 ─────────

/// 触れている点の離し（同じ位置で触れていない・筆圧 0・サイドボタン無し）。
pub fn lift(sample: PenSample) -> PenSample {
    PenSample {
        contact: false,
        pressure: 0.0,
        barrel: false,
        ..sample
    }
}

/// 触れている最後の点の記録（ペンが離れた・ウィンドウを離れた・選びを替えたとき、ペンの押しが残らないように、離しの点を作る）。
#[derive(Clone, Copy, Debug, Default)]
pub struct Touch {
    last: Option<PenSample>,
}

impl Touch {
    /// 送った点を覚える（触れていれば最後の接触の点、触れていなければ忘れる）。
    pub fn note(&mut self, sample: &PenSample) {
        self.last = sample.contact.then_some(*sample);
    }

    /// 触れていたなら、離しの点（記録は忘れる）。
    pub fn release(&mut self) -> Option<PenSample> {
        self.last.take().map(lift)
    }

    pub fn is_touching(&self) -> bool {
        self.last.is_some()
    }

    /// 触れている最後の点（触れていなければ None）。
    pub fn touching(&self) -> Option<PenSample> {
        self.last
    }
}

// ───────── 押しの持ち主 ─────────

/// 点を出す側（ペンの押しの持ち主）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// Windows Ink（`WM_POINTER`）。
    Ink,
    WinTab,
}

impl Owner {
    pub fn name(self) -> &'static str {
        match self {
            Owner::Ink => "ink",
            Owner::WinTab => "wintab",
        }
    }
}

/// ペンの 1 本の押し（触れてから離すまで）の持ち主。WinTab が開いている間、同じペンの点が Windows Ink からも WinTab からも来るので、
/// 押しごとに持ち主を決め、離すまで替えない。もう一方の側の点はその間入れない（入れると、押しが 2 本になる・始まりが欠ける）。
///
/// - 押しの始まりの点（触れた点）が先に来た側が持ち主。Windows Ink の押し（`WM_POINTERDOWN`）が来たときは、先に WinTab のパケットを取ってから決める
///   （WinTab の触れた点が既にあれば WinTab の物。無ければ Windows Ink の物。文脈が無効のあいだ・後ろにあるウィンドウの最初の押しも、パケットが無いので Windows Ink の物）。
/// - 持ち主のいない（浮いている）間は、WinTab の点だけを入れる（Windows Ink の浮いた点は入れない）。
/// - 離し（触れていない点）で持ち主を手放す。離しが来ないまま止まる場合（文脈が閉じた・覆われた・ウィンドウが後ろへ行った・ペンが文脈から出た）は、呼ぶ側が `reset` する。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PressOwner {
    owner: Option<Owner>,
}

impl PressOwner {
    pub fn current(&self) -> Option<Owner> {
        self.owner
    }

    /// 押しが無いことにする。
    pub fn reset(&mut self) {
        self.owner = None;
    }

    /// WinTab の点 1 つを入れてよいか（触れた点で、持ち主がいなければ WinTab が持ち主になる。離しで手放す）。
    pub fn admit_tab(&mut self, contact: bool) -> bool {
        match self.owner {
            Some(Owner::Ink) => false,
            Some(Owner::WinTab) => {
                if !contact {
                    self.owner = None;
                }
                true
            }
            None => {
                if contact {
                    self.owner = Some(Owner::WinTab);
                }
                true
            }
        }
    }

    /// Windows Ink のペンの押し（`WM_POINTERDOWN`）。WinTab のパケットを先に取ってから呼ぶ。持ち主を返す。
    pub fn ink_down(&mut self) -> Owner {
        match self.owner {
            Some(Owner::WinTab) => Owner::WinTab,
            _ => {
                self.owner = Some(Owner::Ink);
                Owner::Ink
            }
        }
    }

    /// Windows Ink の点 1 つを入れてよいか（WinTab が開いている間。持ち主が Windows Ink の押しの点だけ入れる。持ち主がいないとき、触れた点は押しの始まりとして入れる）。
    pub fn admit_ink(&mut self, contact: bool) -> bool {
        match self.owner {
            Some(Owner::WinTab) => false,
            Some(Owner::Ink) => {
                if !contact {
                    self.owner = None;
                }
                true
            }
            None => {
                if contact {
                    self.owner = Some(Owner::Ink);
                }
                contact
            }
        }
    }

    /// Windows Ink の押しが終わった（`WM_POINTERUP`）。
    pub fn ink_up(&mut self) {
        if self.owner == Some(Owner::Ink) {
            self.owner = None;
        }
    }
}

/// Windows Ink のペンのメッセージの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InkMessage {
    Down,
    Update,
    Up,
}

/// WinTab の点（古い順）のうち、持ち主が許す物だけを返す。
pub fn route_tab(owner: &mut PressOwner, samples: Vec<PenSample>) -> Vec<PenSample> {
    samples
        .into_iter()
        .filter(|s| owner.admit_tab(s.contact))
        .collect()
}

/// Windows Ink のペンの点（古い順）のうち、持ち主が許す物だけを返す。押しの始まり（`Down`）では先に持ち主を決める。
pub fn route_ink(
    owner: &mut PressOwner,
    message: InkMessage,
    samples: Vec<PenSample>,
) -> Vec<PenSample> {
    if message == InkMessage::Down {
        owner.ink_down();
    }
    let kept = samples
        .into_iter()
        .filter(|s| owner.admit_ink(s.contact))
        .collect();
    if message == InkMessage::Up {
        owner.ink_up();
    }
    kept
}

/// `WT_CTXOVERLAP` の状態が、文脈が最前面（パケットが来る）か。
pub fn overlap_on_top(status: isize) -> bool {
    (status as usize as u32) & CXS_ONTOP != 0
}

// ───────── 使えない理由 ─────────

/// WinTab が使えなかった理由（設定で WinTab を選んだのに Windows Ink へ戻した理由）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable {
    /// `Wintab32.dll` が無い（ドライバーが入っていない）。
    NoLibrary,
    /// ドライバーがあるが、WinTab の問い合わせに応えない。
    NoDriver,
    /// タブレットが繋がっていない。
    NoTablet,
    /// 文脈を開けなかった。
    NoContext,
}

impl Unavailable {
    /// 知らせの文（理由と、Windows Ink を使うこと。1 文）。
    pub fn text(self, lang: Lang) -> &'static str {
        match self {
            Unavailable::NoLibrary => lang.t("pen-using-windows-ink-because-no"),
            Unavailable::NoDriver => lang.t("pen-using-windows-ink-because-the"),
            Unavailable::NoTablet => lang.t("pen-using-windows-ink-because-no-2"),
            Unavailable::NoContext => lang.t("pen-using-windows-ink-because-wintab"),
        }
    }
}

// ───────── 調べるための記録（`PIGMENTRA_PEN_LOG`） ─────────

/// 受けたパケットの生の値の 1 行。
pub fn log_packet(p: &RawPacket) -> String {
    format!(
        "pkt time={} cursor={} status=0x{:x} buttons=0x{:x} x={} y={} pressure={} azimuth={} altitude={} twist={}",
        p.time,
        p.cursor,
        p.status,
        p.buttons,
        p.x,
        p.y,
        p.pressure,
        p.orientation.azimuth,
        p.orientation.altitude,
        p.orientation.twist,
    )
}

/// 直した `PenSample` の 1 行。`screen` は写した画面の位置、`source` は写し先の出どころ（カーソルのとき "cursor"）。
pub fn log_sample(s: &PenSample, screen: Option<[f64; 2]>, source: &str) -> String {
    let screen = screen.map_or_else(
        || "none".to_string(),
        |p| format!("({:.3},{:.3})", p[0], p[1]),
    );
    let rotation = s
        .rotation
        .map_or_else(|| "none".to_string(), |r| format!("{r:.1}"));
    format!(
        "smp screen={screen} map={source} pos=({:.3},{:.3}) pressure={:.4} tilt=({:.1},{:.1}) rotation={rotation} contact={} eraser={} barrel={} time={}",
        s.pos[0],
        s.pos[1],
        s.pressure,
        s.tilt.x,
        s.tilt.y,
        s.contact,
        s.eraser,
        s.barrel,
        s.time_ms,
    )
}

/// 押しの始まりのメッセージを受けたときの 1 行（行の頭は `down`。`press` と書くと、画面の文字の検査が操作の指示と読む。持ち主と、その前に取った WinTab の点の数・触れた点があったか）。
pub fn log_press(owner: Option<Owner>, message: &str, pumped: usize, contact: bool) -> String {
    format!(
        "down owner={} msg={message} pumped={pumped} contact={contact}",
        owner.map_or("none", Owner::name)
    )
}

/// 出どころの名前。
pub fn map_name(kind: Option<MapKind>) -> String {
    match kind {
        Some(MapKind::Driver) => "driver".to_string(),
        Some(MapKind::Monitor(i)) => format!("monitor{i}"),
        Some(MapKind::Desktop) => "desktop".to_string(),
        None => "cursor".to_string(),
    }
}

