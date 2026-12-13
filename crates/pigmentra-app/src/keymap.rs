//! キーとマウスの割り当ての宣言の表。キーボードの割り当て（`bindings`）・マウスと修飾キーの組み合わせ（`GESTURES`）・ビューの中のキー（`CONTEXT_KEYS`）を、
//! ここだけに書く。割り当ては操作の ID（`commands`）を指し、`Action` はそこから作る。キーの処理（`shell::handle_shortcuts`・3D ビューの回す・パン・
//! ステンシルの移動など）・メニューのキーの文字・ショートカットの一覧のウィンドウ（`shortcuts`）は、この表を読む。実装の入力判定のソースを文字で読んで
//! 一覧を作る方式（ビルドスクリプト）はやめた: 表が実装の一次の資料なので、一覧と実際の入力が食い違わない（食い違いは試験が、表のすべての割り当てを実際の
//! 入力へ流して確かめる）。ツールのキーはツールの表（`tools`）の `key` から作る。キーを利用者が替える設定は、この表の上に作る（`table` の作り方を差し替える）。
//! ツールのキーの動き方（押すと切り替え・押している間だけ・短く押すと切り替え／長押しで押している間だけ）は、表の行ではなく `Keymap::tool_mode` に持ち、
//! `dispatch_fired` が押しと一緒に返す（実行と離しの見張りは `toolkeys`）。
//!
//! 修飾キーは厳密に見る（`modifiers_match`）。Ctrl・Command は egui の `Modifiers::cmd_ctrl_matches` と同じ。文字（A〜Z）・F キー・名前のキー（Tab・Space・
//! Enter・Escape・Backspace・Delete・矢印・Home・End・PageUp・PageDown・Insert）は、Shift と Alt を書いたとおりに見る（書いていない Shift・Alt を押していれば
//! 当てない）。記号のキーと数字のキーは、配列によって Shift や Alt（macOS の Option）を押して打つので、行に書いていない Shift・Alt は見ない
//! （行に書いてあれば押していなければならない）。たとえば US 配列の `+` は Shift+= で Plus として、JIS 配列の `=` は Shift+- で Equals として届き、
//! macOS のドイツ語配列の `[` は Option+5 で届く。AZERTY 配列は上の段の数字を Shift で打つ。判定の順は修飾の多いものが先、同じならキーの段
//! （`Layer`: 場面・モード・どこでも）の上が先、それも同じなら表の順。途中の操作の段の行は、その操作が読む。

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use egui::{Event, InputState};

use crate::clipboard::ClipAction;
use crate::commands;
use crate::lang::Lang;
use crate::state::key::{Key, Modifiers, PointerButton};
use crate::state::{Action, AppState, Tool};
use crate::toolkeys::ToolKeyMode;

#[doc(hidden)]
pub mod key_egui;

// ───────── キーボードの割り当て ─────────

/// 割り当てが効く条件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Always,
    /// 選択範囲があるとき。
    HasSelection,
    /// このツールを選んでいるとき。
    Tool(Tool),
    /// Windows のとき（画面から色を取る）。
    Windows,
    /// 点のグラデーションの点を編集していて、点を選んでいるとき。
    PointSelected,
}

impl When {
    pub fn holds(self, app: &AppState) -> bool {
        match self {
            When::Always => true,
            When::HasSelection => app.session.doc.selection().is_some(),
            When::Tool(tool) => app.tool == tool,
            When::Windows => cfg!(windows) && !app.is_stroking(),
            When::PointSelected => {
                crate::fillfx::points::target(app).is_some() && app.fillfx.point_selected.is_some()
            }
        }
    }
}

/// 割り当てが効く範囲（どのモードで効くか。途中の操作の間だけのキーは、その操作が読む）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Scope {
    /// どのモードでも（ファイル・編集・選択範囲・レイヤー・表示・視点）。
    Everywhere,
    /// ペイントのモードだけ（ツール・色・ブラシの大きさ・Q・Shift+Q など）。
    Paint,
    /// 編集のモードだけ。
    Edit,
    /// ポーズのモードだけ。
    Pose,
    /// ハイドのモードだけ。
    Hide,
    /// 途中の操作（3D で右を押している間の視点の移動など）の間だけ。その操作が読み（`take_fly_keys`）、`dispatch` は当てない。
    During,
}

impl Scope {
    /// 今のモードで、この範囲の行が `dispatch` で効くか。
    pub fn holds(self, app: &AppState) -> bool {
        self.holds_in(app.mode)
    }

    /// そのモードで、この範囲の行が `dispatch` で効くか。
    pub fn holds_in(self, mode: crate::mode::EditorMode) -> bool {
        use crate::mode::EditorMode;
        match self {
            Scope::Everywhere => true,
            Scope::Paint => mode == EditorMode::Paint,
            Scope::Edit => mode == EditorMode::Edit,
            Scope::Pose => mode == EditorMode::Pose,
            Scope::Hide => mode == EditorMode::Hide,
            Scope::During => false,
        }
    }

    /// モードの段の範囲か（ペイント・編集・ポーズ・ハイド）。
    pub fn is_mode(self) -> bool {
        matches!(self, Scope::Paint | Scope::Edit | Scope::Pose | Scope::Hide)
    }

    pub const ALL: [Scope; 6] = [
        Scope::Everywhere,
        Scope::Paint,
        Scope::Edit,
        Scope::Pose,
        Scope::Hide,
        Scope::During,
    ];

    /// 設定のファイル（keymap.json）の名前。
    pub fn key(self) -> &'static str {
        match self {
            Scope::Everywhere => "everywhere",
            Scope::Paint => "paint",
            Scope::Edit => "edit",
            Scope::Pose => "pose",
            Scope::Hide => "hide",
            Scope::During => "during",
        }
    }

    pub fn from_key(key: &str) -> Option<Scope> {
        Scope::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// キーの段（上の段ほど先に見る。上の段が受けた入力は、下の段へ落ちない）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    /// 1 途中の操作（右を押している間の視点の移動・開いているパイ）。その操作が先に入力を取る（`take_fly_keys`・`pie`）。
    During,
    /// 2 場面（選択範囲がある・ツール・点を選んでいる など。`When` が `Always` でない行）。
    Context,
    /// 3 モード（ペイント・編集・ポーズ）。
    Mode,
    /// 4 どこでも。
    Everywhere,
}

/// 割り当ての入力。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// キー（修飾キーは厳密に見る）。
    Key { modifiers: Modifiers, key: Key },
    /// 文字の入力（配列でキーの位置が違う文字。JIS の ^ のキー、US の Shift+6）。キーの行と区別して、入力の文字で見る。
    Text(&'static str),
}

/// 1 つのキーの割り当て。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyBinding {
    pub trigger: Trigger,
    /// 操作の ID（`commands`）。
    pub command: &'static str,
    pub scope: Scope,
    pub when: When,
}

impl KeyBinding {
    pub fn modifiers(&self) -> Modifiers {
        match self.trigger {
            Trigger::Key { modifiers, .. } => modifiers,
            Trigger::Text(_) => Modifiers::NONE,
        }
    }

