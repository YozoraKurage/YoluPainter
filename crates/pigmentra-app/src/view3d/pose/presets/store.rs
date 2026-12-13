//! ポーズのプリセットの保存（設定のフォルダの `pose_presets/`）。プリセット 1 つが 1 ファイル（`pose-<番号>.pgpose`）。
//!
//! 形式は 1 行目が `pigmentra-pose 1`、あとは `key=value` の行（UTF-8、2 MiB まで）: `name=` 名前（1 つ）、`bone=` 骨 1 つの
//! 休みの形からの差（何行でも）。`bone=` の値は `,` で区切った 平行移動の差 x,y,z（親の空間での足し算）・回転の差 x,y,z,w
//! （単位クォータニオン。骨のローカルの差: 今の回転 = 休みの回転 × 差）・大きさの比 x,y,z（今の大きさ = 休みの大きさ × 比）・
//! 骨の名前の道（根から `/` 区切り。名前の中の `%`・`/`・`,`・改行は `%XX`）。休みの形のままの骨は書かない。項目が 0 のファイルは
//! 休みの形のプリセット。骨はモデルの番号ではなく名前の道で持つので、骨の名前の組が同じモデルへ当てられる（合わない骨は、
//! 当てるときに理由つきで飛ばす。`.pgt` には入れない）。BlendShape の重みは持たない。
//! 知らない項目・名前の重なり・骨の重なり・範囲を外れた値・新しい版のファイルは、そのファイルを読み飛ばして理由を残す
//! （ほかのファイルは読む）。
//! 書き込みは、一時ファイルへ書いて読み戻して確かめてから、プリセットのファイルを 1 回の置換で確定する（途中で落ちても、
//! 前の版か新しい版のどちらか。名前を変える・上書きも同じ）。

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use pigmentra_core::glam::{Quat, Vec3};

use crate::lang::Lang;
use crate::userfiles;
use crate::view3d::pose::hide::store::{escape, unescape};

pub const HEADER: &str = "pigmentra-pose 1";
const EXTENSION: &str = "pgpose";
const PREFIX: &str = "pose-";
/// 1 ファイルの大きさの上限。
#[doc(hidden)]
pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// プリセットの数の上限（これより多いファイルは読み飛ばす）。
pub const MAX_PRESETS: usize = 256;
/// 1 つのプリセットの項目の数の上限。
pub const MAX_ENTRIES: usize = 4096;
/// 名前の長さの上限（文字数）。
pub const MAX_NAME_CHARS: usize = 64;
/// 平行移動の差・大きさの比の絶対値の上限（桁の外れた値でモデルを壊さない）。
const MAX_MAGNITUDE: f32 = 1.0e6;
/// 回転の差の長さの許す幅（単位クォータニオン）。
const QUAT_TOLERANCE: f32 = 0.01;

/// 骨 1 つの休みの形からの差。
#[derive(Clone, Debug, PartialEq)]
pub struct PoseEntry {
    /// 骨の名前の道（根から）。
    pub path: Vec<String>,
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl PoseEntry {
    /// 道を `/` でつないだ表示用の文字。
    pub fn path_text(&self) -> String {
        self.path.join("/")
    }
}

/// 名前つきのポーズ。
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub id: u32,
    pub name: String,
    pub entries: Vec<PoseEntry>,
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
    /// 書いたファイルを読み戻したら、書いた中身と違った。
    Mismatch,
    TooMany,
    /// 一覧に無い番号。
    Missing,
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
            StoreError::NotAPreset => lang.t("view3d-not-a-pose-preset-file").into(),
            StoreError::NewerVersion(v) => lang.f("view3d-newer-format", &[("v", &v)]),
            StoreError::Syntax(line) => lang.f("view3d-cannot-read-line", &[("line", &line)]),
            StoreError::UnknownKey(key) => lang.f("view3d-unknown-item", &[("key", &key)]),
            StoreError::DuplicateName => lang.t("view3d-the-name-appears-twice").into(),
            StoreError::BadValue(key) => lang.f("view3d-invalid-value", &[("key", &key)]),
            StoreError::Mismatch => lang.t("view3d-written-file-does-not-read").into(),
            StoreError::TooMany => lang.t("view3d-too-many-poses").into(),
            StoreError::Missing => lang.t("view3d-the-pose-is-not-in").into(),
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

/// ポーズのプリセットの一覧（設定のフォルダが分からないときは、保存せずにこの起動の間だけ持つ）。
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
    /// 同じ）を超えないように、番号の分だけ元の名前を切る。`except` の番号のプリセットの名前は、重ねてよい（自分自身）。
    fn unique_name_except(&self, base: &str, except: Option<u32>) -> String {
        let taken = |name: &str| {
            self.items
                .iter()
                .any(|p| Some(p.id) != except && p.name == name)
        };
        let base: String = base.trim().chars().take(MAX_NAME_CHARS).collect();
        if !taken(&base) {
            return base;
        }
        (2..)
            .map(|n| {
                let suffix = format!(" {n}");
                let keep = MAX_NAME_CHARS.saturating_sub(suffix.chars().count());
                let stem: String = base.chars().take(keep).collect();
                format!("{}{suffix}", stem.trim_end())
            })
            .find(|name| !taken(name))
            .unwrap_or(base)
    }

    pub fn unique_name(&self, base: &str) -> String {
        self.unique_name_except(base, None)
    }

