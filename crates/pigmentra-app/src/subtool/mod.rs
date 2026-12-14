//! サブツール: ツールごとの設定の組のプリセットの一覧（クリスタのサブツールに当たる）。ブラシと消しゴムの一覧は `brushes`（.pgbrush）、
//! 選択のツールは同じ並びのツールそのもの（`tools::SubTools::Tools`）で、ここはバケツ・ポリゴン塗りつぶし・グラデーション・図形・定規・スポイト・
//! 移動・ゆがみの設定の組を扱う。
//!
//! 設定の欄は宣言の表（`fields`: 名前・種類・既定・読む関数・書く関数）で、プリセットの値はその欄の並びの `Vec<Value>`。組み込みは
//! 「既定から変える欄」だけを持ち、利用者のプリセットは設定のフォルダにツールごと 1 ファイル（`store`）。一覧の 1 つ（`Entry`）は
//! 基準の設定（`baseline`）と、変えたままの設定（`edited`）を持つ（ブラシの一覧と同じ流儀）。今の設定は、これまでどおり各ツールの状態
//! （`AppState::region` など）が持ち、ツールを離れるとき今の設定を一覧の側へ書き戻し（`subtool_leave`）、入るとき今のサブツールの設定を
//! 今の設定へ写す（`subtool_enter`）。サブツールを替える操作は、押した行の設定を今の設定へ写す。
//! サブツールの設定は文書ではない（Undo に入れない）。ストロークの最中は、サブツールを替える・足す・消す操作を断る。

pub mod fields;
pub mod store;

use std::path::PathBuf;

use self::store::{Problem, SubToolStore, MAX_USER_PRESETS};
use crate::brushes::clean_name;
use crate::lang::Lang;
use crate::state::{AppState, Tool};

/// 欄の値。
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i32),
    Float(f32),
    /// 選び（名前で持つ）。
    Choice(&'static str),
}

/// 欄の種類（保存した値の検証にも使う）。
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Bool,
    /// 下限と上限（含む）。
    Int(i32, i32),
    Float(f32, f32),
    Choice(&'static [&'static str]),
}

/// 設定の 1 欄の宣言。
pub struct Field {
    /// 保存する名前。
    pub key: &'static str,
    pub kind: Kind,
    pub default: Value,
    /// 今の設定から読む。
    pub get: fn(&AppState) -> Value,
    /// 今の設定へ書く（範囲に収め、関連する状態も整える）。
    pub set: fn(&mut AppState, &Value),
}

/// プリセットの値（欄の並び）。
pub type Values = Vec<Value>;

/// 組み込みのプリセット（名前と、既定から変える欄）。
pub struct Builtin {
    pub id: &'static str,
    /// 言語ごとの名前（`.ftl` の文）。
    pub name: fn(Lang) -> &'static str,
    pub with: &'static [(&'static str, Value)],
}

/// 一覧の 1 つを指す印。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Builtin(&'static str),
    User(u32),
}

impl Key {
    pub fn is_user(self) -> bool {
        matches!(self, Key::User(_))
    }
}

/// 保存から読んだ利用者のプリセット 1 つ。
#[derive(Clone, Debug, PartialEq)]
pub struct UserPreset {
    pub id: u32,
    pub name: String,
    pub values: Values,
}

/// 一覧の 1 つ。
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub key: Key,
    /// 利用者のプリセットの名前（組み込みは言語ごとの名前なので空）。
    pub name: String,
    /// 基準の設定（組み込みは出荷時、利用者のプリセットは登録した設定）。
    pub baseline: Values,
    /// 基準と違う設定のまま使っている間の設定（基準と同じなら None）。
    pub edited: Option<Values>,
}

impl Entry {
    /// 今使う設定（変えていればそれ、なければ基準）。
    pub fn effective(&self) -> &Values {
        self.edited.as_ref().unwrap_or(&self.baseline)
    }
}

/// ツールの欄の既定の値。
pub fn defaults(tool: Tool) -> Values {
    fields::fields(tool)
        .iter()
        .map(|f| f.default.clone())
        .collect()
}

