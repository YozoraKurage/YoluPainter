//! 小さな知らせ（トースト）。直前の操作の結果と理由（`AppState::message`）は、状態の帯の左の端に 1 行で、ここで短く出して消える。
//!
//! - `message` を書く操作（`AppState::apply`・1 フレーム）の終わりに、`message` が書かれていれば、前と同じ文でも新しい知らせとして出す
//!   （「保存しました。」を続けて押せば、そのたびに出る）。操作の外で直接書かれた文は、次のフレームの始めに、前に見た文と違えば出す。
//! - 出し方は知らせの種類（`notice::Kind`。文の中身では決めない）で決める: 済んだ知らせは数秒、断り・注意・失敗はそれより長く。
//!   押せば（どの知らせも）すぐ消える。ポインタを乗せているあいだは消えない（読む間）。最後の 0.4 秒でうすくなる。
//!   知らせを通さずに直に書かれた文（種類が無い）は、済んだ知らせと同じ出し方。
//! - 文の中身は今のまま（`message` は `notice` の `notify` が書く。試験は `message` と `shell::status_text` を読む。操作の外でも最後の文は読める）。
//! - 文を空にして（操作の中は `AppState::clear_message`）から同じ文が来たときも、新しい知らせとして出す。

use egui::{pos2, vec2, Color32, Order, Rect, Sense};

use crate::notice::Kind;
use crate::state::AppState;
use crate::ui::theme as t;
use crate::ui::widgets as w;

/// 済んだ知らせを出している秒数。
pub const INFO_SECONDS: f64 = 4.0;
/// 断り・注意・失敗を出している秒数。
pub const LONG_SECONDS: f64 = 12.0;
/// ポインタを乗せ続けたとき、初めて出てから出し続けてよい長さの上限（普通の出し方の何倍まで。済んだ知らせ 12 秒・ほか 36 秒）。
pub const HOLD_LIMIT: f64 = 3.0;
/// 消える前にうすくなる秒数。
pub const FADE_SECONDS: f64 = 0.4;

/// 今出している知らせ。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Toast {
    /// 出している文（消えていても、最後の文）。
    text: String,
    /// 最後に見た `message`（操作の外で直接書かれた文が新しいかを見る。空になれば空）。
    observed: String,
    /// 新しく出す文と種類（次の `update` で出し始める）。
    pending: Option<(String, Kind)>,
    /// 出し始めた時刻（egui の時刻。ポインタを乗せているあいだは延びる）。
    since: f64,
    /// この文が初めて出た時刻（乗せ続けても、ここから `HOLD_LIMIT` 倍までしか出さない）。
    first: f64,
    /// 押されて消した。
    dismissed: bool,
    /// 出している文の種類。
    kind: Kind,
    /// `message` を書く操作が入れ子になっている深さ（`begin` から `end` まで）。
    depth: u32,
    /// いちばん外の操作の中で、`message` を明示して空にした（空のまま終わっても、前の文を戻さない）。
    cleared: bool,
    /// いちばん外の操作の中で、すでに知らせとして出した文（内側の操作の終わりで出した文を、外側の終わりで重ねて出さない）。
    noted: Option<String>,
}

impl Toast {
    /// `message` を書く操作の終わりに呼ぶ: 書かれた文を、前と同じ文でも新しい知らせとして出す（次の `update` から）。
    pub fn write(&mut self, message: &str, kind: Kind) {
        self.observed = message.to_owned();
        self.pending = (!message.is_empty()).then(|| (message.to_owned(), kind));
        if message.is_empty() {
            // 文が空になれば、出している知らせも消える（空の message に知らせは無い）
            self.text.clear();
        }
    }

    /// 操作の外で直接書かれた `message` を見る（フレームの始め）。前に見た文と違えば新しい知らせ。空になっていれば、出している知らせも
    /// 出す前の知らせも取り下げる（次に来る文は、前と同じでも新しい知らせ）。
    pub fn observe(&mut self, message: &str, kind: Kind) {
        if self.observed != message {
            self.write(message, kind);
        }
    }

    /// `message` を書く操作（`AppState::apply`・1 フレーム）の入口: 前の文を預かって `message` を空にする。出口（`end`）で、
    /// 操作が文を書いたかを、前と同じ文でも見分けられる。操作の外で直接書かれていた文は、ここで見る。
    pub fn begin(&mut self, message: &mut String, kind: Kind) -> String {
        if self.depth == 0 {
            self.observe(message, kind);
            self.noted = None;
            self.cleared = false;
        }
        self.depth += 1;
        std::mem::take(message)
    }

    /// `begin` の出口。文が書かれていれば新しい知らせとして出し（文はそのまま残す）、書かれていなければ預かった前の文を戻す
    /// （操作の外から最後の文はいつでも読める）。
    pub fn end(&mut self, message: &mut String, prior: String, kind: Kind) {
        self.depth = self.depth.saturating_sub(1);
        if !message.is_empty() {
            self.flush(message, kind);
        } else if !self.cleared {
            *message = prior;
        }
    }

    /// 操作の中で `message` を明示して空にする（出す前の知らせも取り下げる。空のまま操作が終わっても、前の文を戻さない）。
    pub fn clear(&mut self, message: &mut String) {
        message.clear();
        self.cleared = true;
        self.write("", Kind::Info);
    }

    /// 操作の途中で、ここまでに書かれた `message`（`begin` のあとに書かれた分だけ）を知らせにする。同じ操作の中で出した文は重ねて出さない。
    pub fn flush(&mut self, message: &str, kind: Kind) {
        if !message.is_empty() && self.noted.as_deref() != Some(message) {
            self.write(message, kind);
            self.noted = Some(message.to_owned());
        }
    }

