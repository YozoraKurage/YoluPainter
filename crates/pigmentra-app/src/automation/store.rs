//! アクションの置き場: 設定のフォルダの `actions/<名前>.json`（1 つのアクションが 1 つのファイル。中身は `pigmentra_ops::action` の形で、
//! `pigmentra-cli run-action` にそのまま渡せる）と、一覧の並びの `actions/order.json`（`{"format": 1, "files": [...]}`）。.pgt には入れない。
//!
//! - 書くのは一時ファイルからの置換（`crate::userfiles::write_text`。読み戻して確かめる）。
//! - 読めないファイル（形の違う・版の新しい・大きすぎる・入れられない命令がある）は読まずに知らせ、消さない。その名前のファイルは新しく作らない
//!   （上書きしない）。上限（[`MAX_ACTIONS`]）を超えた分も読まずに知らせる。
//! - ファイルの名前はアクションの名前から作る（Windows で使えない文字は `_`、予約の名前は前に `_`、ほかのファイルと重なれば ` 2`…）。
//! - 並びのファイルが無い・読めなければ、名前の順。並びに無いファイルは後ろへ名前の順で足す。

use std::path::{Path, PathBuf};

use pigmentra_ops::action::{self, ActionFile, MAX_FILE_BYTES};
use pigmentra_ops::{Command, OpError};
use serde_json::{json, Value};

use crate::lang::Lang;
use crate::userfiles::{self, FileError};

/// アクションの数の上限。
pub const MAX_ACTIONS: usize = 256;
/// 並びのファイル。
pub const ORDER_FILE: &str = "order.json";
const ORDER_LIMIT: u64 = 1 << 20;

/// 置いてあるアクション 1 つ。
#[derive(Clone, Debug, PartialEq)]
pub struct Stored {
    pub name: String,
    pub commands: Vec<Command>,
    /// フォルダの中のファイルの名前。
    pub file: String,
}

/// 読めなかったファイル。
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub file: String,
    pub reason: ProblemReason,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProblemReason {
    /// 形が違う・版が新しい・入れられない命令（理由は日英）。
    Invalid(pigmentra_ops::Text),
    TooLarge,
    Unreadable,
    /// 上限を超えた。
    TooMany,
}

impl Problem {
    /// 知らせの文（「アクションのファイル「a.json」を読めません（理由）」）。
    pub fn message(&self, lang: Lang) -> String {
        let reason = match &self.reason {
            ProblemReason::Invalid(text) => text.pick(super::ops_lang(lang)).to_owned(),
            ProblemReason::TooLarge => lang.t("automation-the-file-is-too-large").to_owned(),
            ProblemReason::Unreadable => lang.t("automation-the-file-cannot-be-read").to_owned(),
            ProblemReason::TooMany => lang.f(
                "automation-at-most-actions",
                &[("max_actions", &MAX_ACTIONS)],
            ),
        };
        lang.with_reason(
            lang.f(
                "automation-cannot-read-the-action-file",
                &[("file", &lang.quote(&self.file))],
            ),
            reason,
        )
    }
}

/// 置き場の操作の失敗。
#[derive(Debug)]
pub enum StoreError {
    /// 設定のフォルダが無い（設定のファイルを使わない起動・試験）。
    NoFolder,
    TooMany,
    /// 同じ名前のアクションがある。
    NameTaken,
    /// 名前の形が違う。
    BadName(OpError),
    TooLarge,
    Io,
}

impl StoreError {
    /// 理由の文（`Lang::with_reason` の「なぜ」）。
    pub fn reason(&self, lang: Lang) -> String {
        match self {
            StoreError::NoFolder => lang.t("automation-there-is-no-settings-folder").to_owned(),
            StoreError::TooMany => lang.f(
                "automation-at-most-actions",
                &[("max_actions", &MAX_ACTIONS)],
            ),
            StoreError::NameTaken => lang.t("automation-an-action-with-the-same").to_owned(),
            StoreError::BadName(e) => e.message.pick(super::ops_lang(lang)).to_owned(),
            StoreError::TooLarge => lang.t("automation-the-file-would-be-too").to_owned(),
            StoreError::Io => lang.t("automation-the-file-cannot-be-written").to_owned(),
        }
    }
}

impl From<FileError> for StoreError {
    fn from(e: FileError) -> Self {
        match e {
            FileError::TooLarge => StoreError::TooLarge,
            _ => StoreError::Io,
        }
    }
}

/// アクションの置き場。
#[derive(Debug, Default)]
pub struct ActionStore {
    dir: Option<PathBuf>,
    items: Vec<Stored>,
    /// 読まなかったファイル（新しいファイルにその名前を使わない）。
    skipped: Vec<String>,
    /// 直前の操作で並びのファイルを書けなかった（アクションのファイルは書けている。[`ActionStore::take_order_failure`]）。
    order_unsaved: bool,
}

