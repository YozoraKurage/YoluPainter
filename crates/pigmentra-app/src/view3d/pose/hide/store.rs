//! 隠し方のプリセットの保存（設定のフォルダの `hide_presets/`）。プリセット 1 つが 1 ファイル（`hide-<番号>.pghide`）。
//!
//! 形式は 1 行目が `pigmentra-hide 1`、あとは `key=value` の行（UTF-8、256 KiB まで）: `name=` 名前（1 つ）、`entry=` しきい値・子を含むか
//! （0 か 1）・骨の名前の道（根から `/` 区切り。名前の中の `%`・`/`・`,`・改行は `%XX`）を `,` でつないだもの（何行でも）。骨はモデルの
//! 番号ではなく名前の道で持つので、骨の名前の組が同じモデルへ持ち越せる（合わない項目は、使うときに理由つきで飛ばす。`.pgt` には入れない）。
//! 知らない項目・名前の重なり・範囲を外れた値・新しい版のファイルは、そのファイルを読み飛ばして理由を残す（ほかのファイルは読む）。
//! 書き込みは、一時ファイルへ書いて読み戻して確かめてから、プリセットのファイルを 1 回の置換で確定する（途中で落ちても、前の版か
//! 新しい版のどちらか）。

use std::io;
use std::path::{Path, PathBuf};

use crate::lang::Lang;
use crate::userfiles;

pub const HEADER: &str = "pigmentra-hide 1";
const EXTENSION: &str = "pghide";
/// 1 ファイルの大きさの上限。
#[doc(hidden)]
pub const MAX_FILE_BYTES: u64 = 256 * 1024;
/// プリセットの数の上限（これより多いファイルは読み飛ばす）。
pub const MAX_PRESETS: usize = 256;
/// 1 つのプリセットの項目の数の上限。
pub const MAX_ENTRIES: usize = 1024;
/// 名前の長さの上限（文字数）。
pub const MAX_NAME_CHARS: usize = 64;

/// プリセットの項目（骨の名前の道としきい値・子を含むか）。
#[derive(Clone, Debug, PartialEq)]
pub struct PresetEntry {
    pub path: Vec<String>,
    pub threshold: f32,
    pub children: bool,
}

impl PresetEntry {
    /// 道を `/` でつないだ表示用の文字。
    pub fn path_text(&self) -> String {
        self.path.join("/")
    }
}

/// 名前つきの隠し方。
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub id: u32,
    pub name: String,
    pub entries: Vec<PresetEntry>,
}

/// 読み書きの失敗の種類（言語ごとの短い理由は `describe`）。
#[derive(Debug)]
pub enum StoreError {
    Io(io::Error),
    TooLarge,
    /// 1 行目がこの形式でない。
    NotAPreset,
    /// 今の版より新しい形式。
    NewerVersion(String),
    /// `key=value` でない行（行番号）。
    Syntax(usize),
    UnknownKey(String),
    /// 名前が 2 つ以上。
    DuplicateName,
    /// 値が正しくない（項目の名前）。
    BadValue(String),
    /// 項目が無い。
    Empty,
    /// 書いたファイルを読み戻したら、書いた中身と違った。
    Mismatch,
    TooMany,
}

impl From<io::Error> for StoreError {
    fn from(e: io::Error) -> Self {
        StoreError::Io(e)
    }
}

impl From<userfiles::FileError> for StoreError {
    fn from(e: userfiles::FileError) -> Self {
        match e {
            userfiles::FileError::Io(e) => StoreError::Io(e),
            userfiles::FileError::TooLarge => StoreError::TooLarge,
            userfiles::FileError::NotText => StoreError::NotAPreset,
            userfiles::FileError::Mismatch => StoreError::Mismatch,
        }
    }
}

impl StoreError {
    pub fn describe(&self, lang: Lang) -> String {
        match self {
            StoreError::Io(e) => lang.file_error(e),
            StoreError::TooLarge => lang.t("view3d-the-file-is-too-large").into(),
            StoreError::NotAPreset => lang.t("view3d-not-a-hide-preset-file").into(),
            StoreError::NewerVersion(v) => lang.f("view3d-newer-format", &[("v", &v)]),
            StoreError::Syntax(line) => lang.f("view3d-cannot-read-line", &[("line", &line)]),
            StoreError::UnknownKey(key) => lang.f("view3d-unknown-item", &[("key", &key)]),
            StoreError::DuplicateName => lang.t("view3d-the-name-appears-twice").into(),
            StoreError::BadValue(key) => lang.f("view3d-invalid-value", &[("key", &key)]),
            StoreError::Empty => lang.t("view3d-no-entries").into(),
            StoreError::Mismatch => lang.t("view3d-written-file-does-not-read").into(),
            StoreError::TooMany => lang.t("view3d-too-many-presets").into(),
        }
    }
}