    pub fn key(&self) -> Option<Key> {
        match self.trigger {
            Trigger::Key { key, .. } => Some(key),
            Trigger::Text(_) => None,
        }
    }

    /// この行のキーの段。
    pub fn layer(&self) -> Layer {
        if self.scope == Scope::During {
            Layer::During
        } else if self.when != When::Always {
            Layer::Context
        } else if self.scope.is_mode() {
            Layer::Mode
        } else {
            Layer::Everywhere
        }
    }

    /// この割り当てがキーで実行する `Action`（押しをビューが読む操作・押している間のキーは None）。利用者が作ったパイを開く行（`pie.<ID>`）は、
    /// そのパイを開く。
    pub fn action(&self) -> Option<Action> {
        if let Some(id) = pie_of(self.command) {
            return Some(Action::Pie(crate::pie::PieAction::Open(id.to_owned())));
        }
        commands::find(self.command)
            .and_then(|c| c.action)
            .map(|make| make())
    }

    #[doc(hidden)]
    pub fn scope(mut self, scope: Scope) -> Self {
        self.scope = scope;
        self
    }

    fn when(mut self, when: When) -> Self {
        self.when = when;
        self
    }

    /// ペイントのモードだけの割り当てにする。
    fn paint(self) -> Self {
        self.scope(Scope::Paint)
    }
}

/// 利用者が作ったパイを開く操作の ID（`pie.<パイの ID>`）なら、そのパイの ID。
pub fn pie_of(command: &str) -> Option<&str> {
    command.strip_prefix("pie.")
}

/// 文字を、プロセスの間ずっと使える文字にする（利用者が作ったパイの操作の ID。同じ文字は 1 度だけ確保する）。
pub fn intern(text: &str) -> &'static str {
    static SEEN: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut seen = SEEN
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(found) = seen.get(text) {
        return found;
    }
    let made: &'static str = Box::leak(text.to_owned().into_boxed_str());
    seen.insert(made);
    made
}

/// 2 つの入力が、この環境で同じ押しに当たるか（Mac 以外の Ctrl は、Command の割り当ても Control の割り当ても同じ Ctrl）。
pub fn same_input(a: &Trigger, b: &Trigger) -> bool {
    match (a, b) {
        (Trigger::Text(x), Trigger::Text(y)) => x == y,
        (
            Trigger::Key {
                modifiers: ma,
                key: ka,
            },
            Trigger::Key {
                modifiers: mb,
                key: kb,
            },
        ) => {
            let ctrl = |m: &Modifiers| {
                if cfg!(target_os = "macos") {
                    (m.command || m.mac_cmd, m.ctrl)
                } else {
                    (m.command || m.ctrl || m.mac_cmd, false)
                }
            };
            ka == kb && ctrl(ma) == ctrl(mb) && ma.alt == mb.alt && ma.shift == mb.shift
        }
        _ => false,
    }
}

#[doc(hidden)]
pub fn kb(modifiers: Modifiers, key: Key, command: &'static str) -> KeyBinding {
    KeyBinding {
        trigger: Trigger::Key { modifiers, key },
        command,
        scope: Scope::Everywhere,
        when: When::Always,
    }
}

fn kb_text(text: &'static str, command: &'static str) -> KeyBinding {
    KeyBinding {
        trigger: Trigger::Text(text),
        command,
        scope: Scope::Everywhere,
        when: When::Always,
    }
}

/// ツールのキーの文字（「B」「Shift+G」「4」。ツールの表の `key`）から、修飾とキーを読む。キーが空・読めなければ None。
pub fn parse_tool_key(text: &str) -> Option<(Modifiers, Key)> {
    let mut modifiers = Modifiers::NONE;
    let mut rest = text;
    while let Some((head, tail)) = rest.split_once('+') {
        match head {
            "Shift" => modifiers.shift = true,
            "Ctrl" => {
                modifiers.ctrl = true;
                modifiers.command = true;
            }
            "Alt" => modifiers.alt = true,
            _ => return None,
        }
        rest = tail;
    }
    Key::from_name(rest).map(|key| (modifiers, key))
}

/// 移動・変形のツールの矢印キー 1 つ（画面の向きの 1 画素。Shift で 10）。
#[derive(Clone, Copy, Debug)]
pub struct Nudge {
    pub command: &'static str,
    pub key: Key,
    pub shift: bool,
    /// 画面の向き（x は右、y は下）。
    pub direction: (f64, f64),
}

/// 移動・変形のツールの矢印キーの全部（1 画素の 4 つ、Shift で 10 画素の 4 つ）。
pub const NUDGES: [Nudge; 8] = [
    nudge("transform.nudge_left", Key::ArrowLeft, false, (-1.0, 0.0)),
    nudge("transform.nudge_right", Key::ArrowRight, false, (1.0, 0.0)),
    nudge("transform.nudge_up", Key::ArrowUp, false, (0.0, -1.0)),
    nudge("transform.nudge_down", Key::ArrowDown, false, (0.0, 1.0)),
    nudge("transform.nudge_left_10", Key::ArrowLeft, true, (-1.0, 0.0)),
    nudge(
        "transform.nudge_right_10",
        Key::ArrowRight,
        true,
        (1.0, 0.0),
    ),
    nudge("transform.nudge_up_10", Key::ArrowUp, true, (0.0, -1.0)),
    nudge("transform.nudge_down_10", Key::ArrowDown, true, (0.0, 1.0)),
];

const fn nudge(command: &'static str, key: Key, shift: bool, direction: (f64, f64)) -> Nudge {
    Nudge {
        command,
        key,
        shift,
        direction,
    }
}

/// 3D ビューで右ボタンを押している間の視点の移動キー 1 つ（`direction` はカメラの (右, 上, 前) の向き）。
#[derive(Clone, Copy, Debug)]
pub struct FlyKey {
    pub command: &'static str,
    pub key: Key,
    pub direction: [f32; 3],
}

/// 視点の移動キーの全部（W/S は前後、A/D は左右、Q/E は下上）。キーは表の行（`hold_key`）で引く。
pub const FLY_KEYS: [FlyKey; 6] = [
    fly("view3d.fly_forward", Key::W, [0.0, 0.0, 1.0]),
    fly("view3d.fly_back", Key::S, [0.0, 0.0, -1.0]),
    fly("view3d.fly_left", Key::A, [-1.0, 0.0, 0.0]),
    fly("view3d.fly_right", Key::D, [1.0, 0.0, 0.0]),
    fly("view3d.fly_down", Key::Q, [0.0, -1.0, 0.0]),
    fly("view3d.fly_up", Key::E, [0.0, 1.0, 0.0]),
];

const fn fly(command: &'static str, key: Key, direction: [f32; 3]) -> FlyKey {
    FlyKey {
        command,
        key,
        direction,
    }
}

