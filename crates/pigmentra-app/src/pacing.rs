//! フレームの間隔の下限（垂直同期を待たない表示のとき。設定「垂直同期」が切のとき）。
//!
//! 垂直同期を待つ表示は、画面に出す呼び出しが次の垂直同期まで止まるので、フレームの数は画面の更新の数に収まる。待たない表示
//! （`PresentMode::AutoNoVsync`。`view3d::render::surface_config`）は止まらないので、描き直しを毎フレーム頼み続ける場所（慣性・進み具合の表示など。
//! `request_repaint()` を毎フレーム呼ぶ所）や、1000 Hz のマウスの動きがあると、フレームが上限なしに回り、CPU と GPU を使い切る。
//! そこで、フレームの初め（`eframe::App::raw_input_hook`。egui のパスの前）に、前のフレームの始まりからの間が下限より短ければ、残りを眠る。
//!
//! 下限は 2 つ。入力のあるフレーム（主のウィンドウの egui の事象・ペンの待ち行列。別ウィンドウは下の注）は [`INPUT_INTERVAL`] = 1/240 秒。
//! 入力の無いフレーム（描き直しの頼みだけ）は、ウィンドウのあるモニターのリフレッシュレートの逆数（[`repaint_interval`]。60〜240 Hz に収める）で、
//! 読めないとき（Windows 以外・読めなかったとき）は [`REPAINT_INTERVAL`] = 1/120 秒。垂直同期を待っていたときの、モニターの回数だけ描き直す動きに合わせる。
//! eframe はモニターのリフレッシュレートを渡さないので、Windows だけウィンドウのあるモニターから読む（`refresh`。1 秒に 1 度まで読み直す）。
//! 止まっていたあとの最初のフレームは、前の始まりから間が空いているので眠らない。
//!
//! 別ウィンドウの egui の事象は、主のフレームの初めには見えない（別ウィンドウの入力は、主のパスの中でそのウィンドウのパスが取る）。見えるのは
//! 別ウィンドウのペンの待ち行列と、前のフレームに別ウィンドウのパスが入力を見たかの印（[`Pacing::note_detached_input`]）で、別ウィンドウだけを操作している最初の
//! 1 フレームは「入力の無いフレーム」（下限が入力の無いフレームの値）に落ちる。そのとき増える遅れは、入力の無いフレームの下限 − 1/240 秒（120 Hz なら約 4.2 ミリ秒）で、
//! 次のフレームからは印で 1/240 秒になる。
//!
//! 眠る長さは純粋な関数 [`sleep_for`] で決める。待つ形のときは眠らない。

#[cfg(windows)]
pub mod refresh;

use std::time::{Duration, Instant};

/// 入力のあるフレームの間隔の下限（1/240 秒）。
pub const INPUT_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 240);
/// 入力の無いフレーム（描き直しの頼みだけ）の間隔の下限のうち、モニターのリフレッシュレートが読めないときの値（1/120 秒）。
pub const REPAINT_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 120);
/// リフレッシュレートから決める、入力の無いフレームの下限の範囲（Hz）。
pub const MIN_REFRESH_HZ: f64 = 60.0;
pub const MAX_REFRESH_HZ: f64 = 240.0;
/// リフレッシュレートを読み直す間隔の下限（モニターをまたいだ・表示の設定が変わったあとに追いつく）。
pub const REFRESH_RECHECK: Duration = Duration::from_secs(1);

/// 入力の無いフレームの間隔の下限: モニターのリフレッシュレート（Hz）の逆数。60〜240 Hz に収める（60 Hz より低いモニターも、240 Hz より高いモニターも、
/// 両端の値）。読めない（`None`）・数でない・0 以下は [`REPAINT_INTERVAL`]（1/120 秒）。
pub fn repaint_interval(refresh_hz: Option<f64>) -> Duration {
    match refresh_hz {
        Some(hz) if hz.is_finite() && hz > 0.0 => {
            Duration::from_secs_f64(1.0 / hz.clamp(MIN_REFRESH_HZ, MAX_REFRESH_HZ))
        }
        _ => REPAINT_INTERVAL,
    }
}

/// 眠る長さ: 前のフレームの始まりから `since_last_start` が経っていて、このフレームの入力が `input` のとき、下限に足りない分。
/// 入力の無いフレームの下限は `repaint_interval`（`repaint_interval(モニターのリフレッシュレート)`）。
/// 待つ形（`waits_for_vsync`）・初めてのフレーム（`since_last_start` が無い）・間が下限以上のときは 0。
pub fn sleep_for(
    waits_for_vsync: bool,
    since_last_start: Option<Duration>,
    input: bool,
    repaint_interval: Duration,
) -> Duration {
    if waits_for_vsync {
        return Duration::ZERO;
    }
    let Some(since) = since_last_start else {
        return Duration::ZERO;
    };
    interval_for(input, repaint_interval).saturating_sub(since)
}