/// 読めなかったファイルと理由。
#[derive(Debug)]
pub struct Problem {
    pub file: String,
    pub error: StoreError,
}

impl Problem {
    pub fn describe(&self, lang: Lang) -> String {
        format!("{}: {}", self.file, self.error.describe(lang))
    }
}

/// 隠し方のプリセットの一覧（設定のフォルダが分からないときは、保存せずにこの起動の間だけ持つ）。
#[derive(Debug, Default)]
pub struct Presets {
    dir: Option<PathBuf>,
    items: Vec<Preset>,
    /// 読み込みのときに読めなかったファイル。
    pub problems: Vec<Problem>,
    next_id: u32,
}

impl Presets {
    /// 設定のフォルダのプリセットを読む（起動のとき 1 回。読めないファイルは読み飛ばして理由を残す）。
    pub fn attach(&mut self, dir: PathBuf) {
        let loaded = userfiles::load_numbered(
            &dir,
            file_id,
            MAX_PRESETS,
            read_file,
            |(name, _)| name.as_str(),
            || StoreError::TooMany,
            || StoreError::DuplicateName,
        );
        self.items = loaded
            .items
            .into_iter()
            .map(|(id, (name, entries))| Preset { id, name, entries })
            .collect();
        self.problems = loaded
            .problems
            .into_iter()
            .map(|(file, error)| Problem { file, error })
            .collect();
        self.next_id = loaded.next_id;
        self.dir = Some(dir);
    }

    pub fn items(&self) -> &[Preset] {
        &self.items
    }

    pub fn get(&self, id: u32) -> Option<&Preset> {
        self.items.iter().find(|p| p.id == id)
    }

    /// 保存先のフォルダ（無ければ、この起動の間だけ）。
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// 名前が重ならないように、後ろに番号を付ける（既にある名前でなければそのまま）。番号を付けても名前の長さの上限（読み戻しの上限と
    /// 同じ）を超えないように、番号の分だけ元の名前を切る。
    pub fn unique_name(&self, base: &str) -> String {
        let base: String = base.trim().chars().take(MAX_NAME_CHARS).collect();
        if !self.items.iter().any(|p| p.name == base) {
            return base;
        }
        (2..)
            .map(|n| {
                let suffix = format!(" {n}");
                let keep = MAX_NAME_CHARS.saturating_sub(suffix.chars().count());
                let stem: String = base.chars().take(keep).collect();
                format!("{}{suffix}", stem.trim_end())
            })
            .find(|name| !self.items.iter().any(|p| &p.name == name))
            .unwrap_or(base)
    }

    /// 新しいプリセットを保存する（名前が重なるときは番号を付ける）。保存できたらその番号。
    pub fn add(&mut self, name: &str, entries: Vec<PresetEntry>) -> Result<u32, StoreError> {
        if name.trim().is_empty() {
            return Err(StoreError::BadValue("name".into()));
        }
        if entries.is_empty() {
            return Err(StoreError::Empty);
        }
        if entries.len() > MAX_ENTRIES || self.items.len() >= MAX_PRESETS {
            return Err(StoreError::TooMany);
        }
        let preset = Preset {
            id: self.next_id.max(1),
            name: self.unique_name(name),
            entries,
        };
        if let Some(dir) = &self.dir {
            write_file(dir, &preset)?;
        }
        self.next_id = preset.id + 1;
        let id = preset.id;
        self.items.push(preset);
        Ok(id)
    }

    /// プリセットを消す（ファイルも。利用者が消すと選んだものだけ）。
    pub fn remove(&mut self, id: u32) -> Result<(), StoreError> {
        let Some(at) = self.items.iter().position(|p| p.id == id) else {
            return Ok(());
        };
        if let Some(dir) = &self.dir {
            userfiles::remove(&path_of(dir, id))?;
        }
        self.items.remove(at);
        Ok(())
    }
}