/// 1 つのモードだけの段の行: 編集のモード（H・Alt+H で選んだ物の印を隠す・全部出す、Delete で選んだ物を削除、Q で選んだ形の取っ手を隠す・出す）と、
/// ハイドのモード（H・Alt+H で選んだ面を隠す・すべて表示、Ctrl+A・Ctrl+D で UV アイランドをすべて選ぶ・選びを外す）。
fn single_mode_bindings() -> Vec<KeyBinding> {
    let (cmd, alt, none) = (Modifiers::COMMAND, Modifiers::ALT, Modifiers::NONE);
    vec![
        kb(none, Key::H, "object.hide").scope(Scope::Edit),
        kb(alt, Key::H, "object.reveal").scope(Scope::Edit),
        kb(none, Key::Delete, "object.delete").scope(Scope::Edit),
        kb(none, Key::Q, "fill.toggle_handles").scope(Scope::Edit),
        kb(none, Key::H, "hide.hide_selected").scope(Scope::Hide),
        kb(alt, Key::H, "hide.show_all").scope(Scope::Hide),
        kb(cmd, Key::A, "hide.select_all").scope(Scope::Hide),
        kb(cmd, Key::D, "hide.deselect").scope(Scope::Hide),
    ]
}

/// 一覧に出す順の、キーボードの割り当て（クリップボードのキー・押している間のキー・ビューが読むキーも含む）。
/// 1 つの操作に行が 2 つ以上あるとき、最初の行が「主の行」（メニューのキーの文字になる）。
pub fn bindings() -> Vec<KeyBinding> {
    let cmd = Modifiers::COMMAND;
    let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    let none = Modifiers::NONE;
    let shift = Modifiers::SHIFT;
    let mut v = vec![
        // 結合は画素を変えるので、ペイントのモードだけ（メニューからはどのモードでも）
        kb(cmd_shift, Key::E, "layer.merge_visible").paint(),
        kb(cmd_shift, Key::G, "layer.ungroup"),
        kb(cmd, Key::E, "layer.merge_down").paint(),
        // Ctrl+J: 選択範囲があれば、その画素を新しいレイヤーへ（Photoshop の「コピーしたレイヤー」）。無ければレイヤーの複製
        kb(cmd, Key::J, "selection.to_new_layer").when(When::HasSelection),
        kb(cmd, Key::J, "layer.duplicate"),
        kb(cmd, Key::G, "layer.group"),
        kb(cmd_shift, Key::I, "selection.invert"),
        kb(cmd_shift, Key::Z, "edit.redo"),
        kb(cmd, Key::A, "selection.all"),
        kb(cmd, Key::D, "selection.deselect"),
        // 点のグラデーション: 選んでいる点を消す。選択範囲の消去・パスの点の削除と同じキーなので、それらより前に置く（修飾の数が同じ割り当ては
        // 表の順に判定され、先に当たったものがキーを取る。点を選んでいる間は、Delete・Backspace の相手は点）
        kb(none, Key::Delete, "fill.delete_point")
            .when(When::PointSelected)
            .paint(),
        kb(none, Key::Backspace, "fill.delete_point")
            .when(When::PointSelected)
            .paint(),
        // 選択範囲があるときだけ: 消去（Delete）。キーからの画素の変更なので、ペイントのモードだけ（メニューからはどのモードでも）
        kb(none, Key::Delete, "selection.erase")
            .when(When::HasSelection)
            .paint(),
        kb(cmd, Key::Z, "edit.undo"),
        kb(cmd, Key::Y, "edit.redo"),
        kb(cmd_shift, Key::N, "layer.new"),
        kb(cmd_shift, Key::S, "file.save_as"),
        kb(cmd, Key::S, "file.save"),
        kb(cmd, Key::O, "file.open"),
        kb(cmd, Key::N, "file.new_project"),
        kb(cmd, Key::Num1, "view.ruler_snap"),
        kb(cmd, Key::Num2, "view.special_ruler_snap"),
        kb(cmd, Key::Num4, "view.switch_special_ruler"),
        kb(cmd, Key::Num0, "view.fit"),
        kb(cmd, Key::Plus, "view.zoom_in"),
        kb(cmd, Key::Equals, "view.zoom_in"),
        kb(cmd, Key::Minus, "view.zoom_out"),
        kb(cmd, Key::Q, "app.quit"),
        kb(cmd, Key::Comma, "app.settings"),
        kb(shift, Key::R, "view.reset_rotation"),
        // モードのパイ（どのモードでも。macOS でも Command ではなく Control）
        kb(Modifiers::CTRL, Key::Tab, "mode.pie"),
        // UI を隠す・戻す（文字を打っている間・ポップアップとダイアログの間は `handle_shortcuts` が渡さない）
        kb(none, Key::Tab, "view.toggle_ui"),
    ];
    // ツールのキー（ツールの表のとおり。ツールの帯の並び）
    for tool in Tool::ALL {
        if let Some((modifiers, key)) = parse_tool_key(tool.key()) {
            v.push(kb(modifiers, key, commands::tool_command(tool)).paint());
        }
    }
    v.extend([
        kb(shift, Key::Q, "selection.quick_mask").paint(),
        // パスのツール: 選んでいる点（無ければ最後の点）を消す
        kb(none, Key::Delete, "path.delete_point")
            .when(When::Tool(Tool::Path))
            .paint(),
        kb(none, Key::Backspace, "path.delete_point")
            .when(When::Tool(Tool::Path))
            .paint(),
        // パスのツール: パスの編集を抜ける（次の点は新しいパスを始める）
        kb(none, Key::Enter, "path.finish")
            .when(When::Tool(Tool::Path))
            .paint(),
        kb(none, Key::Q, "fill.toggle_handles").paint(),
        kb(none, Key::X, "color.swap").paint(),
        kb(none, Key::D, "color.default").paint(),
        kb(none, Key::OpenBracket, "brush.smaller").paint(),
        kb(none, Key::CloseBracket, "brush.larger").paint(),
        kb(none, Key::H, "view.flip"),
        kb(none, Key::Minus, "view.rotate_left"),
        // 表示を右に回す: 主の行は文字の ^（メニューの文字）。JIS の ^ のキーと US の Shift+6 は配列でキーの位置が違うので、文字で見る
        kb_text("^", "view.rotate_right"),
        kb(none, Key::Equals, "view.rotate_right"),
    ]);
    // 画面から色を取る（Windows）
    for (command, shifted) in [
        ("color.pick_screen_hidden", true),
        ("color.pick_screen", false),
    ] {
        let modifiers = Modifiers::CTRL
            | Modifiers::ALT
            | if shifted {
                Modifiers::SHIFT
            } else {
                Modifiers::NONE
            };
        v.push(kb(modifiers, Key::I, command).when(When::Windows).paint());
    }
    // クリップボード（コピー・カット・ペースト。入力の受け方は `clipboard::keys` が持つが、割り当てはここ）。画素を変えるカット・ペーストは
    // ペイントのモードだけ（受け口は `shell::handle_shortcuts` が同じ決まりで止める）
    for (modifiers, key, action) in CLIPBOARD_KEYS {
        let row = kb(modifiers, key, clip_command(action));
        v.push(if changes_pixels(action) {
            row.paint()
        } else {
            row
        });
    }
    // 押している間だけ効くキー（Space: パン（Ctrl を加えると拡縮）、Y: ステンシルの置き場、N: ステンシルの一時解除）。
    // 押している間に見る修飾の条件は、読む側が持つ。`view.rotate_hold`（R を押しながらの 2D の回転）は、既定では割り当てない
    // （Alt + 左ドラッグと重なるので。操作は残してあり、割り当てれば読む側が受ける）
    v.extend([
        kb(none, Key::Space, "view.pan_hold"),
        kb(none, Key::Y, "stencil.transform_hold").paint(),
        kb(none, Key::N, "stencil.bypass_hold").paint(),
    ]);
    // 3D ビューで右ボタン（ペンのサイドボタン）を押している間の視点の移動（前後・左右・下上。Shift で速く。読み方は `FLY_KEYS`）。
    // キーの段 1「途中の操作」: 右を押している間だけ、ペイントのツールのキーより先に取る
    for fly in FLY_KEYS {
        v.push(kb(none, fly.key, fly.command).scope(Scope::During));
    }
    // 3D ビューで選んだセットを収める（3D の上で、修飾なし。ビューが読む）
    v.push(kb(none, Key::Period, "view3d.frame_selected"));
    // 編集・ポーズのモードの段: G/R/S・Alt+G/R/S（位置・回転・大きさを戻す）・Shift+Tab（スナップを常にする・しない）
    let alt = Modifiers::ALT;
    for scope in [Scope::Edit, Scope::Pose] {
        v.extend([
            kb(none, Key::G, "object.grab").scope(scope),
            kb(none, Key::R, "object.rotate").scope(scope),
            kb(none, Key::S, "object.scale").scope(scope),
            kb(alt, Key::G, "object.reset_position").scope(scope),
            kb(alt, Key::R, "object.reset_rotation").scope(scope),
            kb(alt, Key::S, "object.reset_scale").scope(scope),
            kb(shift, Key::Tab, "object.snap_toggle").scope(scope),
        ]);
    }
    v.extend(single_mode_bindings());
    // 移動・変形のツールの矢印キー（移動・変形のツールを選んでいるとき。ビューが読む）
    for n in NUDGES {
        let modifiers = if n.shift { shift } else { none };
        v.push(
            kb(modifiers, n.key, n.command)
                .when(When::Tool(Tool::Move))
                .paint(),
        );
    }
    v
}