    /// 出し始めるのを待っている文があるか。
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// 毎フレーム、時刻 `now` に呼ぶ。新しく出す文があれば、そこから出し始める。
    pub fn update(&mut self, now: f64) {
        if let Some((text, kind)) = self.pending.take() {
            self.kind = kind;
            self.text = text;
            self.since = now;
            self.first = now;
            self.dismissed = false;
        }
    }

    /// 出している文字（消えていても、最後の文）。
    pub fn text(&self) -> &str {
        &self.text
    }

    /// 出している文の種類。
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// この文を出している秒数。
    pub fn lifetime(&self) -> f64 {
        if self.kind == Kind::Info {
            INFO_SECONDS
        } else {
            LONG_SECONDS
        }
    }

    /// 時刻 `now` に出ているか。
    pub fn is_visible(&self, now: f64) -> bool {
        !self.dismissed && !self.text.is_empty() && now - self.since < self.lifetime()
    }

    /// 消えるまでの残り（秒。出ていなければ 0）。
    pub fn remaining(&self, now: f64) -> f64 {
        if self.is_visible(now) {
            (self.since + self.lifetime() - now).max(0.0)
        } else {
            0.0
        }
    }

    /// 押されて消す。
    pub fn dismiss(&mut self) {
        self.dismissed = true;
    }

    /// ポインタが乗っているあいだは、出し始めを今に延ばす（読んでいるあいだに消えない）。ただし、出している長さが初めて出てから
    /// `HOLD_LIMIT` 倍に収まるあいだだけ（ポインタを置きっぱなしでも、いつかは消える）。
    pub fn hold(&mut self, now: f64) {
        if self.is_visible(now) && now - self.first < self.lifetime() * (HOLD_LIMIT - 1.0) {
            self.since = now;
        }
    }

    /// 濃さ（最後の `FADE_SECONDS` でうすくなる）。
    pub fn opacity(&self, now: f64) -> f32 {
        (self.remaining(now) / FADE_SECONDS).clamp(0.0, 1.0) as f32
    }
}

/// 知らせの文字の左の余白（帯の左の端から、種類の色の印を引いた後）。
const TEXT_INSET: f32 = 12.0;
/// 種類の色の印の幅。
const MARK_WIDTH: f32 = 3.0;

/// 知らせの置き場（状態の帯の左の端から、右の項目の手前 `free_right` まで。`free_right` は `shell::status_free_right`）。
pub fn strip_rect(ctx: &egui::Context, free_right: f32) -> Rect {
    let screen = ctx.content_rect();
    let bar = Rect::from_min_max(
        pos2(screen.left(), screen.bottom() - t::STATUS_BAR_HEIGHT),
        screen.max,
    );
    Rect::from_min_max(bar.min, pos2(free_right.max(bar.left()), bar.bottom()))
}

/// 知らせを描く（毎フレーム。状態の帯の左の端から 1 行。右の項目に重ならない幅で切り、切ったときは全文をツールチップに出す）。消える時刻に描き直しを頼む。
pub fn show(ctx: &egui::Context, app: &mut AppState, free_right: f32) {
    let now = ctx.input(|i| i.time);
    // フレームの中で、ここまでに書かれた文（`apply` の外の書き込みも）をすぐ出す
    app.flush_message();
    app.outbox.toast.update(now);
    if !app.outbox.toast.is_visible(now) {
        return;
    }
    // 1 行で出す（文の中の改行は空白にする）
    let text = app.outbox.toast.text().replace(['\r', '\n'], " ");
    let kind = app.outbox.toast.kind();
    let opacity = app.outbox.toast.opacity(now);
    let strip = strip_rect(ctx, free_right);
    if strip.width() < TEXT_INSET + 8.0 {
        return;
    }
    let mut dismissed = false;
    let mut hovered = false;
    egui::Area::new(egui::Id::new("pigmentra.toast"))
        .order(Order::Foreground)
        .fixed_pos(strip.min)
        .constrain(false)
        .interactable(true)
        .show(ctx, |ui| {
            let fade = |c: Color32| c.gamma_multiply(opacity);
            let (rect, response) = ui.allocate_exact_size(strip.size(), Sense::click());
            let p = ui.painter().clone();
            // 左の印: 失敗と断りは赤、注意は黄、済んだ知らせは青
            p.rect_filled(
                Rect::from_min_size(
                    rect.min + vec2(0.0, 4.0),
                    vec2(MARK_WIDTH, rect.height() - 6.0),
                ),
                1.5,
                fade(band_color(kind)),
            );
            let at = Rect::from_min_max(pos2(rect.left() + TEXT_INSET, rect.top() + 1.0), rect.max);
            let style = t::LABEL.with_color(fade(t::TEXT));
            let shown = w::fit(&p, &text, at.width(), style);
            w::text(&p, at, &shown, style, w::Align::Left);
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &text));
            dismissed = response.clicked();
            hovered = response.hovered();
            if hovered && shown != text {
                response.on_hover_text(&text);
            }
        });
    if dismissed {
        app.outbox.toast.dismiss();
        return;
    }
    if hovered {
        app.outbox.toast.hold(now);
    }
    // 消える時刻（と、うすくなっていく間）に描き直す
    let remaining = app.outbox.toast.remaining(now);
    let wait = if remaining > FADE_SECONDS {
        remaining - FADE_SECONDS
    } else {
        1.0 / 30.0
    };
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait.max(0.0)));
}

/// トーストの左の帯の色（種類ごと。色は今ある物だけ）。
pub fn band_color(kind: Kind) -> Color32 {
    match kind {
        Kind::Info => t::ACCENT,
        Kind::Warning => t::WARNING,
        Kind::Refusal | Kind::Error => t::ERROR,
    }
}