/// 組み込みのプリセットの値（既定に、変える欄を重ねる）。
fn builtin_values(tool: Tool, builtin: &Builtin) -> Values {
    let table = fields::fields(tool);
    let mut values = defaults(tool);
    for (key, value) in builtin.with {
        if let Some(at) = table.iter().position(|f| f.key == *key) {
            values[at] = value.clone();
        }
    }
    values
}

/// ツールごとのプリセットの一覧。
pub struct PresetList {
    tool: Tool,
    entries: Vec<Entry>,
    current: Key,
    /// 次に付ける利用者のプリセットの番号。
    next_id: u32,
}

impl PresetList {
    /// 組み込みと、読んだ利用者のプリセット（番号の順）。
    pub fn new(tool: Tool, users: Vec<UserPreset>) -> PresetList {
        let mut entries: Vec<Entry> = fields::builtins(tool)
            .iter()
            .map(|b| Entry {
                key: Key::Builtin(b.id),
                name: String::new(),
                baseline: builtin_values(tool, b),
                edited: None,
            })
            .collect();
        let mut users = users;
        users.sort_by_key(|u| u.id);
        let next_id = users
            .iter()
            .map(|u| u.id)
            .max()
            .map_or(1, |m| m.saturating_add(1));
        for u in users {
            entries.push(Entry {
                key: Key::User(u.id),
                name: u.name,
                baseline: u.values,
                edited: None,
            });
        }
        // 初めの選びは、既定の設定と同じ組み込み（無ければ先頭）
        let start = defaults(tool);
        let current = entries
            .iter()
            .find(|e| e.baseline == start)
            .or_else(|| entries.first())
            .map_or(Key::User(0), |e| e.key);
        PresetList {
            tool,
            entries,
            current,
            next_id,
        }
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn entry(&self, key: Key) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key == key)
    }

    fn entry_mut(&mut self, key: Key) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.key == key)
    }

    /// 今のサブツール。
    pub fn current(&self) -> Key {
        self.current
    }

    /// 名前（組み込みは言語ごと）。
    pub fn name_in(&self, key: Key, lang: Lang) -> String {
        match key {
            Key::Builtin(id) => fields::builtins(self.tool)
                .iter()
                .find(|b| b.id == id)
                .map(|b| (b.name)(lang).to_owned())
                .unwrap_or_default(),
            Key::User(_) => self.entry(key).map(|e| e.name.clone()).unwrap_or_default(),
        }
    }

    /// 今のサブツールの設定が基準と違うか（`live` は今の設定）。ほかのサブツールは覚えている変更で見る。
    pub fn is_modified(&self, key: Key, live: &Values) -> bool {
        crate::userfiles::is_modified(
            self.entry(key).map(|e| (&e.baseline, e.edited.is_some())),
            key == self.current,
            live,
        )
    }

    /// 保存する利用者のプリセット（基準の設定。番号の順）。
    pub fn users(&self) -> Vec<UserPreset> {
        self.entries
            .iter()
            .filter_map(|e| match e.key {
                Key::User(id) => Some(UserPreset {
                    id,
                    name: e.name.clone(),
                    values: e.baseline.clone(),
                }),
                Key::Builtin(_) => None,
            })
            .collect()
    }

    pub fn user_count(&self) -> usize {
        self.entries.iter().filter(|e| e.key.is_user()).count()
    }

    fn unused_name(&self, base: &str) -> String {
        crate::userfiles::unused_name(base, |name| {
            self.entries
                .iter()
                .any(|e| e.key.is_user() && e.name == name)
        })
    }
}

