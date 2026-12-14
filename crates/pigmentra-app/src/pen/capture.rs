//! ペンの押しを OS が奪う場面と、ペンでウィンドウを動かす掴み（OS に依らない決め方。Windows のメッセージの受け方は `win_ink`）。
//!
//! Windows Ink では、触れているペンのポインタはウィンドウに暗黙に捕まえられていて、離しの `WM_POINTERUP` も同じウィンドウへ届く。ところが OS が移動・大きさ変更の輪へ入る、
//! ほかのウィンドウが捕まえるなどでポインタを失うと、`WM_POINTERCAPTURECHANGED` だけが届いて、以後そのポインタの知らせは来ない（`WM_POINTERUP` と対にならない）。
//! 離しが来ないと、受け口の「触れている」記録・押しの持ち主・ビューのペンの押しの控え（`input::Press`）・egui のポインタの押しが全部残り、次の押しを受けなくなる。
//! ここでは、そのような合図（`Loss`）を受けたときに、触れていた押しを離したことにする決め方（`seize`）を持つ。
//!
//! 帯をペンや指で引いてウィンドウを動かすときは、OS の移動の輪（`ViewportCommand::StartDrag`）に渡さず、アプリがウィンドウの位置を追わせる（`PenWindowMove`）。
//! winit の `drag_window` は、始めたときに「動かしている最中」の印を立て、`WM_EXITSIZEMOVE` でだけ戻す（印が立っている間は、次の `drag_window` が何もしない）。
//! 輪はマウスのボタンの押しで始めるもので、ペンや指の押しで始めても `WM_EXITSIZEMOVE` が来る保証が無いので、ペンや指の押しでは輪に頼らない。
//! マウスの引きで輪に渡したあと、輪が始まらないときの印は、見張り（`DragWatch`）が一定の時間のあとに戻す。
//! ペンの位置から目標の位置を決めるのは純関数にして試験できる。

use std::time::{Duration, Instant};

use super::wintab::{PressOwner, Touch};
use super::PenSample;

/// 押しを奪われた合図。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loss {
    /// `WM_POINTERCAPTURECHANGED`: そのポインタ（番号）の捕まえを失った。`kept` はこのウィンドウが捕まえ直した（`lParam` が自分）。
    Pointer { id: u32, kept: bool },
    /// `WM_CAPTURECHANGED`: マウスの捕まえが替わった。`elsewhere` はほかのウィンドウが捕まえた（捕まえを手放しただけ（普通のマウスの離し）・自分が捕まえ直したときは false）。
    Mouse { elsewhere: bool },
    /// `WM_EXITSIZEMOVE`: 移動・大きさ変更の輪が終わった（輪の中では、ペンの離しがこのウィンドウに届かないことがある）。
    ExitMove,
}

impl Loss {
    /// 記録に出す名前（メッセージの名前）。
    pub fn message(self) -> &'static str {
        match self {
            Loss::Pointer { .. } => "WM_POINTERCAPTURECHANGED",
            Loss::Mouse { .. } => "WM_CAPTURECHANGED",
            Loss::ExitMove => "WM_EXITSIZEMOVE",
        }
    }

    /// 触れているペンの点 `touching` の押しを、この合図が奪ったか。別のポインタの捕まえの変更・自分が捕まえ直した合図・普通のマウスの離しは奪わない。
    pub fn takes(self, touching: &PenSample) -> bool {
        self.takes_pointer(touching.pointer_id)
    }

    /// ポインタの番号 `pointer` のペンの押しを、この合図が奪ったか。
    pub fn takes_pointer(self, pointer: u32) -> bool {
        match self {
            Loss::Pointer { id, kept } => !kept && id == pointer,
            Loss::Mouse { elsewhere } => elsewhere,
            Loss::ExitMove => true,
        }
    }
}

/// Windows Ink のペンが触れていて、`loss` がその押しを奪ったなら、離しの点（その位置で触れていない点。記録は忘れる）を返し、押しの持ち主が Windows Ink なら手放す。
/// 奪われていない（触れていない・別のポインタ・捕まえ直した）なら何も変えない。WinTab の押しは、ドライバーのパケットがウィンドウのメッセージと別に来るので対象にしない
/// （`touch` は Windows Ink の点だけを覚えているので、WinTab の押しの間は触れていない）。
pub fn seize(touch: &mut Touch, owner: &mut PressOwner, loss: Loss) -> Option<PenSample> {
    let touching = touch.touching()?;
    if !loss.takes(&touching) {
        return None;
    }
    owner.ink_up();
    touch.release()
}

