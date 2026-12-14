//! `tools.json`（設定のフォルダの直下）の読み書き。形:
//!
//! ```json
//! {
//!   "format": "pigmentra-tools",
//!   "version": 1,
//!   "known_tools": ["brush", "eraser", "fill", "…"],
//!   "known_brushes": ["standard", "hard-round", "…"],
//!   "user_brushes_through": 12,
//!   "tools": [
//!     { "tool": "brush", "groups": [
//!         { "group": "pen", "brushes": ["b:standard", "u:3"] },
//!         { "name": "インク", "brushes": ["u:7"] } ] },
//!     { "tool": "eraser", "groups": [ { "group": "eraser", "brushes": ["b:standard-eraser"] } ] },
//!     { "tool": "fill" },
//!     { "tool": "select-rectangle", "gap": true },
//!     { "tool": "brush", "name": "水彩", "icon": "paint-brush", "groups": [ { "name": "グループ", "brushes": [] } ] }
//!   ]
//! }
//! ```
//!
//! - `tool` はツールの表の id。`name` が無ければツールの表の名前（言語で替わる）。`icon` は `ICONS` の名前。`gap` はこのツールの前の区切り。
//! - `groups` はブラシ・消しゴムのツールだけ。`group`（組み込みのグループの id）があって `name` が無ければ、組み込みの名前（言語で替わる）。
//! - `known_tools`・`known_brushes` は書いたときに知っていた組み込みのツール・ブラシ。読んだとき、ここに無い組み込み（新しい版で足された物）は、
//!   ツールは列の最後へ、ブラシはその組み込みのグループの最後へ足す。利用者が外した物は known にあるので戻らない。
//! - `user_brushes_through` は書いたときにあった利用者のブラシのファイルの番号の最大。並びに無いファイルのうち、これより大きい番号の物
//!   （古い版が足した物・並びを書く前に落ちた物）は、ファイルの元のグループ（`group=`）へ足す。これ以下の物は、利用者が並びから外した物。
//!
//! 読めない所（JSON でない・形が違う・上限を超える・同じブラシや同じツールが 2 か所・グループを持てないツールにグループ・ブラシのツールか
//! 消しゴムのツールが無い）は、ファイル全体を読めないとする（呼ぶ側が初めの並びに戻し、元のファイルを退避して知らせる）。版が新しい
//! ファイルは触らない。知らないツールの id は、その項目だけ飛ばす（書き直すまでファイルは変えない）。知らない組み込みのブラシと、
//! フォルダにあるのに読めなかったブラシのファイル（`u:<番号>`）の札は、画面には出さずにグループへ覚え（`BrushGroup::unread`）、
//! 書き直すとき元の場所へ書き戻す（読めるようになったとき、元のグループにある）。フォルダに無いファイルの札は覚えない。
//! 知らないキーは読み飛ばす（形を足すときは版を上げる）。

use std::collections::HashSet;

use serde_json::{json, Map, Value};

use super::{
    holds_brushes, icon, BrushGroup, ToolSet, ToolSlot, Unread, MAX_GROUPS, MAX_GROUP_BRUSHES,
    MAX_TOOLS,
};
use crate::brushes::{builtin, BrushKey, Group, MAX_NAME_CHARS};
use crate::lang::Lang;
use crate::state::Tool;

pub const FORMAT: &str = "pigmentra-tools";
pub const VERSION: u64 = 1;
/// ファイルの名前（設定のフォルダの直下）。
pub const FILE_NAME: &str = "tools.json";
/// ファイルの大きさの上限。
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

/// 利用者のブラシのファイルの番号の、起動のときの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserFile {
    /// 読めた（ブラシの一覧にある）。
    Loaded,
    /// フォルダにあるが読めなかった（壊れた・新しい版・同期の途中・数の上限で読まなかった）。
    Unloaded,
    /// フォルダに無い。
    Missing,
}