/// クリップボードのキー（Shift 付きが先。Paste の押しは `ClipState::v_handled` で離しを 1 回見送る）。
pub const CLIPBOARD_KEYS: [(Modifiers, Key, ClipAction); 4] = [
    (
        Modifiers {
            alt: false,
            ctrl: false,
            shift: true,
            mac_cmd: false,
            command: true,
        },
        Key::C,
        ClipAction::CopyMerged,
    ),
    (Modifiers::COMMAND, Key::C, ClipAction::Copy),
    (Modifiers::COMMAND, Key::X, ClipAction::Cut),
    (Modifiers::COMMAND, Key::V, ClipAction::Paste),
];

/// キーからのクリップボードの操作が画素を変えるか（カット・ペースト。ペイントのモードだけで効く）。
pub fn changes_pixels(action: ClipAction) -> bool {
    matches!(action, ClipAction::Cut | ClipAction::Paste)
}

/// クリップボードの操作の ID。
#[doc(hidden)]
pub fn clip_command(action: ClipAction) -> &'static str {
    match action {
        ClipAction::CopyMerged => "clip.copy_merged",
        ClipAction::Copy => "clip.copy",
        ClipAction::Cut => "clip.cut",
        ClipAction::Paste => "clip.paste",
    }
}

/// 押している修飾キーの数。
#[doc(hidden)]
pub fn modifier_count(m: &Modifiers) -> u8 {
    u8::from(m.shift) + u8::from(m.alt) + u8::from(m.command) + u8::from(m.ctrl)
}

/// 判定の順の、キーボードの割り当て（修飾の多いものが先、同じならキーの段の上（場面・モード・どこでも）が先、それも同じなら表の順）。
/// `Action` を持たない行（押している間のキー・ビューが読むキー）とクリップボード（`clipboard::keys` が受ける）は入らない。
/// 修飾の数を段より先に見るのは、記号と数字のキーが書いていない Shift・Alt を見ないため（モードの段の `-` が、どこでもの段の Shift+- を取らない）。
fn dispatch_order_of(rows: &[KeyBinding]) -> Vec<KeyBinding> {
    let mut v: Vec<KeyBinding> = rows
        .iter()
        .filter(|b| !matches!(b.action(), None | Some(Action::Clip(_))))
        .copied()
        .collect();
    // 安定な並べ替え（修飾の数と段が同じなら表の順）
    v.sort_by_key(|b| (std::cmp::Reverse(modifier_count(&b.modifiers())), b.layer()));
    v
}

/// 今効いている割り当て: 表（一覧に出す順）と判定の順、マウスの組み合わせを 1 つにしたもの。作り直して丸ごと差し替える（`install`）ので、表と
/// 判定の順が食い違わない。
#[derive(Debug)]
pub struct Keymap {
    rows: Vec<KeyBinding>,
    order: Vec<KeyBinding>,
    gestures: Vec<Gesture>,
    /// 既定（押すと切り替え）から変えたツールのキーの動き方（操作の ID ごと）。
    tool_modes: Vec<(&'static str, ToolKeyMode)>,
}

impl Keymap {
    /// キーの表から（マウスの組み合わせは既定）。
    pub fn new(rows: Vec<KeyBinding>) -> Keymap {
        Self::with_gestures(rows, GESTURES.to_vec())
    }

    /// キーの表とマウスの組み合わせから。組み合わせは、条件の多いもの（押しながらのキー・修飾の多いもの）を先に見る（少ないものに隠れない）。
    pub fn with_gestures(rows: Vec<KeyBinding>, mut gestures: Vec<Gesture>) -> Keymap {
        let order = dispatch_order_of(&rows);
        gestures.sort_by_key(|g| {
            std::cmp::Reverse((
                g.held.is_some(),
                u8::from(g.alt) + u8::from(g.shift) + u8::from(g.ctrl),
            ))
        });
        Keymap {
            rows,
            order,
            gestures,
            tool_modes: Vec::new(),
        }
    }