/// 一覧の画面だけの状態。
#[derive(Default)]
pub struct SubToolUi {
    /// 一覧のスクロールと、前のフレームの中身の高さ。
    pub list_scroll: f32,
    pub list_content: f32,
    /// 名前を変えているサブツールと、入力欄がフォーカスを取った後か。
    pub renaming: Option<(Tool, Key)>,
    pub rename_started: bool,
    /// 右クリックのメニューの対象。
    pub context: Option<(Tool, Key)>,
    /// 次に一覧を描くとき、今のサブツールの行が見えるところまでスクロールする。
    pub reveal: bool,
    /// 前のフレームに描いたパネルの右端（ブラシの詳細のウィンドウを、その右に置く）。描いていなければ 0。
    pub panel_right: f32,
    /// ツールプロパティのパネルの、前のフレームの中身の高さ（ツールごと。ツールを替えた最初のフレームから、そのツールの高さで組み立てる）。
    pub props_content: [f32; Tool::ALL.len()],
    /// ツールプロパティのパネルのスクロール（ツールごと）。
    pub props_scroll: [f32; Tool::ALL.len()],
    /// ブラシサイズのパネルのスクロール。
    pub sizes_scroll: f32,
    /// ブラシサイズのパネルが、最後に見える所へ送った段（今の大きさに近い段）。大きさが変わる（段が変わる）か、
    /// パネルを初めて描くまで、利用者のスクロールを保つ。
    pub sizes_followed: Option<usize>,
}

/// サブツールの状態の全部。
pub struct SubToolState {
    pub lists: Vec<PresetList>,
    pub store: Option<SubToolStore>,
    /// 起動のとき読めなかったファイル。
    pub problems: Vec<Problem>,
    pub ui: SubToolUi,
}

impl Default for SubToolState {
    fn default() -> Self {
        SubToolState {
            lists: fields::TOOLS
                .iter()
                .map(|t| PresetList::new(*t, Vec::new()))
                .collect(),
            store: None,
            problems: Vec::new(),
            ui: SubToolUi::default(),
        }
    }
}

/// 一覧の操作（ボタン・右クリックから）。
#[derive(Clone, Debug, PartialEq)]
pub enum SubToolAction {
    /// このサブツールに替える（設定が今の設定になる）。
    Select(Tool, Key),
    /// 今の設定を新しいサブツールとして足す。
    Add(Tool),
    /// このサブツール（今のサブツールなら今の設定）を、すぐ後ろへ複製する。
    Duplicate(Tool, Key),
    Delete(Tool, Key),
    StartRename(Tool, Key),
    Rename(Tool, Key, String),
    /// 基準の設定へ戻す。
    Revert(Tool, Key),
    /// 今の設定を、そのサブツールの基準として登録する（利用者のものだけ）。
    Register(Tool, Key),
}

impl AppState {
    /// ツールのプリセットの一覧（プリセットのツールでなければ None）。
    pub fn subtool_list(&self, tool: Tool) -> Option<&PresetList> {
        self.subtools.lists.iter().find(|l| l.tool == tool)
    }

    fn subtool_list_mut(&mut self, tool: Tool) -> Option<&mut PresetList> {
        self.subtools.lists.iter_mut().find(|l| l.tool == tool)
    }

    /// 今の設定（ツールの欄の値）。
    pub fn subtool_capture(&self, tool: Tool) -> Values {
        fields::fields(tool).iter().map(|f| (f.get)(self)).collect()
    }

    /// 値を今の設定へ写す（欄の並びの順に書く）。
    pub fn subtool_apply(&mut self, tool: Tool, values: &Values) {
        for (field, value) in fields::fields(tool).iter().zip(values) {
            (field.set)(self, value);
        }
    }

    /// 今のサブツールの設定が基準と違うか。
    pub fn subtool_is_modified(&self, tool: Tool, key: Key) -> bool {
        self.subtool_list(tool)
            .is_some_and(|l| l.is_modified(key, &self.subtool_capture(tool)))
    }

    /// 今の設定が、今のサブツールの基準でも変えたままの設定でもなく、別のサブツールの基準とちょうど同じなら、そのサブツールを今のものにする
    /// （オプションバー・ツールプロパティ・キーで設定を替えて、別のサブツールと同じになったとき、一覧の印がついてくる）。替えたら true。
    /// 前のサブツールの「変えたままの設定」は、使い始めたときのまま残す。
    pub fn subtool_follow(&mut self, tool: Tool) -> bool {
        let live = self.subtool_capture(tool);
        let Some(list) = self.subtool_list_mut(tool) else {
            return false;
        };
        let current = list.current;
        // 今のサブツールの基準と同じ、または変えたままの設定と同じなら、印は動かさない（変えたままの設定が別のサブツールの基準と同じでも、
        // 押した行から印が逃げない）
        if list
            .entry(current)
            .is_some_and(|e| e.baseline == live || *e.effective() == live)
        {
            return false;
        }
        match list
            .entries
            .iter()
            .find(|e| e.baseline == live && e.key != current)
            .map(|e| e.key)
        {
            Some(key) => {
                list.current = key;
                true
            }
            None => false,
        }
    }