/// 読めなかった理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Broken {
    NotJson,
    /// 形が違う（どこが）。
    Shape(&'static str),
    /// 上限を超える。
    TooMany,
    /// 同じブラシ・同じツールが 2 か所。
    Duplicate,
    /// ブラシのツールか消しゴムのツールが無い。
    MissingTool,
    TooLarge,
}

impl Broken {
    pub fn describe(&self, lang: Lang) -> String {
        match self {
            Broken::NotJson => lang.t("toolset-not-json").into(),
            Broken::Shape(at) => lang.f("toolset-unexpected-shape-at", &[("at", &at)]),
            Broken::TooMany => lang.t("toolset-over-the-limit").into(),
            Broken::Duplicate => lang.t("toolset-an-item-appears-twice").into(),
            Broken::MissingTool => lang.t("toolset-no-brush-or-eraser-tool").into(),
            Broken::TooLarge => lang.t("toolset-too-large").into(),
        }
    }
}

/// 読んだ結果。
#[derive(Debug)]
pub enum Decoded {
    Ok(Box<Read>),
    /// 今の版より新しい（触らない）。
    Newer(u64),
}

/// 読めた並び。
#[derive(Debug)]
pub struct Read {
    pub set: ToolSet,
    pub known_tools: HashSet<String>,
    pub known_brushes: HashSet<String>,
    pub user_through: u32,
    /// 飛ばした項目の数（知らないツール・組み込みのブラシ・読めなかったブラシのファイル）。
    pub skipped: usize,
}

/// 書く（今の版が知っている組み込みのツールとブラシを known に、`user_through` を番号の最大に）。
pub fn encode(set: &ToolSet, user_through: u32) -> String {
    let tools: Vec<Value> = set
        .slots()
        .iter()
        .map(|slot| {
            let mut o = Map::new();
            o.insert("tool".into(), json!(slot.tool.id()));
            if let Some(name) = &slot.name {
                o.insert("name".into(), json!(name));
            }
            if let Some(icon) = slot.icon {
                o.insert("icon".into(), json!(icon));
            }
            if slot.gap {
                o.insert("gap".into(), json!(true));
            }
            if slot.holds_brushes() {
                let groups: Vec<Value> = slot
                    .groups
                    .iter()
                    .map(|g| {
                        let mut go = Map::new();
                        if let Some(b) = g.builtin {
                            go.insert("group".into(), json!(b.id()));
                        }
                        if let Some(name) = &g.name {
                            go.insert("name".into(), json!(name));
                        }
                        go.insert("brushes".into(), json!(g.tokens()));
                        Value::Object(go)
                    })
                    .collect();
                o.insert("groups".into(), Value::Array(groups));
            }
            Value::Object(o)
        })
        .collect();
    let known_tools: Vec<&str> = Tool::ALL.iter().map(|t| t.id()).collect();
    let known_brushes: Vec<&str> = builtin::all().iter().map(|b| b.id).collect();
    let root = json!({
        "format": FORMAT,
        "version": VERSION,
        "known_tools": known_tools,
        "known_brushes": known_brushes,
        "user_brushes_through": user_through,
        "tools": tools,
    });
    let mut text = serde_json::to_string_pretty(&root).unwrap_or_default();
    text.push('\n');
    text
}

fn tool_from_id(id: &str) -> Option<Tool> {
    Tool::ALL.into_iter().find(|t| t.id() == id)
}

fn name_field(o: &Map<String, Value>, at: &'static str) -> Result<Option<String>, Broken> {
    match o.get("name") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            if s.chars().count() > MAX_NAME_CHARS * 4 {
                return Err(Broken::TooMany);
            }
            Ok(crate::brushes::clean_name(s))
        }
        Some(_) => Err(Broken::Shape(at)),
    }
}

fn string_list(v: Option<&Value>, at: &'static str, max: usize) -> Result<Vec<String>, Broken> {
    match v {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) => {
            if items.len() > max {
                return Err(Broken::TooMany);
            }
            items
                .iter()
                .map(|i| i.as_str().map(str::to_owned).ok_or(Broken::Shape(at)))
                .collect()
        }
        Some(_) => Err(Broken::Shape(at)),
    }
}