    /// ツールのキーの動き方（既定から変えたもの）を入れる。
    pub fn with_tool_modes(mut self, modes: Vec<(&'static str, ToolKeyMode)>) -> Keymap {
        self.tool_modes = modes;
        self
    }

    /// ツールを選ぶ操作のキーの動き方（変えていなければ、押すと切り替え）。
    pub fn tool_mode(&self, command: &str) -> ToolKeyMode {
        self.tool_modes
            .iter()
            .find(|(id, _)| *id == command)
            .map_or(ToolKeyMode::Tap, |(_, mode)| *mode)
    }

    /// マウスの組み合わせ（判定の順。外したものは入らない）。
    pub fn gestures(&self) -> &[Gesture] {
        &self.gestures
    }

    /// 表の行（一覧に出す順。クリップボード・押している間のキー・ビューが読むキーも含む）。
    pub fn rows(&self) -> &[KeyBinding] {
        &self.rows
    }

    /// 判定の順の行（`dispatch` が見る）。
    pub fn order(&self) -> &[KeyBinding] {
        &self.order
    }

    /// この操作の行（表の順）。
    pub fn rows_of<'a>(&'a self, command: &'a str) -> impl Iterator<Item = &'a KeyBinding> {
        self.rows.iter().filter(move |b| b.command == command)
    }
}

fn slot() -> &'static RwLock<Arc<Keymap>> {
    static SLOT: OnceLock<RwLock<Arc<Keymap>>> = OnceLock::new();
    SLOT.get_or_init(|| RwLock::new(Arc::new(Keymap::new(bindings()))))
}

thread_local! {
    /// このスレッドで効かせる割り当て（アプリがフレームの初めと、ショートカットの設定を変えたときに入れる）。入れていなければ既定の表。
    /// アプリの状態ごとに持ち、プロセスで 1 つの表を書き換えないので、同じプロセスの別のアプリ（試験の並び）の割り当てに混ざらない。
    static INSTALLED: RefCell<Option<Arc<Keymap>>> = const { RefCell::new(None) };
}

/// 既定の割り当て（ツールの表とこのファイルの表から作ったもの）。
pub fn default_map() -> Arc<Keymap> {
    slot()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// 今効いている割り当て（このスレッドに入れた表。無ければ既定の表）。
pub fn current() -> Arc<Keymap> {
    INSTALLED
        .with(|m| m.borrow().clone())
        .unwrap_or_else(default_map)
}

/// このスレッドで効かせる割り当てを入れる（ショートカットの設定が作った表）。
pub fn install(map: Arc<Keymap>) {
    INSTALLED.with(|m| *m.borrow_mut() = Some(map));
}

/// 効かせる割り当てを丸ごと差し替える（このスレッドで。表と判定の順を作り直す。マウスの組み合わせは既定）。
pub fn replace(rows: Vec<KeyBinding>) {
    install(Arc::new(Keymap::new(rows)));
}

/// 修飾キーを書いたとおりに見るキーか（文字・F キー・名前のキー）。記号と数字のキーは、配列によって Shift や Option を押して打つので、見ない。
pub fn modifiers_are_exact(key: Key) -> bool {
    use Key::*;
    matches!(
        key,
        A | B
            | C
            | D
            | E
            | F
            | G
            | H
            | I
            | J
            | K
            | L
            | M
            | N
            | O
            | P
            | Q
            | R
            | S
            | T
            | U
            | V
            | W
            | X
            | Y
            | Z
            | F1
            | F2
            | F3
            | F4
            | F5
            | F6
            | F7
            | F8
            | F9
            | F10
            | F11
            | F12
            | F13
            | F14
            | F15
            | F16
            | F17
            | F18
            | F19
            | F20
            | F21
            | F22
            | F23
            | F24
            | F25
            | F26
            | F27
            | F28
            | F29
            | F30
            | F31
            | F32
            | F33
            | F34
            | F35
            | Tab
            | Space
            | Enter
            | Escape
            | Backspace
            | Delete
            | ArrowUp
            | ArrowDown
            | ArrowLeft
            | ArrowRight
            | Home
            | End
            | PageUp
            | PageDown
            | Insert
    )
}

/// 押した修飾キーが、割り当ての修飾に当たるか。Ctrl・Command は `Modifiers::cmd_ctrl_matches`（Command の割り当ては Ctrl でも Mac の Command でも当たる）。
/// `modifiers_are_exact` のキーは Shift・Alt を書いたとおり（書いていない Shift・Alt を押していれば当たらない）、記号と数字のキーは、書いた Shift・Alt が
/// 押されていれば当たる（書いていない Shift・Alt は見ない）。
pub fn modifiers_match(pressed: &Modifiers, pattern: Modifiers, key: Key) -> bool {
    if !pressed.cmd_ctrl_matches(pattern) {
        return false;
    }
    if modifiers_are_exact(key) {
        pressed.alt == pattern.alt && pressed.shift == pattern.shift
    } else {
        (!pattern.alt || pressed.alt) && (!pattern.shift || pressed.shift)
    }
}

/// このフレームにキーを押した事象があれば取り除いて true（繰り返しも含む。修飾キーは `modifiers_match`）。
pub fn consume_key(i: &mut InputState, modifiers: Modifiers, key: Key) -> bool {
    take_key(i, modifiers, key).0
}

/// このフレームのキーの押しを取り除き、（当たったか, 繰り返しでない押しがあったか）を返す。
fn take_key(i: &mut InputState, modifiers: Modifiers, key: Key) -> (bool, bool) {
    let (mut found, mut fresh) = (false, false);
    i.events.retain(|event| {
        let Event::Key {
            key: pressed_key,
            modifiers: pressed_modifiers,
            pressed: true,
            repeat,
            ..
        } = event
        else {
            return true;
        };
        let (pressed_key, pressed_modifiers) =
            (Key::from(*pressed_key), Modifiers::from(*pressed_modifiers));
        let is_match = pressed_key == key && modifiers_match(&pressed_modifiers, modifiers, key);
        found |= is_match;
        fresh |= is_match && !*repeat;
        !is_match
    });
    (found, fresh)
}

/// 操作の割り当て（効く範囲と条件を満たすもの）のどれかを押したか（押した事象は取り除く）。ビューが押しを読む操作（3D の `.`・矢印）が使う。
pub fn consume_command(i: &mut InputState, app: &AppState, command: &str) -> bool {
    let map = current();
    let mut found = false;
    for b in map.rows_of(command) {
        if let Trigger::Key { modifiers, key } = b.trigger {
            if b.scope.holds(app) && b.when.holds(app) && consume_key(i, modifiers, key) {
                found = true;
            }
        }
    }
    found
}

/// 押している間だけ効く操作のキー（表の最初のキーの行。割り当てが無ければ None）。
pub fn hold_key(command: &str) -> Option<Key> {
    current().rows_of(command).find_map(KeyBinding::key)
}

/// 押している間だけ効く操作のキーを今押しているか。
pub fn hold_down(i: &InputState, command: &str) -> bool {
    hold_key(command).is_some_and(|key| i.key_down(key.into()))
}

/// 視点の移動キーの押し（繰り返しを含む。Shift 以外の修飾キーが無いもの。Ctrl を押した Ctrl+S などは残す）を取り除く。右ボタンを押している
/// 3D ビューの間（`flying`）は、W/A/S/D/Q/E をキーの表に渡さない（ツールの切り替え・初期設定の色・塗りつぶしの取っ手に行かない）。
/// `held` は、移動の間に押されていた移動キー: 右ボタンを先に離しても、そのキーが押されたままの間は、OS のキーの繰り返し（`repeat` の押し）が
/// 続くので、キーを離すまで取り除き続ける。離して押し直せば、今までどおり表へ届く。
pub fn take_fly_keys(i: &mut InputState, held: &mut Vec<Key>, flying: bool) {
    let keys: Vec<Key> = FLY_KEYS
        .iter()
        .filter_map(|fly| hold_key(fly.command))
        .collect();
    if flying {
        // 右ボタンを押す前から押していたキーも、移動の間は押されている
        for key in &keys {
            if i.key_down((*key).into()) && !held.contains(key) {
                held.push(*key);
            }
        }
    }
    if !flying && held.is_empty() {
        return;
    }
    i.events.retain(|event| match event {
        Event::Key {
            key,
            modifiers,
            pressed,
            ..
        } if keys.contains(&(*key).into()) => {
            let key = &Key::from(*key);
            if !*pressed {
                // 離した: 次の押しは新しい押し
                held.retain(|k| k != key);
                return true;
            }
            let plain = !modifiers.command && !modifiers.ctrl && !modifiers.alt;
            if plain && (flying || held.contains(key)) {
                if !held.contains(key) {
                    held.push(*key);
                }
                false
            } else {
                true
            }
        }
        _ => true,
    });
    held.retain(|key| i.key_down((*key).into()));
}

/// 操作のキー（表の最初のキーの行。画面の部品の決まった働きは、その定義のキー）。
pub fn key_of(command: &str) -> Option<Key> {
    hold_key(command).or_else(|| match commands::find(command)?.kind {
        commands::Kind::Fixed(key) => Some(key),
        _ => None,
    })
}

/// 操作の主の行（表で最初の行。メニューのキーの文字になる）。
pub fn primary(command: &str) -> Option<KeyBinding> {
    current().rows_of(command).next().copied()
}

/// そのモードで、この行のキーが操作を実行するか: 範囲がそのモードで効き、判定の順で先に同じキーを取る別の操作の行（場面の行は場面に
/// よるので数えない）が無い。メニュー・ツールチップに出すキーの文字を、今のモードの表から引くのに使う。
pub fn effective_in(map: &Keymap, row: &KeyBinding, mode: crate::mode::EditorMode) -> bool {
    if !row.scope.holds_in(mode) {
        return false;
    }
    for b in map.order() {
        if b == row {
            return true;
        }
        if b.trigger == row.trigger
            && b.command != row.command
            && b.when == When::Always
            && b.scope.holds_in(mode)
        {
            return false;
        }
    }
    true
}

/// キーの繰り返しの押しでも実行する操作か（パイを開く操作・切り替えなどは偽。利用者が作ったパイを開く操作も偽）。
pub fn repeats(command: &str) -> bool {
    pie_of(command).is_none() && commands::find(command).is_none_or(|c| c.repeats)
}

/// このフレームのキーの操作（効く範囲と条件を満たし、押されたもの。押した事象は取り除く）。文字を打っている・メニューを開いている間は呼ばない。
/// 同じ操作の行が 2 つ同時に当たっても（JIS 配列の ^ のキーは `Key::Equals` と文字の `^` が両方届く）、1 回だけ実行する。
pub fn dispatch(i: &mut InputState, app: &AppState) -> Vec<Action> {
    dispatch_with(&current(), i, app)
}

/// `dispatch` を、与えた割り当てで（試験が今効いている表を差し替えずに確かめる）。
pub fn dispatch_with(map: &Keymap, i: &mut InputState, app: &AppState) -> Vec<Action> {
    dispatch_fired(map, i, app)
        .into_iter()
        .map(|f| f.action)
        .collect()
}

/// キーで起きた操作 1 つ（`dispatch_fired`）。
#[derive(Clone, Debug, PartialEq)]
pub struct Fired {
    pub action: Action,
    /// 操作の ID。
    pub command: &'static str,
    /// 押したキー（文字の入力は None。離しを見られない）。
    pub key: Option<Key>,
    /// ツールを選ぶ操作のキーの動き方（ほかの操作は `Tap`）。`Tap` 以外は、繰り返しの押しを受けない。
    pub mode: ToolKeyMode,
}

/// `dispatch_with` の、押したキーと動き方も返す版（ツールのキーの「押している間だけ」が、離しを見るキーを知るのに使う）。
pub fn dispatch_fired(map: &Keymap, i: &mut InputState, app: &AppState) -> Vec<Fired> {
    let mut fired = Vec::new();
    let mut done: Vec<&'static str> = Vec::new();
    for b in map.order() {
        if !(b.scope.holds(app) && b.when.holds(app)) {
            continue;
        }
        let (hit, fresh) = match b.trigger {
            Trigger::Key { modifiers, key } => take_key(i, modifiers, key),
            // 文字の入力は取り除かない（文字を打つ部品は、キーの処理の前に止めてある）
            Trigger::Text(text) => {
                let hit = i
                    .events
                    .iter()
                    .any(|e| matches!(e, Event::Text(s) if s == text));
                (hit, hit)
            }
        };
        let mode = map.tool_mode(b.command);
        // 繰り返しの押しを受けない操作（パイを開く・押している間だけのツールのキー）は、繰り返しだけなら事象を取り除いて何もしない
        let hit = hit && (fresh || (mode == ToolKeyMode::Tap && repeats(b.command)));
        // 事象は当たった行ごとに取り除き、操作は 1 回目だけ実行する
        if hit && !done.contains(&b.command) {
            done.push(b.command);
            if let Some(action) = b.action() {
                fired.push(Fired {
                    action,
                    command: b.command,
                    key: b.key(),
                    mode,
                });
            }
        }
    }
    fired
}

// ───────── ビューの中のキー ─────────

/// ビューごとのキー（一覧の「2D ビュー」「3D ビュー」「ステンシル」の項目。押しながらマウスを使うものは `mouse`）。名前とキーは操作（`commands`）のもの。
#[derive(Clone, Copy, Debug)]
pub struct ContextKey {
    pub scope: &'static str,
    pub command: &'static str,
    pub mouse: bool,
}

impl ContextKey {
    pub fn label(&self, lang: Lang) -> &'static str {
        commands::find(self.command)
            .and_then(|c| c.static_label(lang))
            .unwrap_or("")
    }

    pub fn key(&self) -> Option<Key> {
        key_of(self.command)
    }
}

const fn context(scope: &'static str, command: &'static str, mouse: bool) -> ContextKey {
    ContextKey {
        scope,
        command,
        mouse,
    }
}

/// 一覧に出すビューのキー。押しながらの組み合わせで一覧に出るもの（3D の Space・ステンシルの Y）は、`GESTURES` の側に出る。
pub const CONTEXT_KEYS: [ContextKey; 14] = [
    context("canvas", "view.pan_hold", true),
    context("canvas", "canvas.cancel", false),
    context("canvas", "canvas.confirm", false),
    context("canvas", "canvas.remove_last_point", false),
    context("view3d", "view3d.cancel", false),
    context("view3d", "view3d.frame_selected", false),
    context("view3d", "view3d.fly_forward", false),
    context("view3d", "view3d.fly_back", false),
    context("view3d", "view3d.fly_left", false),
    context("view3d", "view3d.fly_right", false),
    context("view3d", "view3d.fly_down", false),
    context("view3d", "view3d.fly_up", false),
    context("stencil", "stencil.bypass_hold", false),
    context("stencil", "stencil.cancel", false),
];

// ───────── マウスと修飾キーの組み合わせ ─────────

/// マウスの組み合わせで決まる操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// 3D ビューの視点を回す。
    Orbit,
    Pan,
    Zoom,
    /// 2D キャンバスの表示を回す（15° 刻み。Shift で自由）。
    Rotate,
    /// 色を取る（2D は右ボタンを押す。3D は右ボタンを動かさずに離す）。
    Pick,
    /// 3D ビューの視点を回す（Alt + 右）。ドラッグした向き（右・左・下・上）へ、今の視点から 90° 隣の軸の視点（正面・背面・右・左・上・下）に切り替える。
    SnapOrbit,
    /// クローンのブラシで、クローンの元を決める（2D・3D とも Alt + 左を動かさずに離す。動かせば、2D は表示を回し、3D は何もしない）。
    CloneSource,
    SelectionAdd,
    SelectionSubtract,
    SelectionIntersect,
    MoveStencil,
    RotateStencil,
    ScaleStencil,
    /// ステンシルの回転を 15° 刻みにする（回す間の Shift）。
    SnapStencilRotation,
}