/// 奪われた合図を受けた記録の 1 行（`PIGMENTRA_PEN_LOG`）。`touching` はそのとき触れていたペンの点、`lifted` は受け口へ離しを補ったか、`egui_up` は egui の
/// ポインタの押しの離し（`WM_LBUTTONUP`）を post したか。
pub fn log_loss(loss: Loss, touching: Option<&PenSample>, lifted: bool, egui_up: bool) -> String {
    let mut parts = vec![format!("loss msg={}", loss.message())];
    match loss {
        Loss::Pointer { id, kept } => parts.push(format!("id={id} kept={kept}")),
        Loss::Mouse { elsewhere } => parts.push(format!("elsewhere={elsewhere}")),
        Loss::ExitMove => {}
    }
    parts.push(format!(
        "touching={}",
        touching.map_or_else(
            || "none".to_string(),
            |s| format!("id={} pos=({:.1},{:.1})", s.pointer_id, s.pos[0], s.pos[1]),
        )
    ));
    parts.push(format!("lifted={lifted} egui-up={egui_up}"));
    parts.join(" ")
}

// ───────── 奪って補った番号 ─────────

/// 奪って離しを補ったポインタの番号。次の `WM_POINTERDOWN`（触れた最初のメッセージ）まで、その番号の触れた点を使わない: 奪われたあとにも同じ番号の点が
/// 来続けると、補った離しのあとで押しが新しく始まり、ストロークが 2 つに割れる。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TakenIds {
    ids: Vec<u32>,
}

impl TakenIds {
    /// 奪われた番号（これ以上は覚えない。古い物から忘れる）。
    const MAX: usize = 8;

    /// 番号 `id` の押しを奪って、離しを補った。
    pub fn take(&mut self, id: u32) {
        if self.ids.contains(&id) {
            return;
        }
        if self.ids.len() >= Self::MAX {
            self.ids.remove(0);
        }
        self.ids.push(id);
    }

    /// 点 `s` を受け口へ入れてよいか。`down` は触れた最初のメッセージ（新しい押し）。奪われた番号の、`down` でない触れた点は入れない。
    /// 新しい押しと、触れていない点（離し・浮いた点）は、その番号の記録を消して入れる。
    pub fn admit(&mut self, down: bool, s: &PenSample) -> bool {
        let Some(at) = self.ids.iter().position(|&id| id == s.pointer_id) else {
            return true;
        };
        if down || !s.contact {
            self.ids.remove(at);
            return true;
        }
        false
    }
}

// ───────── 輪の見張り ─────────

/// `StartDrag` を OS の移動の輪に渡してから、`WM_ENTERSIZEMOVE` が来るのを待つ時間。
pub const START_WAIT: Duration = Duration::from_secs(1);

/// OS の移動の輪に `StartDrag` を渡したあと、輪が始まったかの見張り。輪が始まらない（始める時にマウスのボタンがもう離れていたなど）と `WM_EXITSIZEMOVE` が来ず、
/// winit の「動かしている最中」の印が残って、以後の `StartDrag` が全部捨てられる。輪が生きている間（`WM_ENTERSIZEMOVE` から `WM_EXITSIZEMOVE` まで）は何も言わないので、
/// 見張りが `WM_EXITSIZEMOVE` を補っても、生きている輪に二重には送らない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DragWatch {
    handed: Option<Instant>,
    in_loop: bool,
}

impl DragWatch {
    /// `StartDrag` を OS に渡した。
    pub fn handed(&mut self, now: Instant) {
        self.handed = Some(now);
    }

    /// 輪が始まった（`WM_ENTERSIZEMOVE`）。
    pub fn entered(&mut self) {
        self.in_loop = true;
        self.handed = None;
    }

    /// 輪が終わった（`WM_EXITSIZEMOVE`）。
    pub fn exited(&mut self) {
        self.in_loop = false;
        self.handed = None;
    }

    /// 渡して `START_WAIT` たっても輪が始まっていないなら true（1 度だけ。見張りを戻す）。このとき呼んだ側が、自分のウィンドウへ `WM_EXITSIZEMOVE` を送る。
    pub fn stuck(&mut self, now: Instant) -> bool {
        let late = !self.in_loop
            && self
                .handed
                .and_then(|at| now.checked_duration_since(at))
                .is_some_and(|waited| waited >= START_WAIT);
        if late {
            self.handed = None;
        }
        late
    }

    /// 輪が生きているか（`WM_ENTERSIZEMOVE` を受けて、`WM_EXITSIZEMOVE` をまだ受けていない）。
    pub fn in_loop(&self) -> bool {
        self.in_loop
    }
}

// ───────── ペンでウィンドウを動かす ─────────

