//! マウスのイベントとペンの点を、ビューに渡す前に 1 つの形（`PointerSample`）にする。フレームの入力は `Stream` が、ペンの点を先に、
//! egui のイベントを後に、来た順で 1 本に並べる（マウスの点の時刻は `MouseClock`。描く点になりうるイベントごとに 1 つ進める）。
//! ペンの押しの間（`pen_frame`）は、同じ押しが egui のポインタの押しとしても届くので、マウスの点に印を付ける（ビューはその押しを使わない）。
//! 値は、ペンが OS の点（筆圧は調整済み）・時刻 `time_ms / 1000`、マウスが Touch の力（無ければ 1）・時刻 `MouseClock`。

use egui::{Event, Pos2};

use super::Press;
use crate::engine::Tilt;
use crate::gesture::MouseClock;
use crate::pen::PenSample;
use crate::state::key::{Modifiers, PointerButton};
use crate::state::StrokeSource;

/// 点の段階。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// 押した（マウスのボタン・ペンの最初の接触）。
    Press,
    /// 動いた（ペンは押している間。マウスはボタンによらない）。
    Move,
    /// 離した。`lost` は OS に押しを奪われて補った離し（本物の離しではない。`AppState::pen_release_lost`）。
    Release { lost: bool },
    /// 押しに使わない点（浮いているペン、ほかのペンが押している間のペン）。`contact` は紙に触れているか。
    Idle { contact: bool },
}

impl Phase {
    /// 紙に触れている点か（ペン）。
    pub fn contact(self) -> bool {
        matches!(
            self,
            Phase::Press | Phase::Move | Phase::Idle { contact: true }
        )
    }
}

/// ビューに渡す 1 つの点（マウスもペンも）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerSample {
    pub source: StrokeSource,
    pub phase: Phase,
    /// egui の点（論理の座標）。
    pub pos: Pos2,
    /// 押し・離しのボタン（ペンはサイドボタンで右ボタン、ペン先で左ボタン。マウスの動きは左ボタン）。
    pub button: PointerButton,
    /// マウスの押し・離しはイベントの修飾、マウスの動きとペンはフレームの修飾。
    pub modifiers: Modifiers,
    /// 0〜1。ペンは調整済みの筆圧、マウスは Touch の力（無ければ 1）。
    pub pressure: f32,
    pub tilt: Tilt,
    /// ペンの軸まわりの回転（度。送れないペン・マウスは None）。
    pub rotation: Option<f32>,
    /// ペンの消しゴムの端。
    pub eraser: bool,
    /// 秒。
    pub time: f64,
    /// マウスの点が、ペンの押しの間に来た（同じ押しの egui のポインタの代わりの入力）。
    pub pen_frame: bool,
}

impl PointerSample {
    /// ペンの点（`press` はこのビューの今のペンの押し、`lost` はこの点が補った離しか）。
    pub fn pen(
        s: &PenSample,
        pixels_per_point: f32,
        press: Option<Press>,
        lost: bool,
        modifiers: Modifiers,
    ) -> PointerSample {
        let source = StrokeSource::Pen(s.pointer_id);
        let phase = match press {
            Some(press) if press.source == source => {
                if s.contact {
                    Phase::Move
                } else {
                    Phase::Release { lost }
                }
            }
            None if s.contact => Phase::Press,
            // ほかのペン（別の ID）が押している間・浮いているだけ
            _ => Phase::Idle { contact: s.contact },
        };
        PointerSample {
            source,
            phase,
            pos: s.pos_points(pixels_per_point),
            button: if s.barrel {
                PointerButton::Secondary
            } else {
                PointerButton::Primary
            },
            modifiers,
            pressure: s.pressure,
            tilt: s.tilt,
            rotation: s.rotation,
            eraser: s.eraser,
            time: s.time_ms as f64 / 1000.0,
            pen_frame: true,
        }
    }

    /// マウスの押し・離し・動き（ほかのイベントは None）。`pressure` は Touch の力（無ければ 1）、`frame_modifiers` は動きに添える修飾。
    pub fn mouse(
        event: &Event,
        time: f64,
        pressure: f32,
        frame_modifiers: Modifiers,
        pen_frame: bool,
    ) -> Option<PointerSample> {
        let (phase, pos, button, modifiers) = match event {
            Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            } => (
                if *pressed {
                    Phase::Press
                } else {
                    Phase::Release { lost: false }
                },
                *pos,
                PointerButton::from(*button),
                Modifiers::from(*modifiers),
            ),
            Event::PointerMoved(pos) => {
                (Phase::Move, *pos, PointerButton::Primary, frame_modifiers)
            }
            _ => return None,
        };
        Some(PointerSample {
            source: StrokeSource::Mouse,
            phase,
            pos,
            button,
            modifiers,
            pressure,
            tilt: Tilt::default(),
            rotation: None,
            eraser: false,
            time,
            pen_frame,
        })
    }
}

/// フレームの入力の 1 つ。
#[derive(Clone, Copy, Debug)]
pub enum Item<'a> {
    /// ペンの点（`PointerSample::pen` で、受ける時のペンの押しから段階を決める）。
    Pen(&'a PenSample),
    /// egui のイベント（`time` は、描く点になりうるイベントならその点の時刻、ほかはフレームの時刻）。マウスの点は `PointerSample::mouse`。
    Event { event: &'a Event, time: f64 },
}

/// フレームの入力の並び: ペンの点が先、egui のイベントが後（来た順）。
pub struct Stream<'a> {
    pen: std::slice::Iter<'a, PenSample>,
    events: std::slice::Iter<'a, Event>,
    clock: MouseClock,
    now: f64,
    /// このフレームはペンの押しの間（ペンの押しが続いている・ペンの点が触れている）。
    pub pen_frame: bool,
}

impl<'a> Stream<'a> {
    /// `pen_pressed` はこのビューにペンの押しが続いているか、`now`・`frame_dt` はフレームの時刻と前のフレームからの時間。
    pub fn new(
        pen: &'a [PenSample],
        events: &'a [Event],
        pen_pressed: bool,
        now: f64,
        frame_dt: f64,
    ) -> Stream<'a> {
        Stream {
            pen: pen.iter(),
            events: events.iter(),
            clock: MouseClock::new(
                now,
                frame_dt,
                events
                    .iter()
                    .filter(|e| crate::gesture::is_mouse_sample_event(e))
                    .count(),
            ),
            now,
            pen_frame: pen_pressed || pen.iter().any(|s| s.contact),
        }
    }
}

impl<'a> Iterator for Stream<'a> {
    type Item = Item<'a>;

    fn next(&mut self) -> Option<Item<'a>> {
        if let Some(s) = self.pen.next() {
            return Some(Item::Pen(s));
        }
        let event = self.events.next()?;
        // 描く点になりうるイベントごとに 1 つずつ進める（描かなくても進める。数えたときと同じ数になる）
        let time = if crate::gesture::is_mouse_sample_event(event) {
            self.clock.next_time()
        } else {
            self.now
        };
        Some(Item::Event { event, time })
    }
}