impl Operation {
    /// 全部の組み合わせ。
    pub const ALL: [Operation; 14] = [
        Self::Orbit,
        Self::Pan,
        Self::Zoom,
        Self::Rotate,
        Self::Pick,
        Self::SnapOrbit,
        Self::CloneSource,
        Self::SelectionAdd,
        Self::SelectionSubtract,
        Self::SelectionIntersect,
        Self::MoveStencil,
        Self::RotateStencil,
        Self::ScaleStencil,
        Self::SnapStencilRotation,
    ];

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Orbit => lang.t("keymap-orbit"),
            Self::Pan => lang.t("keymap-pan"),
            Self::Zoom => lang.t("keymap-zoom"),
            Self::Rotate => lang.t("keymap-rotate"),
            Self::Pick => Tool::Eyedropper.name_in(lang),
            Self::SnapOrbit => lang.t("keymap-snap-orbit"),
            Self::CloneSource => lang.t("keymap-set-clone-source"),
            Self::SelectionAdd => lang.t("keymap-add-to-selection"),
            Self::SelectionSubtract => lang.t("keymap-subtract-from-selection"),
            Self::SelectionIntersect => lang.t("keymap-intersect-with-selection"),
            Self::MoveStencil => lang.t("keymap-move-stencil"),
            Self::RotateStencil => lang.t("keymap-rotate-stencil"),
            Self::ScaleStencil => lang.t("keymap-scale-stencil"),
            Self::SnapStencilRotation => lang.t("keymap-snap-stencil-rotation-to-15"),
        }
    }
}