    /// 新しいプリセットを保存する（名前が重なるときは番号を付ける。項目が 0 でもよい: 休みの形）。保存できたらその番号。
    pub fn add(&mut self, name: &str, entries: Vec<PoseEntry>) -> Result<u32, StoreError> {
        if name.trim().is_empty() {
            return Err(StoreError::BadValue("name".into()));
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

    /// 項目を入れ替える（名前と番号はそのまま。書けなければ、ファイルも一覧も前のまま）。
    pub fn replace(&mut self, id: u32, entries: Vec<PoseEntry>) -> Result<(), StoreError> {
        let at = self
            .items
            .iter()
            .position(|p| p.id == id)
            .ok_or(StoreError::Missing)?;
        if entries.len() > MAX_ENTRIES {
            return Err(StoreError::TooMany);
        }
        let preset = Preset {
            id,
            name: self.items[at].name.clone(),
            entries,
        };
        if let Some(dir) = &self.dir {
            write_file(dir, &preset)?;
        }
        self.items[at] = preset;
        Ok(())
    }

    /// 名前を変える（ほかのプリセットと重なるときは番号を付ける。書けなければ、ファイルも一覧も前のまま）。変えたあとの名前。
    pub fn rename(&mut self, id: u32, name: &str) -> Result<String, StoreError> {
        if name.trim().is_empty() {
            return Err(StoreError::BadValue("name".into()));
        }
        let at = self
            .items
            .iter()
            .position(|p| p.id == id)
            .ok_or(StoreError::Missing)?;
        let unique = self.unique_name_except(name, Some(id));
        if unique == self.items[at].name {
            return Ok(unique);
        }
        let preset = Preset {
            id,
            name: unique.clone(),
            entries: self.items[at].entries.clone(),
        };
        if let Some(dir) = &self.dir {
            write_file(dir, &preset)?;
        }
        self.items[at] = preset;
        Ok(unique)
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
    format!("{PREFIX}{id}.{EXTENSION}")
}

fn path_of(dir: &Path, id: u32) -> PathBuf {
    dir.join(file_name(id))
}

/// `pose-<番号>.pgpose` の番号。
fn file_id(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_suffix(&format!(".{EXTENSION}"))?;
    stem.strip_prefix(PREFIX)?.parse().ok()
}

// ───────── 形式 ─────────

/// ファイルの中身。
pub fn render(name: &str, entries: &[PoseEntry]) -> String {
    let mut text = format!("{HEADER}\nname={}\n", escape(name));
    for e in entries {
        let path: Vec<String> = e.path.iter().map(|c| escape(c)).collect();
        let (t, q, s) = (e.translation, e.rotation, e.scale);
        text += &format!(
            "bone={},{},{},{},{},{},{},{},{},{},{}\n",
            t.x,
            t.y,
            t.z,
            q.x,
            q.y,
            q.z,
            q.w,
            s.x,
            s.y,
            s.z,
            path.join("/")
        );
    }
    text
}

/// `bone=` の値 1 行。
fn parse_entry(value: &str) -> Option<PoseEntry> {
    let mut parts = value.splitn(11, ',');
    let mut number = || -> Option<f32> {
        let v: f32 = parts.next()?.parse().ok()?;
        v.is_finite().then_some(v)
    };
    let t = Vec3::new(number()?, number()?, number()?);
    let q = Quat::from_xyzw(number()?, number()?, number()?, number()?);
    let s = Vec3::new(number()?, number()?, number()?);
    let path_text = parts.next()?;
    if t.abs().max_element() > MAX_MAGNITUDE || s.abs().max_element() > MAX_MAGNITUDE {
        return None;
    }
    if (q.length() - 1.0).abs() > QUAT_TOLERANCE {
        return None;
    }
    let path: Vec<String> = path_text.split('/').map(unescape).collect::<Option<_>>()?;
    if path.iter().any(|c| c.is_empty()) {
        return None;
    }
    Some(PoseEntry {
        path,
        translation: t,
        rotation: q,
        scale: s,
    })
}

/// ファイルの中身を読む（名前と項目）。
pub fn parse(text: &str) -> Result<(String, Vec<PoseEntry>), StoreError> {
    let mut lines = text.lines();
    match lines.next() {
        Some(HEADER) => {}
        Some(first) if first.starts_with("pigmentra-pose ") => {
            return Err(StoreError::NewerVersion(first.to_owned()));
        }
        _ => return Err(StoreError::NotAPreset),
    }
    let mut name: Option<String> = None;
    let mut entries: Vec<PoseEntry> = Vec::new();
    let mut paths: HashSet<Vec<String>> = HashSet::new();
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
            "bone" => {
                if entries.len() >= MAX_ENTRIES {
                    return Err(StoreError::TooMany);
                }
                let entry =
                    parse_entry(value).ok_or_else(|| StoreError::BadValue("bone".into()))?;
                if !paths.insert(entry.path.clone()) {
                    // 同じ骨の項目が 2 つ（どちらを当てるか決まらない）
                    return Err(StoreError::BadValue("bone".into()));
                }
                entries.push(entry);
            }
            other => return Err(StoreError::UnknownKey(other.to_owned())),
        }
    }
    let name = name.ok_or_else(|| StoreError::BadValue("name".into()))?;
    Ok((name, entries))
}

fn read_file(path: &Path) -> Result<(String, Vec<PoseEntry>), StoreError> {
    parse(&userfiles::read_checked(path, MAX_FILE_BYTES)?)
}

/// 一時ファイルへ書き、読み戻して確かめてから、プリセットのファイルへ 1 回の置換で確定する（新しい番号でも、名前を変える・
/// 上書きの置き換えでも同じ）。
fn write_file(dir: &Path, preset: &Preset) -> Result<(), StoreError> {
    let text = render(&preset.name, &preset.entries);
    userfiles::write_text(&path_of(dir, preset.id), &text, MAX_FILE_BYTES, |read| {
        parse(read).is_ok_and(|(name, entries)| name == preset.name && entries == preset.entries)
    })?;
    Ok(())
}