/// 触れているポインタ（ペン・指）の直近の点（画面の位置つき）。ウィンドウを動かし始める根拠。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LastPen {
    pub pointer: u32,
    pub contact: bool,
    /// 画面の位置（仮想スクリーンの物理の画素）。
    pub screen: [f64; 2],
}

impl LastPen {
    /// 触れていれば、掴みの出どころ（ポインタの番号と画面の位置）。古さは問わない: 帯を引き始めた押しがペン・指のものだと分かっているとき（egui の押しが Touch から来た）だけ
    /// 呼ぶので、止めたペンから更新が来なくても、最後の位置から掴む。
    pub fn source(&self) -> Option<(u32, [f64; 2])> {
        self.contact.then_some((self.pointer, self.screen))
    }
}

/// ウィンドウの大きさが `from` から `to` に変わったとき（別の拡大率の画面へまたいだ）、掴んだ点のウィンドウの左上からの差 `offset` を、幅の比で直す。
/// 差はウィンドウの中に収める（大きさが分からない・0 以下なら、そのまま）。
pub fn rescale_offset(offset: [f64; 2], from: [i32; 2], to: [i32; 2]) -> [f64; 2] {
    if from[0] <= 0 || to[0] <= 0 {
        return offset;
    }
    let ratio = f64::from(to[0]) / f64::from(from[0]);
    let inside = |value: f64, extent: i32| value.clamp(0.0, f64::from((extent - 1).max(0)));
    [
        inside(offset[0] * ratio, to[0]),
        inside(offset[1] * ratio, to[1]),
    ]
}

/// ペンで動かしているウィンドウの掴み。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowGrab {
    pointer: u32,
    /// 掴んだ点の、ウィンドウの左上からの差（物理の画素。`size` のときの値）。
    offset: [f64; 2],
    /// `offset` を決めたときのウィンドウの大きさ。
    size: [i32; 2],
}

impl WindowGrab {
    /// ペンが `pen` にあるときのウィンドウの左上。ウィンドウの大きさが変わっていたら、差を取り直す。目標は掴んだ点の差だけで決める
    /// （前の目標からの差を足さないので、丸めの誤差が溜まらない）。
    pub fn target(&mut self, pen: [f64; 2], size: [i32; 2]) -> [i32; 2] {
        // 大きさが読めない（0 以下）ときは、差を取り直さない
        if size[0] > 0 && size[1] > 0 && size != self.size {
            self.offset = rescale_offset(self.offset, self.size, size);
            self.size = size;
        }
        [
            (pen[0] - self.offset[0]).round() as i32,
            (pen[1] - self.offset[1]).round() as i32,
        ]
    }
}

/// ペンの 1 点を受けた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follow {
    /// 掴んでいない・別のペンの点。
    Idle,
    /// ウィンドウをこの左上へ動かす。
    To([i32; 2]),
    /// ペンが離れて、掴みが終わった。
    Ended,
}

/// ウィンドウごとの、ペンでウィンドウを動かす掴み（高々 1 つ）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PenWindowMove {
    grab: Option<WindowGrab>,
}

impl PenWindowMove {
    /// ペン `pointer` が画面の `pen` にあり、ウィンドウの左上が `window`・大きさが `size` のときから掴む（前の掴みは捨てる）。
    pub fn begin(&mut self, pointer: u32, pen: [f64; 2], window: [i32; 2], size: [i32; 2]) {
        self.grab = Some(WindowGrab {
            pointer,
            offset: [pen[0] - f64::from(window[0]), pen[1] - f64::from(window[1])],
            size,
        });
    }

    pub fn is_active(&self) -> bool {
        self.grab.is_some()
    }

    /// ペンの 1 点（画面の位置 `pen`、ウィンドウの今の大きさ `size`）。掴んでいるペンの接触の点ならウィンドウの目標、離しの点なら掴みを終える。
    pub fn follow(&mut self, pointer: u32, contact: bool, pen: [f64; 2], size: [i32; 2]) -> Follow {
        let Some(grab) = self.grab.as_mut() else {
            return Follow::Idle;
        };
        if grab.pointer != pointer {
            return Follow::Idle;
        }
        if contact {
            Follow::To(grab.target(pen, size))
        } else {
            self.grab = None;
            Follow::Ended
        }
    }

    /// 掴みを捨てる（ウィンドウが閉じる）。掴んでいたなら true。
    pub fn cancel(&mut self) -> bool {
        self.grab.take().is_some()
    }

    /// 押しを奪う合図 `loss` が、掴んでいるペンの押しを奪うなら、掴みを捨てる。捨てたなら true。
    pub fn lose(&mut self, loss: Loss) -> bool {
        match self.grab {
            Some(grab) if loss.takes_pointer(grab.pointer) => self.cancel(),
            _ => false,
        }
    }
}