/// マウスの組み合わせ 1 つ。`alt`・`shift`・`ctrl` は押していなければならない修飾（ほかの修飾は気にしない。上から順に最初に当たったものが効く）、
/// `held` はあるとき押している間のキーの操作の ID（`Kind::Hold`。キーは `hold_key` で引く）。
/// 修飾は押しの始め（ボタンを押した瞬間）に持っているもので決める。始めたあとに押した修飾は、始めた操作の中の修飾（`starts: false` の行）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gesture {
    /// 一覧のまとまり（選択範囲のツールの組み合わせ方は「selection」で、一覧では 2D ビューに並ぶ）。
    pub scope: &'static str,
    pub held: Option<&'static str>,
    pub button: PointerButton,
    pub alt: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub operation: Operation,
    /// この組み合わせで操作を始める（偽なら、始めたあとの修飾の効き方で、始め方の判定には使わない）。
    pub starts: bool,
    /// 動かさずに離したときの操作（真なら、同じ組み合わせで始めた操作を、押した所から動かさずに離したときの行き先）。
    pub click: bool,
    /// 効くモード（キーの段。ペイントの組み合わせ（クローンの元・選択範囲の作り方・ステンシル）はペイントのモードだけ）。一覧と設定の画面が読み、
    /// 受け口も同じ決まりで止める（クローンの元は `clone_source::active`、選択範囲は 2D のツールの押し、ステンシルは `stencil::update_keys`）。
    pub mode: Scope,
    /// 既定の表（`GESTURES`）の番号（ショートカットの設定が、変えた組み合わせをこの番号で覚える）。
    pub index: u8,
}

impl Gesture {
    /// 今のモードで、この組み合わせが効くか。
    pub fn holds(&self, app: &AppState) -> bool {
        self.mode.holds(app)
    }
}

/// ペイントのモードだけの組み合わせにする。
const fn in_paint(mut g: Gesture) -> Gesture {
    g.mode = Scope::Paint;
    g
}

const fn gesture_of(
    scope: &'static str,
    held: Option<&'static str>,
    button: PointerButton,
    (alt, shift, ctrl): (bool, bool, bool),
    operation: Operation,
) -> Gesture {
    Gesture {
        scope,
        held,
        button,
        alt,
        shift,
        ctrl,
        operation,
        starts: true,
        click: false,
        mode: Scope::Everywhere,
        index: 0,
    }
}

/// 同じ組み合わせで始めた操作を、動かさずに離したときの操作の行。
const fn click_of(
    scope: &'static str,
    button: PointerButton,
    (alt, shift, ctrl): (bool, bool, bool),
    operation: Operation,
) -> Gesture {
    Gesture {
        scope,
        held: None,
        button,
        alt,
        shift,
        ctrl,
        operation,
        starts: false,
        click: true,
        mode: Scope::Everywhere,
        index: 0,
    }
}

use PointerButton::{Middle, Primary, Secondary};