    /// 今の設定を、今のサブツールの「変えたままの設定」として一覧へ書き戻す（基準と同じなら変更なし）。
    pub fn subtool_sync(&mut self, tool: Tool) {
        if self.subtool_follow(tool) {
            return;
        }
        let live = self.subtool_capture(tool);
        if let Some(list) = self.subtool_list_mut(tool) {
            let current = list.current;
            if let Some(entry) = list.entry_mut(current) {
                entry.edited = (live != entry.baseline).then_some(live);
            }
        }
    }

    /// ツールを離れる（今の設定を覚える）。
    pub(crate) fn subtool_leave(&mut self, tool: Tool) {
        self.subtool_sync(tool);
    }

    /// ツールに入る（そのツールの今のサブツールの設定を今の設定にする）。
    pub(crate) fn subtool_enter(&mut self, tool: Tool) {
        let Some(values) = self
            .subtool_list(tool)
            .and_then(|l| l.entry(l.current))
            .map(|e| e.effective().clone())
        else {
            return;
        };
        self.subtool_apply(tool, &values);
        // 一覧はツールごとにスクロールの位置を持たないので、入ったツールの今の行が見えるところまで送る
        self.subtools.ui.reveal = true;
    }

    fn subtool_notice(&mut self, kind: crate::notice::Kind, text: String) {
        self.notify(kind, crate::notice::Source::Brush, text);
    }

    fn subtool_refuse(&mut self) {
        self.refuse(
            crate::notice::Source::Brush,
            crate::lang::refusals::during_stroke(self.lang),
        );
    }

    /// ツールのファイルを読めなかったとき、書くと読めなかったファイル（新しい版かもしれない）を壊すので、増やす・変える操作を断る。断ったなら true。
    fn subtool_refuse_blocked(&mut self, tool: Tool) -> bool {
        let lang = self.lang;
        let Some(problem) = self
            .subtools
            .problems
            .iter()
            .find(|p| p.file.strip_suffix(".pgsubtool") == Some(tool.id()))
        else {
            return false;
        };
        let file = lang.quote(&problem.file);
        self.fail(
            crate::notice::Source::Brush,
            lang.with_reason(
                lang.f("subtool-cannot-save-sub-tools-because", &[("file", &file)]),
                problem.describe(lang),
            ),
        );
        true
    }

    /// 利用者のプリセットのファイルを書く（失敗は知らせ、メモリの一覧は保つ）。書けた（書く先が無い）なら true。
    fn subtool_persist(&mut self, tool: Tool) -> bool {
        let Some(users) = self.subtool_list(tool).map(PresetList::users) else {
            return true;
        };
        let Some(store) = self.subtools.store.clone() else {
            return true;
        };
        match store.save(tool, &users) {
            Ok(()) => true,
            Err(e) => {
                let reason = e.describe(self.lang);
                self.subtool_notice(
                    crate::notice::Kind::Error,
                    self.lang
                        .with_reason(self.lang.t("subtool-cannot-save-the-sub-tools"), &reason),
                );
                false
            }
        }
    }

    /// 設定のフォルダのサブツールを読んで一覧に入れる（起動のとき 1 回）。読めなかったファイルは読み飛ばし、理由を残す。
    pub fn attach_subtool_store(&mut self, dir: PathBuf) {
        let report = store::load_all(&dir);
        for (tool, users) in report.presets {
            if let Some(slot) = self.subtool_list_mut(tool) {
                *slot = PresetList::new(tool, users);
            }
        }
        self.subtools.store = Some(SubToolStore::new(dir));
        self.subtools.problems = report.problems;
        // 今のツールの一覧が読み直されたので、今の設定を新しい一覧の今のサブツールに合わせる
        let tool = self.tool;
        self.subtool_enter(tool);
    }