/// 読む。`user_file` は利用者のブラシのファイルの番号の状態。読めなかったファイルの札と、今の版が知らない組み込みのブラシの札は、
/// 出さずにグループへ覚えておく（書くときに元の場所へ戻す）。フォルダに無いファイルの札は覚えない（書き直すと消える）。
pub fn decode(text: &str, user_file: &dyn Fn(u32) -> UserFile) -> Result<Decoded, Broken> {
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(Broken::TooLarge);
    }
    let root: Value = serde_json::from_str(text).map_err(|_| Broken::NotJson)?;
    let root = root.as_object().ok_or(Broken::Shape("root"))?;
    if root.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(Broken::Shape("format"));
    }
    let version = root
        .get("version")
        .and_then(Value::as_u64)
        .ok_or(Broken::Shape("version"))?;
    if version > VERSION {
        return Ok(Decoded::Newer(version));
    }
    if version == 0 {
        return Err(Broken::Shape("version"));
    }
    let known_tools: HashSet<String> = string_list(root.get("known_tools"), "known_tools", 4096)?
        .into_iter()
        .collect();
    let known_brushes: HashSet<String> =
        string_list(root.get("known_brushes"), "known_brushes", 4096)?
            .into_iter()
            .collect();
    let user_through = root
        .get("user_brushes_through")
        .and_then(Value::as_u64)
        .ok_or(Broken::Shape("user_brushes_through"))?
        .min(u32::MAX as u64) as u32;
    let tools = root
        .get("tools")
        .and_then(Value::as_array)
        .ok_or(Broken::Shape("tools"))?;
    if tools.len() > MAX_TOOLS {
        return Err(Broken::TooMany);
    }
    let mut set = ToolSet::empty();
    let mut skipped = 0;
    let mut seen_tools: HashSet<Tool> = HashSet::new();
    let mut seen_brushes: HashSet<String> = HashSet::new();
    let mut seen_keys: HashSet<BrushKey> = HashSet::new();
    for t in tools {
        let o = t.as_object().ok_or(Broken::Shape("tools[]"))?;
        let id = o
            .get("tool")
            .and_then(Value::as_str)
            .ok_or(Broken::Shape("tools[].tool"))?;
        let gap = match o.get("gap") {
            None => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err(Broken::Shape("tools[].gap")),
        };
        let name = name_field(o, "tools[].name")?;
        let icon_key = match o.get("icon") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => icon(s).map(|i| i.key),
            Some(_) => return Err(Broken::Shape("tools[].icon")),
        };
        let groups = o.get("groups");
        let Some(tool) = tool_from_id(id) else {
            // 知らないツール（新しい版のツール）は飛ばす
            skipped += 1;
            continue;
        };
        if !holds_brushes(tool) {
            if groups.is_some() {
                return Err(Broken::Shape("tools[].groups"));
            }
            if !seen_tools.insert(tool) {
                return Err(Broken::Duplicate);
            }
        }
        let mut slot: ToolSlot = set.new_slot(tool);
        slot.gap = gap;
        slot.name = name;
        slot.icon = icon_key;
        if holds_brushes(tool) {
            let empty = Vec::new();
            let groups = match groups {
                None => &empty,
                Some(Value::Array(g)) => g,
                Some(_) => return Err(Broken::Shape("tools[].groups")),
            };
            if groups.len() > MAX_GROUPS {
                return Err(Broken::TooMany);
            }
            for g in groups {
                let go = g.as_object().ok_or(Broken::Shape("groups[]"))?;
                let builtin_group = match go.get("group") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(s)) => Group::from_id(s),
                    Some(_) => return Err(Broken::Shape("groups[].group")),
                };
                let name = name_field(go, "groups[].name")?;
                let tokens = string_list(go.get("brushes"), "groups[].brushes", MAX_GROUP_BRUSHES)?;
                let mut brushes = Vec::with_capacity(tokens.len());
                let mut unread = Vec::new();
                for token in tokens {
                    if !seen_brushes.insert(token.clone()) {
                        return Err(Broken::Duplicate);
                    }
                    let key = parse_token(&token);
                    if key.is_some_and(|key| !seen_keys.insert(key)) {
                        return Err(Broken::Duplicate);
                    }
                    let keep = match key {
                        Some(key @ BrushKey::Builtin(_)) => {
                            brushes.push(key);
                            continue;
                        }
                        Some(BrushKey::User(n)) => match user_file(n) {
                            UserFile::Loaded => {
                                brushes.push(BrushKey::User(n));
                                continue;
                            }
                            UserFile::Unloaded => true,
                            UserFile::Missing => false,
                        },
                        None if is_token_shape(&token) => true,
                        None => return Err(Broken::Shape("groups[].brushes[]")),
                    };
                    skipped += 1;
                    if keep {
                        unread.push(Unread {
                            at: brushes.len(),
                            token,
                        });
                    }
                }
                let mut group: BrushGroup = set.new_group(builtin_group, name, brushes);
                group.unread = unread;
                slot.groups.push(group);
            }
        }
        set.push_slot(slot);
    }
    if set.first_of(Tool::Brush).is_none() || set.first_of(Tool::Eraser).is_none() {
        return Err(Broken::MissingTool);
    }
    set.activate_first(Tool::Brush);
    Ok(Decoded::Ok(Box::new(Read {
        set,
        known_tools,
        known_brushes,
        user_through,
        skipped,
    })))
}