/// マウスと修飾キーの組み合わせの全部。
pub const GESTURES: [Gesture; 20] = numbered([
    // 2D キャンバス: 中ボタンでパン、Alt + 左ドラッグで表示を回す（15° 刻み。Shift で自由。動かさずに離すとクローンの元）、右ボタンを押すとスポイト
    gesture_of(
        "canvas",
        None,
        Middle,
        (false, false, false),
        Operation::Pan,
    ),
    gesture_of(
        "canvas",
        None,
        Primary,
        (true, false, false),
        Operation::Rotate,
    ),
    in_paint(click_of(
        "canvas",
        Primary,
        (true, false, false),
        Operation::CloneSource,
    )),
    gesture_of(
        "canvas",
        None,
        Secondary,
        (false, false, false),
        Operation::Pick,
    ),
    // 選択範囲のツールの作り方: Shift で足す・Ctrl で引く・両方で重ねる
    in_paint(gesture_of(
        "selection",
        None,
        Primary,
        (false, true, true),
        Operation::SelectionIntersect,
    )),
    in_paint(gesture_of(
        "selection",
        None,
        Primary,
        (false, true, false),
        Operation::SelectionAdd,
    )),
    in_paint(gesture_of(
        "selection",
        None,
        Primary,
        (false, false, true),
        Operation::SelectionSubtract,
    )),
    // 3D ビュー: 右ボタンで回す（動かさずに離すとスポイト）・Alt + 右でスナップ回転・中ボタンでパン・Space + 左でパン（Ctrl を足すと拡縮）・
    // Alt + 左を動かさずに離すとクローンの元。表の並びのテスト（`a_gesture_is_never_hidden_by_an_earlier_one`）は、条件の少ない行を
    // 先に置くことを許さないので、Alt を足した右の行は、修飾なしの右の行の上に置く（実際の照合は、`Keymap::with_gestures` が修飾の多い行を先にする）
    // （押しの始めに Alt を持っていたときだけ当たる。右で回している途中の Alt は押しの始めの修飾ではないので、替わらない）
    gesture_of(
        "view3d",
        None,
        Secondary,
        (true, false, false),
        Operation::SnapOrbit,
    ),
    gesture_of(
        "view3d",
        None,
        Secondary,
        (false, false, false),
        Operation::Orbit,
    ),
    click_of("view3d", Secondary, (false, false, false), Operation::Pick),
    gesture_of(
        "view3d",
        None,
        Middle,
        (false, false, false),
        Operation::Pan,
    ),
    gesture_of(
        "view3d",
        Some("view.pan_hold"),
        Primary,
        (false, false, true),
        Operation::Zoom,
    ),
    gesture_of(
        "view3d",
        Some("view.pan_hold"),
        Primary,
        (false, false, false),
        Operation::Pan,
    ),
    in_paint(click_of(
        "view3d",
        Primary,
        (true, false, false),
        Operation::CloneSource,
    )),
    // ステンシル（Y を押しながら）: 左で回す・中か Ctrl + 左で動かす・右か Alt + 左で大きさ
    in_paint(gesture_of(
        "stencil",
        Some("stencil.transform_hold"),
        Middle,
        (false, false, false),
        Operation::MoveStencil,
    )),
    in_paint(gesture_of(
        "stencil",
        Some("stencil.transform_hold"),
        Primary,
        (false, false, true),
        Operation::MoveStencil,
    )),
    in_paint(gesture_of(
        "stencil",
        Some("stencil.transform_hold"),
        Secondary,
        (false, false, false),
        Operation::ScaleStencil,
    )),
    in_paint(gesture_of(
        "stencil",
        Some("stencil.transform_hold"),
        Primary,
        (true, false, false),
        Operation::ScaleStencil,
    )),
    in_paint(gesture_of(
        "stencil",
        Some("stencil.transform_hold"),
        Primary,
        (false, false, false),
        Operation::RotateStencil,
    )),
    // 回している間の Shift は 15° 刻み（`StencilState::update_drag`）。押す順は問わないので、回す組み合わせに Shift を足した形で載せる
    Gesture {
        scope: "stencil",
        held: Some("stencil.transform_hold"),
        button: Primary,
        alt: false,
        shift: true,
        ctrl: false,
        operation: Operation::SnapStencilRotation,
        starts: false,
        click: false,
        mode: Scope::Paint,
        index: 0,
    },
]);

/// 表の並びの番号を付ける。
const fn numbered<const N: usize>(mut gestures: [Gesture; N]) -> [Gesture; N] {
    let mut i = 0;
    while i < N {
        gestures[i].index = i as u8;
        i += 1;
    }
    gestures
}

/// Ctrl（Mac の Command も）か。
fn ctrl(m: &Modifiers) -> bool {
    m.ctrl || m.command
}

/// この押しに当たる操作（`held` は、その範囲の押しながらのキーを押しているか）。表の上から順に最初に当たったもの。
pub fn gesture(scope: &str, button: PointerButton, m: &Modifiers, held: bool) -> Option<Operation> {
    gesture_where(scope, button, m, held, |_| true)
}

/// `gesture` の、引く操作を `wanted` に絞ったもの（2D の視点の行は、スポイトの行の条件の多い組み合わせに隠れない）。
pub fn gesture_where(
    scope: &str,
    button: PointerButton,
    m: &Modifiers,
    held: bool,
    wanted: impl Fn(Operation) -> bool,
) -> Option<Operation> {
    current()
        .gestures()
        .iter()
        .filter(|g| g.starts && g.scope == scope && wanted(g.operation))
        .find(|g| {
            g.button == button
                && (g.held.is_none() || held)
                && (!g.alt || m.alt)
                && (!g.shift || m.shift)
                && (!g.ctrl || ctrl(m))
        })
        .map(|g| g.operation)
}

/// 始めたあとに効く修飾の行（ステンシルの回転を 15° 刻みにする Shift など）の修飾を、今押しているか（行を外していれば、修飾が無い行なら偽）。
pub fn modifier_held(scope: &str, operation: Operation, m: &Modifiers) -> bool {
    current().gestures().iter().any(|g| {
        g.scope == scope
            && g.operation == operation
            && !g.starts
            && !g.click
            && (g.alt || g.shift || g.ctrl)
            && (!g.alt || m.alt)
            && (!g.shift || m.shift)
            && (!g.ctrl || ctrl(m))
    })
}

/// この押しが始める操作を、修飾も押しながらのキーも書いたとおりに（書いていない Shift・Alt・Ctrl・押しながらのキーがあれば当てない）引く。
/// 2D の右ボタンのスポイトのように、修飾を足した押しでは始めない操作が使う（`gesture` は書いていない修飾を気にしない）。
pub fn gesture_exact(
    scope: &str,
    button: PointerButton,
    m: &Modifiers,
    held: bool,
) -> Option<Operation> {
    exact(scope, button, m, held, |g| g.starts)
}

/// この押しを動かさずに離したときの操作（押しの始めの修飾で決める。始める組み合わせと違い、修飾は書いたとおりに（書いていない Shift・Alt・Ctrl・
/// 押しながらのキーがあれば当てない）見る: Shift を押した右クリックがスポイトになったりしない。無ければ None）。
pub fn click_gesture(
    scope: &str,
    button: PointerButton,
    m: &Modifiers,
    held: bool,
) -> Option<Operation> {
    exact(scope, button, m, held, |g| g.click)
}

fn exact(
    scope: &str,
    button: PointerButton,
    m: &Modifiers,
    held: bool,
    wanted: impl Fn(&Gesture) -> bool,
) -> Option<Operation> {
    current()
        .gestures()
        .iter()
        .filter(|g| wanted(g) && g.scope == scope)
        .find(|g| {
            g.button == button
                && g.held.is_some() == held
                && g.alt == m.alt
                && g.shift == m.shift
                && g.ctrl == ctrl(m)
        })
        .map(|g| g.operation)
}