    /// 起動のとき読めなかったサブツールのファイルの知らせ（無ければ None）。
    pub fn subtool_problem_message(&self) -> Option<String> {
        let problems = &self.subtools.problems;
        let first = problems.first()?;
        let lang = self.lang;
        let file = lang.quote(&first.file);
        let one = lang.with_reason(
            lang.f("subtool-cannot-read-the-sub-tool", &[("file", &file)]),
            first.describe(lang),
        );
        Some(if problems.len() == 1 {
            one
        } else {
            lang.f(
                "subtool-cannot-read-sub-tool-files",
                &[("problems", &problems.len()), ("one", &one)],
            )
        })
    }

    /// 新しい利用者のプリセットを足して、それに替える。`from` が None なら今の設定を、Some なら、そのサブツール（今のものなら今の設定）の複製を。
    fn subtool_create(&mut self, tool: Tool, from: Option<Key>) {
        if self.is_stroking() {
            return self.subtool_refuse();
        }
        if self.subtool_refuse_blocked(tool) {
            return;
        }
        let lang = self.lang;
        let live = self.subtool_capture(tool);
        let Some(list) = self.subtool_list(tool) else {
            return;
        };
        if list.user_count() >= MAX_USER_PRESETS {
            return self.subtool_notice(
                crate::notice::Kind::Refusal,
                self.lang.f(
                    "subtool-at-most-sub-tools",
                    &[("max_user_presets", &MAX_USER_PRESETS)],
                ),
            );
        }
        let source_key = from.unwrap_or(list.current);
        let Some(source) = list.entry(source_key) else {
            return;
        };
        let values = if source_key == list.current {
            live
        } else {
            source.effective().clone()
        };
        let source_name = list.name_in(source_key, lang);
        let base = match from {
            None => lang.t("subtool-preset").to_owned(),
            Some(_) => lang.f("subtool-copy", &[("source_name", &source_name)]),
        };
        let base = clean_name(&base).unwrap_or_else(|| lang.t("subtool-preset").into());
        self.subtool_sync(tool);
        let Some(list) = self.subtool_list_mut(tool) else {
            return;
        };
        let name = list.unused_name(&base);
        let id = list.next_id;
        list.next_id = list.next_id.saturating_add(1);
        let key = Key::User(id);
        let at = match from {
            Some(k) if k.is_user() => list
                .entries
                .iter()
                .position(|e| e.key == k)
                .map_or(list.entries.len(), |i| i + 1),
            _ => list.entries.len(),
        };
        list.entries.insert(
            at,
            Entry {
                key,
                name: name.clone(),
                baseline: values.clone(),
                edited: None,
            },
        );
        list.current = key;
        self.subtool_apply(tool, &values);
        self.subtools.ui.reveal = true;
        // 知らせを先に（保存できなければ、その理由が知らせを上書きする）
        self.subtool_notice(
            crate::notice::Kind::Info,
            self.lang.f("subtool-sub-tool-added", &[("name", &name)]),
        );
        self.subtool_persist(tool);
    }