/// ファイルの名前に使えない文字を `_` にし、Windows の予約の名前を避けた、名前の元（拡張子なし）。
pub fn file_stem_for(name: &str) -> String {
    let mut stem: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    while stem.ends_with(['.', ' ']) {
        stem.pop();
    }
    let stem = stem.trim_start().to_owned();
    let stem = if stem.is_empty() {
        "action".to_owned()
    } else {
        stem
    };
    let base = stem.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((base.starts_with("COM") || base.starts_with("LPT"))
            && base.len() == 4
            && base.as_bytes()[3].is_ascii_digit());
    if reserved {
        format!("_{stem}")
    } else {
        stem
    }
}

impl ActionStore {
    /// フォルダのアクションを読む（無いフォルダは空）。読めなかったファイルを返す。
    pub fn attach(&mut self, dir: PathBuf) -> Vec<Problem> {
        let mut problems = Vec::new();
        let mut found: Vec<Stored> = Vec::new();
        self.items.clear();
        self.skipped.clear();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            let mut files: Vec<String> = entries
                .flatten()
                .filter(|e| e.path().is_file())
                .filter_map(|e| e.file_name().to_str().map(str::to_owned))
                .filter(|n| n.to_ascii_lowercase().ends_with(".json") && n != ORDER_FILE)
                .collect();
            files.sort();
            for file in files {
                match read_action(&dir.join(&file)) {
                    Ok(action) => found.push(Stored {
                        name: action.name,
                        commands: action.commands,
                        file,
                    }),
                    Err(reason) => {
                        self.skipped.push(file.clone());
                        problems.push(Problem { file, reason });
                    }
                }
            }
        }
        // 並び: 並びのファイルの順、無い物は後ろへ名前の順
        let order = read_order(&dir.join(ORDER_FILE));
        found.sort_by(|a, b| {
            let rank = |s: &Stored| {
                order
                    .iter()
                    .position(|f| *f == s.file)
                    .unwrap_or(usize::MAX)
            };
            rank(a)
                .cmp(&rank(b))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.file.cmp(&b.file))
        });
        for extra in found.drain(MAX_ACTIONS.min(found.len())..) {
            self.skipped.push(extra.file.clone());
            problems.push(Problem {
                file: extra.file,
                reason: ProblemReason::TooMany,
            });
        }
        self.items = found;
        self.dir = Some(dir);
        problems
    }

    pub fn items(&self) -> &[Stored] {
        &self.items
    }

    pub fn get(&self, index: usize) -> Option<&Stored> {
        self.items.get(index)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// フォルダ（無ければ None）。
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// 名前が、ほかのアクション（`except` を除く）と重なるか。
    pub fn name_taken(&self, name: &str, except: Option<usize>) -> bool {
        self.items
            .iter()
            .enumerate()
            .any(|(i, s)| Some(i) != except && s.name == name)
    }

    /// 新しいアクションの名前（「アクション 1」から、重ならない番号）。
    pub fn new_name(&self, lang: Lang) -> String {
        let base = lang.t("automation-action");
        (1..)
            .map(|n| format!("{base} {n}"))
            .find(|name| !self.name_taken(name, None))
            .expect("名前は尽きない")
    }

    /// 使っていないファイルの名前（`except` の物は使ってよい）。
    fn file_for(&self, dir: &Path, name: &str, except: Option<&str>) -> String {
        let stem = file_stem_for(name);
        let taken = |file: &str| {
            let lower = file.to_lowercase();
            let mine = except.is_some_and(|e| e.to_lowercase() == lower);
            !mine
                && (lower == ORDER_FILE
                    || self.items.iter().any(|s| s.file.to_lowercase() == lower)
                    || self.skipped.iter().any(|f| f.to_lowercase() == lower)
                    || dir.join(file).exists())
        };
        let first = format!("{stem}.json");
        if !taken(&first) {
            return first;
        }
        (2..)
            .map(|n| format!("{stem} {n}.json"))
            .find(|f| !taken(f))
            .expect("名前は尽きない")
    }

    /// アクションを足す（一覧の最後）。足した番号を返す。
    pub fn add(&mut self, name: &str, commands: Vec<Command>) -> Result<usize, StoreError> {
        let dir = self.dir.clone().ok_or(StoreError::NoFolder)?;
        action::check_name(name).map_err(StoreError::BadName)?;
        if self.items.len() >= MAX_ACTIONS {
            return Err(StoreError::TooMany);
        }
        if self.name_taken(name, None) {
            return Err(StoreError::NameTaken);
        }
        let file = self.file_for(&dir, name, None);
        write_action(&dir.join(&file), &ActionFile::new(name, commands.clone()))?;
        self.items.push(Stored {
            name: name.to_owned(),
            commands,
            file,
        });
        // アクションのファイルは書けているので、並びを書けなくても足したことにする（断ると、同じ記録をもう 1 つ保存してしまう）
        self.save_order();
        Ok(self.items.len() - 1)
    }

    /// 名前を変える（ファイルの名前も変え、前のファイルを消す）。
    pub fn rename(&mut self, index: usize, name: &str) -> Result<(), StoreError> {
        let dir = self.dir.clone().ok_or(StoreError::NoFolder)?;
        action::check_name(name).map_err(StoreError::BadName)?;
        let Some(item) = self.items.get(index) else {
            return Ok(());
        };
        if item.name == name {
            return Ok(());
        }
        if self.name_taken(name, Some(index)) {
            return Err(StoreError::NameTaken);
        }
        let old_file = item.file.clone();
        let file = self.file_for(&dir, name, Some(&old_file));
        // 大文字小文字だけが違う名前は、ファイルの名前を替えない（大文字小文字を区別するファイルシステムでは別のファイルになり、
        // 前のファイルが残ってもう 1 つのアクションとして読まれる。区別しないところでは同じファイルで、名前の字形が残るとは限らない）
        let file = if file.to_lowercase() == old_file.to_lowercase() {
            old_file.clone()
        } else {
            file
        };
        write_action(
            &dir.join(&file),
            &ActionFile::new(name, item.commands.clone()),
        )?;
        let item = &mut self.items[index];
        item.name = name.to_owned();
        item.file = file.clone();
        let removed = if file == old_file {
            Ok(())
        } else {
            userfiles::remove(&dir.join(&old_file))
        };
        self.save_order();
        removed.map_err(|_| StoreError::Io)
    }

    /// 消す（ファイルも消す）。
    pub fn remove(&mut self, index: usize) -> Result<(), StoreError> {
        let dir = self.dir.clone().ok_or(StoreError::NoFolder)?;
        let Some(item) = self.items.get(index) else {
            return Ok(());
        };
        userfiles::remove(&dir.join(&item.file)).map_err(|_| StoreError::Io)?;
        self.items.remove(index);
        self.save_order();
        Ok(())
    }

    /// 並べ替え（`from` を `to` の位置へ）。
    pub fn move_item(&mut self, from: usize, to: usize) -> Result<(), StoreError> {
        if from >= self.items.len() || to >= self.items.len() || from == to {
            return Ok(());
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.write_order()
    }

    /// 直前の操作で並びのファイルを書けなかったか（読んだら下ろす）。並びは一覧の順を覚えるだけなので、書けなくてもアクションのファイルは
    /// 有効で、次に起動したときに並びが前のままになる。呼ぶ側が知らせる。
    pub fn take_order_failure(&mut self) -> bool {
        std::mem::take(&mut self.order_unsaved)
    }

    /// 足す・名前の変更・消すの後に並びを書く。書けなくても操作は済んでいる（失敗は [`ActionStore::take_order_failure`] で渡す）。
    /// 並べ替えは、並びを書くことが操作そのものなので、これを使わず断る。
    fn save_order(&mut self) {
        self.order_unsaved = self.write_order().is_err();
    }

    fn write_order(&self) -> Result<(), StoreError> {
        let dir = self.dir.as_ref().ok_or(StoreError::NoFolder)?;
        let files: Vec<&str> = self.items.iter().map(|s| s.file.as_str()).collect();
        let mut text = serde_json::to_string_pretty(&json!({"format": 1, "files": files}))
            .expect("並びは JSON にできる");
        text.push('\n');
        let expected = text.clone();
        userfiles::write_text(&dir.join(ORDER_FILE), &text, ORDER_LIMIT, |read| {
            read == expected
        })?;
        Ok(())
    }
}

/// アクションのファイルを読む（大きさを先に確かめる）。
fn read_action(path: &Path) -> Result<ActionFile, ProblemReason> {
    let text = userfiles::read_checked(path, MAX_FILE_BYTES).map_err(|e| match e {
        FileError::TooLarge => ProblemReason::TooLarge,
        _ => ProblemReason::Unreadable,
    })?;
    action::parse_action(&text).map_err(|e| ProblemReason::Invalid(e.message))
}

fn write_action(path: &Path, file: &ActionFile) -> Result<(), StoreError> {
    let text = file.to_text();
    let expected = text.clone();
    userfiles::write_text(path, &text, MAX_FILE_BYTES, |read| read == expected)?;
    Ok(())
}

/// 並びのファイル（読めなければ空）。
fn read_order(path: &Path) -> Vec<String> {
    let Ok(text) = userfiles::read_checked(path, ORDER_LIMIT) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    if value["format"] != 1 {
        return Vec::new();
    }
    value["files"]
        .as_array()
        .map(|files| {
            files
                .iter()
                .filter_map(|f| f.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

