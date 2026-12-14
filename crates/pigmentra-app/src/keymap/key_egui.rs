//! egui の入力の型と、状態が持つキーの型（`state::key`）の間の変換。egui の事象・入力を読む所が `.into()` で使う。

use crate::state::key::{Key, Modifiers, PointerButton};

/// 状態のキーの番号（宣言の順）から egui のキー。egui の `Key::ALL` は宣言の順ではないので、宣言の番号の所に置き直す。
const EGUI_KEYS: [egui::Key; Key::ALL.len()] = {
    let mut table = [egui::Key::A; Key::ALL.len()];
    let mut i = 0;
    while i < egui::Key::ALL.len() {
        let key = egui::Key::ALL[i];
        table[key as usize] = key;
        i += 1;
    }
    table
};

const _: () = assert!(egui::Key::ALL.len() == Key::ALL.len());

impl From<egui::Key> for Key {
    fn from(key: egui::Key) -> Key {
        Key::ALL[key as usize]
    }
}

impl From<Key> for egui::Key {
    fn from(key: Key) -> egui::Key {
        EGUI_KEYS[key as usize]
    }
}

impl From<egui::Modifiers> for Modifiers {
    fn from(m: egui::Modifiers) -> Modifiers {
        Modifiers {
            alt: m.alt,
            ctrl: m.ctrl,
            shift: m.shift,
            mac_cmd: m.mac_cmd,
            command: m.command,
        }
    }
}

impl From<Modifiers> for egui::Modifiers {
    fn from(m: Modifiers) -> egui::Modifiers {
        egui::Modifiers {
            alt: m.alt,
            ctrl: m.ctrl,
            shift: m.shift,
            mac_cmd: m.mac_cmd,
            command: m.command,
        }
    }
}

impl From<egui::PointerButton> for PointerButton {
    fn from(button: egui::PointerButton) -> PointerButton {
        match button {
            egui::PointerButton::Primary => PointerButton::Primary,
            egui::PointerButton::Secondary => PointerButton::Secondary,
            egui::PointerButton::Middle => PointerButton::Middle,
            egui::PointerButton::Extra1 => PointerButton::Extra1,
            egui::PointerButton::Extra2 => PointerButton::Extra2,
        }
    }
}

impl From<PointerButton> for egui::PointerButton {
    fn from(button: PointerButton) -> egui::PointerButton {
        match button {
            PointerButton::Primary => egui::PointerButton::Primary,
            PointerButton::Secondary => egui::PointerButton::Secondary,
            PointerButton::Middle => egui::PointerButton::Middle,
            PointerButton::Extra1 => egui::PointerButton::Extra1,
            PointerButton::Extra2 => egui::PointerButton::Extra2,
        }
    }
}