/// `DEVMODEW::dmDisplayFrequency`（Hz）をリフレッシュレートにする。0 と 1 は「モニターの既定」で周波数ではないので読めない扱い。
pub fn refresh_hz_from_display_frequency(frequency: u32) -> Option<f64> {
    (frequency > 1).then_some(f64::from(frequency))
}

/// 読めたリフレッシュレートのうち、いちばん速いもの（どれも読めなければ `None`）。
pub fn fastest(rates: impl IntoIterator<Item = Option<f64>>) -> Option<f64> {
    rates
        .into_iter()
        .flatten()
        .filter(|hz| hz.is_finite())
        .max_by(f64::total_cmp)
}

/// このフレームの間隔の下限: 入力があれば [`INPUT_INTERVAL`]、無ければ `repaint_interval`。
pub fn interval_for(input: bool, repaint_interval: Duration) -> Duration {
    if input {
        INPUT_INTERVAL
    } else {
        repaint_interval
    }
}

/// フレームの間隔の下限を守る係。
#[derive(Clone, Debug)]
pub struct Pacing {
    /// 垂直同期を待つ形か（待つ形では何もしない。試験と、設定が待つ形のとき）。
    waits_for_vsync: bool,
    /// 前のフレームの始まり（眠ったあと、egui のパスを始めた時刻）。
    last_start: Option<Instant>,
    /// 前のフレームの別ウィンドウのパスが、入力（egui の事象・ペンの点）を見た。
    detached_input: bool,
    /// 入力の無いフレームの間隔の下限（モニターのリフレッシュレートの逆数。読めなければ 1/120 秒）。
    repaint_interval: Duration,
    /// 最後にフレームの間隔として選んだ下限（待つ形では選ばない）。試験が、入力のあるフレームに 1/240 秒を選んだことを見る。
    last_interval: Option<Duration>,
    /// リフレッシュレートを最後に読んだ時刻。
    refresh_read_at: Option<Instant>,
}

impl Default for Pacing {
    /// 何もしない形（待つ形と同じ）。
    fn default() -> Self {
        Pacing::new(true)
    }
}

impl Pacing {
    pub fn new(waits_for_vsync: bool) -> Pacing {
        Pacing {
            waits_for_vsync,
            last_start: None,
            detached_input: false,
            repaint_interval: REPAINT_INTERVAL,
            last_interval: None,
            refresh_read_at: None,
        }
    }

    /// 垂直同期を待つ形か。
    pub fn waits_for_vsync(&self) -> bool {
        self.waits_for_vsync
    }

    /// 別ウィンドウのパスが入力を見た（次のフレームの初めが、入力のあるフレームとして数える）。
    pub fn note_detached_input(&mut self) {
        self.detached_input = true;
    }

    /// 別ウィンドウの入力の印を取り出して消す。
    pub fn take_detached_input(&mut self) -> bool {
        std::mem::take(&mut self.detached_input)
    }

    /// モニターのリフレッシュレート（Hz。読めなければ `None`）から、入力の無いフレームの下限を決める（[`repaint_interval`]）。
    pub fn set_refresh_rate(&mut self, refresh_hz: Option<f64>) {
        self.repaint_interval = repaint_interval(refresh_hz);
    }

    /// 入力の無いフレームの今の下限。
    pub fn repaint_interval(&self) -> Duration {
        self.repaint_interval
    }

    /// リフレッシュレートを読み直す頃か（前に読んでから [`REFRESH_RECHECK`] 経った、または一度も読んでいない）。そうなら読んだ時刻を `now` にして true を返す。
    pub fn refresh_due(&mut self, now: Instant) -> bool {
        let due = self
            .refresh_read_at
            .is_none_or(|at| now.saturating_duration_since(at) >= REFRESH_RECHECK);
        if due {
            self.refresh_read_at = Some(now);
        }
        due
    }

    /// 最後にフレームの間隔として選んだ下限（待つ形・まだフレームが無いときは `None`）。
    pub fn last_interval(&self) -> Option<Duration> {
        self.last_interval
    }

    /// 時刻 `now` で、入力が `input` のフレームを始めるとき、眠る長さ。
    pub fn plan(&self, now: Instant, input: bool) -> Duration {
        let since = self.last_start.map(|t| now.saturating_duration_since(t));
        sleep_for(self.waits_for_vsync, since, input, self.repaint_interval)
    }

    /// フレームの始まりを覚える（眠ったあとの時刻）。
    pub fn started(&mut self, at: Instant) {
        self.last_start = Some(at);
    }

    /// 下限に足りない分を眠り、フレームの始まりを覚える。実際に眠った長さを返す（眠らなかったときは 0）。
    pub fn wait(&mut self, input: bool) -> Duration {
        let before = Instant::now();
        if !self.waits_for_vsync {
            self.last_interval = Some(interval_for(input, self.repaint_interval));
        }
        let sleep = self.plan(before, input);
        if sleep.is_zero() {
            self.started(before);
            return Duration::ZERO;
        }
        std::thread::sleep(sleep);
        let after = Instant::now();
        self.started(after);
        after.saturating_duration_since(before)
    }
}