fn file_name(id: u32) -> String {
    format!("hide-{id}.{EXTENSION}")
}

fn path_of(dir: &Path, id: u32) -> PathBuf {
    dir.join(file_name(id))
}

/// `hide-<番号>.pghide` の番号。
fn file_id(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_suffix(&format!(".{EXTENSION}"))?;
    stem.strip_prefix("hide-")?.parse().ok()
}

// ───────── 形式 ─────────

/// 名前の中の `%`・`/`・`,`・改行を `%XX` にする（ポーズのプリセットの形式も同じ決まり）。
#[doc(hidden)]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '%' => out.push_str("%25"),
            '/' => out.push_str("%2F"),
            ',' => out.push_str("%2C"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            c => out.push(c),
        }
    }
    out
}

/// `escape` の逆（`%XX` が正しくない・UTF-8 でないときは None）。
#[doc(hidden)]
pub fn unescape(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// ファイルの中身。
pub fn render(name: &str, entries: &[PresetEntry]) -> String {
    let mut text = format!("{HEADER}\nname={}\n", escape(name));
    for e in entries {
        let path: Vec<String> = e.path.iter().map(|c| escape(c)).collect();
        text += &format!(
            "entry={},{},{}\n",
            e.threshold,
            u8::from(e.children),
            path.join("/")
        );
    }
    text
}

/// ファイルの中身を読む（名前と項目）。
pub fn parse(text: &str) -> Result<(String, Vec<PresetEntry>), StoreError> {
    let mut lines = text.lines();
    match lines.next() {
        Some(HEADER) => {}
        Some(first) if first.starts_with("pigmentra-hide ") => {
            return Err(StoreError::NewerVersion(first.to_owned()));
        }
        _ => return Err(StoreError::NotAPreset),
    }
    let mut name: Option<String> = None;
    let mut entries = Vec::new();
    for (i, line) in lines.enumerate() {
        let number = i + 2;
        if line.is_empty() {
            continue;
        }
        let (key, value) = line.split_once('=').ok_or(StoreError::Syntax(number))?;
        match key {
            "name" => {
                if name.is_some() {
                    return Err(StoreError::DuplicateName);
                }
                let value = unescape(value).ok_or_else(|| StoreError::BadValue("name".into()))?;
                if value.trim().is_empty() || value.chars().count() > MAX_NAME_CHARS {
                    return Err(StoreError::BadValue("name".into()));
                }
                name = Some(value);
            }
            "entry" => {
                if entries.len() >= MAX_ENTRIES {
                    return Err(StoreError::TooMany);
                }
                let bad = || StoreError::BadValue("entry".into());
                let mut parts = value.splitn(3, ',');
                let threshold: f32 = parts.next().and_then(|v| v.parse().ok()).ok_or_else(bad)?;
                let children = match parts.next() {
                    Some("0") => false,
                    Some("1") => true,
                    _ => return Err(bad()),
                };
                let path_text = parts.next().ok_or_else(bad)?;
                if !threshold.is_finite() || !(0.0..=1.0).contains(&threshold) {
                    return Err(bad());
                }
                let path: Vec<String> = path_text
                    .split('/')
                    .map(unescape)
                    .collect::<Option<_>>()
                    .ok_or_else(bad)?;
                if path.iter().any(|c| c.is_empty()) {
                    return Err(bad());
                }
                entries.push(PresetEntry {
                    path,
                    threshold,
                    children,
                });
            }
            other => return Err(StoreError::UnknownKey(other.to_owned())),
        }
    }
    let name = name.ok_or_else(|| StoreError::BadValue("name".into()))?;
    if entries.is_empty() {
        return Err(StoreError::Empty);
    }
    Ok((name, entries))
}

fn read_file(path: &Path) -> Result<(String, Vec<PresetEntry>), StoreError> {
    parse(&userfiles::read_checked(path, MAX_FILE_BYTES)?)
}

/// 一時ファイルへ書き、読み戻して確かめてから、プリセットのファイルへ 1 回の置換で確定する。
fn write_file(dir: &Path, preset: &Preset) -> Result<(), StoreError> {
    let text = render(&preset.name, &preset.entries);
    userfiles::write_text(&path_of(dir, preset.id), &text, MAX_FILE_BYTES, |read| {
        parse(read).is_ok_and(|(name, entries)| name == preset.name && entries == preset.entries)
    })?;
    Ok(())
}