/// 札（`b:<id>`・`u:<番号>`）から読む（組み込みは今の版が知らなくても形が合えば、知らない組み込みとして None）。
fn parse_token(token: &str) -> Option<BrushKey> {
    BrushKey::parse_token(token)
}

fn is_token_shape(token: &str) -> bool {
    match (token.strip_prefix("b:"), token.strip_prefix("u:")) {
        (Some(id), _) => !id.is_empty(),
        (_, Some(n)) => n.parse::<u32>().is_ok(),
        _ => false,
    }
}

/// 読んだ並びに、新しい版で足された組み込みのツール（列の最後へ）とブラシ（その組み込みのグループの最後へ）と、並びを書いたあとに
/// できた利用者のブラシのファイル（`users` の (番号, 元のグループ) のうち `user_through` より大きく並びに無い物。元のグループの最後へ）を足す。
/// 足した数を返す。
pub fn add_missing(read: &mut Read, users: &[(u32, Group)]) -> usize {
    let set = &mut read.set;
    let mut added = 0;
    for tool in Tool::ALL {
        if read.known_tools.contains(tool.id()) || set.first_of(tool).is_some() {
            continue;
        }
        if set.slots().len() >= MAX_TOOLS {
            break;
        }
        let mut slot = set.new_slot(tool);
        if holds_brushes(tool) {
            let group = set.new_group(None, None, Vec::new());
            slot.groups.push(group);
        }
        set.push_slot(slot);
        added += 1;
    }
    let place = |set: &mut ToolSet, key: BrushKey, group: Group| {
        if set.contains(key) {
            return false;
        }
        // いっぱいなら同じ組み込みのグループを次に作る。グループも上限なら並びに置かない（ファイルだけ残る）
        let Some(target) = set.builtin_group_with_room(group) else {
            return false;
        };
        set.group_mut(target)
            .expect("見つけたグループ")
            .brushes
            .push(key);
        true
    };
    for b in builtin::all() {
        if read.known_brushes.contains(b.id) {
            continue;
        }
        if place(set, BrushKey::Builtin(b.id), b.group) {
            added += 1;
        }
    }
    let mut users: Vec<(u32, Group)> = users
        .iter()
        .copied()
        .filter(|(id, _)| *id > read.user_through)
        .collect();
    users.sort_by_key(|(id, _)| *id);
    for (id, group) in users {
        if place(set, BrushKey::User(id), group) {
            added += 1;
        }
    }
    added
}