    /// 一覧の操作を当てる。
    pub fn subtool_action(&mut self, action: SubToolAction) {
        match action {
            SubToolAction::Select(tool, key) => {
                if self.is_stroking() {
                    return self.subtool_refuse();
                }
                if self.subtool_list(tool).and_then(|l| l.entry(key)).is_none() {
                    return;
                }
                // 今の設定を先に一覧へ書き戻してから、押した行の設定を読む（今の行を押し直したとき、変えたばかりの設定を基準で上書きしない）
                self.subtool_sync(tool);
                let Some(values) = self
                    .subtool_list(tool)
                    .and_then(|l| l.entry(key))
                    .map(|e| e.effective().clone())
                else {
                    return;
                };
                if let Some(list) = self.subtool_list_mut(tool) {
                    list.current = key;
                }
                self.subtool_apply(tool, &values);
                self.subtools.ui.reveal = true;
            }
            SubToolAction::Add(tool) => self.subtool_create(tool, None),
            SubToolAction::Duplicate(tool, key) => self.subtool_create(tool, Some(key)),
            SubToolAction::Delete(tool, key) => {
                if self.is_stroking() {
                    return self.subtool_refuse();
                }
                let lang = self.lang;
                let Some(name) = self
                    .subtool_list(tool)
                    .filter(|l| l.entry(key).is_some())
                    .map(|l| l.name_in(key, lang))
                else {
                    return;
                };
                if !key.is_user() {
                    return self.subtool_notice(
                        crate::notice::Kind::Refusal,
                        self.lang.t("subtool-built-in-sub-tools-cannot").into(),
                    );
                }
                if self.subtool_refuse_blocked(tool) {
                    return;
                }
                self.subtool_sync(tool);
                let Some(list) = self.subtool_list_mut(tool) else {
                    return;
                };
                let at = list.entries.iter().position(|e| e.key == key).unwrap_or(0);
                list.entries.remove(at);
                // 今のサブツールなら、後ろの隣（なければ前の隣）へ移る。組み込みは消えないので、先頭はいつもある
                let mut values = None;
                if list.current == key {
                    let next = list
                        .entries
                        .get(at)
                        .or_else(|| at.checked_sub(1).and_then(|i| list.entries.get(i)))
                        .or_else(|| list.entries.first())
                        .map(|e| e.key);
                    if let Some(next) = next {
                        list.current = next;
                        values = list.entry(next).map(|e| e.effective().clone());
                    }
                }
                if self.subtools.ui.renaming == Some((tool, key)) {
                    self.subtools.ui.renaming = None;
                }
                if let Some(values) = values {
                    self.subtool_apply(tool, &values);
                }
                self.subtools.ui.reveal = true;
                self.subtool_notice(
                    crate::notice::Kind::Info,
                    self.lang.f("subtool-sub-tool-deleted", &[("name", &name)]),
                );
                self.subtool_persist(tool);
            }
            SubToolAction::StartRename(tool, key) => {
                if self.subtool_list(tool).and_then(|l| l.entry(key)).is_none() {
                    return;
                }
                if !key.is_user() {
                    return self.subtool_notice(
                        crate::notice::Kind::Refusal,
                        self.lang.t("subtool-built-in-sub-tools-cannot-2").into(),
                    );
                }
                self.subtools.ui.renaming = Some((tool, key));
                self.subtools.ui.rename_started = false;
            }
            SubToolAction::Rename(tool, key, name) => {
                if self.subtools.ui.renaming == Some((tool, key)) {
                    self.subtools.ui.renaming = None;
                }
                let Some(name) = clean_name(&name) else {
                    return;
                };
                if !key.is_user() || self.subtool_refuse_blocked(tool) {
                    return;
                }
                let changed = match self.subtool_list_mut(tool).and_then(|l| l.entry_mut(key)) {
                    Some(entry) if entry.name != name => {
                        entry.name = name;
                        true
                    }
                    _ => false,
                };
                if changed {
                    self.subtool_persist(tool);
                }
            }
            SubToolAction::Revert(tool, key) => {
                if self.is_stroking() {
                    return self.subtool_refuse();
                }
                let is_current = self.subtool_list(tool).is_some_and(|l| l.current == key);
                let Some(entry) = self.subtool_list_mut(tool).and_then(|l| l.entry_mut(key)) else {
                    return;
                };
                entry.edited = None;
                let baseline = entry.baseline.clone();
                if is_current {
                    self.subtool_apply(tool, &baseline);
                }
            }
            SubToolAction::Register(tool, key) => {
                if !key.is_user() || self.subtool_refuse_blocked(tool) {
                    return;
                }
                if self.subtool_list(tool).is_some_and(|l| l.current == key) {
                    self.subtool_sync(tool);
                }
                let registered = match self.subtool_list_mut(tool).and_then(|l| l.entry_mut(key)) {
                    Some(entry) => match entry.edited.take() {
                        Some(edited) => {
                            entry.baseline = edited;
                            true
                        }
                        None => false,
                    },
                    None => false,
                };
                if registered {
                    self.subtool_persist(tool);
                }
            }
        }
    }
}

