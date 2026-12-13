//! 利用者のブラシの保存（設定のフォルダの `brushes/`）。ブラシ 1 つが 1 ファイル（`brush-<番号>.pgbrush`）、並びは `order.conf`。
//!
//! 形式は 1 行目が `pigmentra-brush 1`（筆圧の応えを使うブラシだけ `pigmentra-brush 2`。最小値・曲線に加え、硬さを筆圧で変える切り替えだけでも 2 になる。
//! 色の混ぜ（厚塗り）を使うブラシだけ `pigmentra-brush 3`（筆圧の応えも使えば、その項目も同じファイルに書く）。
//! 入り抜き・手ぶれ補正を持つブラシ（取り込んだブラシが持つ分）だけ `pigmentra-brush 4`（`assist.*`。ほかの版の項目も同じファイルに書く）。
//! 縁のアンチエイリアスが なし でないブラシだけ `pigmentra-brush 5`（`anti_alias`。ほかの版の項目も同じファイルに書く）。
//! 最低 1 ピクセルを使うブラシだけ `pigmentra-brush 6`（`controls.min_one_pixel`。ほかの版の項目も同じファイルに書く）。
//! 版 1〜6 の項目で書けない影響元（ランダム、傾き・速度の最小値か曲線、真円率・質感の濃さの影響元、硬さ・絵の具の量と濃さへの傾き・速度・ランダム）を
//! 使うブラシだけ `pigmentra-brush 7`。版 7 は影響元を `influence.<項目>.<入力>.on`・`.min`・`.curve` だけで書き、版 1〜3 の影響元の鍵
//! （`pressure_size` などの切り替え・`controls.tilt_*`・`controls.speed_size` など・`controls.pressure_hardness`・`pressure.*`・
//! `mix.<項目>.pressure`・`.min`・`.curve`）は書かない（読むときも、版 7 にあれば知らない項目として断る）。ほかの版 2〜6 の項目は、その鍵のまま書く。
//! 版 1〜6 で書けるブラシは、今までと同じ鍵・同じバイトで書く。
//! バージョン 7 までの項目で書けない設定（筆先の繰り返し方法の折り返し・繰り返さない・一巡のみ・ランダムに一巡、筆先の反転のランダム・折り返し時、先端同士の比較暗、
//! 質感の回転、色の変化、色の混ぜの拡張、水彩境界、はみ出し防止）を使うブラシだけ `pigmentra-brush 8`（`tip.selection` の新しい値と `tip.flip_x_rule`・`tip.flip_y_rule`・`tip.darken`・`texture.angle`、
//! 色の変化の `color.tip.*`・`color.sub_mix`・`color.stroke.*`・`color.target` と `influence.color_*`、色の混ぜの `mix.mode=layer`・`mix.space`・`mix.correction`・`mix.blur`・`mix.load`、水彩境界の `water_edge.*`、
//! はみ出し防止の `refer.on`・`refer.margin`・`refer.expand`・`refer.amount`・`refer.mode`。
//! 影響元はバージョン 7 と同じ鍵で書く）。使わないブラシはバージョン 1〜7 のままで、今までと同じバイト。バージョン 7 までのファイルにバージョン 8 の鍵や値があれば、知らない項目として断る。
//! バージョン 8 までの項目で書けない設定（ツールプロパティに出す行の目の印が初めの形でない・画面上のサイズで指定・傾きの最大値が 100% でない・手ぶれ補正の速度による調整・はらい・後補正・
//! 連続吹き付け・リボン）を使うブラシだけ
//! `pigmentra-brush 9`（`rows.shown`・`controls.size_by_screen`・`influence.<項目>.tilt.max`・`assist.stabilizer_speed`・`assist.sweep`・`assist.post` と `assist.post.*`・`tip.continuous`・`tip.ribbon`。そのほかはバージョン 8 と同じ書き方）。使わないブラシはバージョン 1〜8 のままで、
//! 今までと同じバイト。バージョン 8 までのファイルにバージョン 9 の鍵があれば、知らない項目として断る。
//! バージョン 2〜9 を知らない古いアプリは、そのファイルを「新しい形式」として触らずに読み飛ばす）、あとは `key=value` の行（UTF-8、64 KiB まで）。数は Rust の表記のまま書き（読み戻しても
//! 同じ値）、筆先・質感の画像は札（トークン）で指す: 組み込みの名前（`grain`）、同梱の Krita の筆先の ID（`bundled:krita4/<ファイル>`）、
//! 取り込んだ画像（`img:<SHA-256>`。画像は `images/<SHA-256>.png` に 1 枚ずつ置く。`images.rs`）。取り込んだブラシには、出どころと
//! 表せなかった項目の印（`import.*`）が付く。知らない項目・重なった項目・範囲を外れた値は
//! そのファイルを読み飛ばして理由を残す（ほかのファイルは読む）。版が新しいファイルは触らずに読み飛ばす。
//! 書き込みは、画像を先に置き（一時ファイルへ書いて読み戻して確かめてから置換）、ブラシのファイルを最後の 1 回の置換で確定する
//! （途中で落ちても、ブラシのファイルは前の版のままか新しい版のどちらか。置いただけの画像は、内容で名づけるので無害）。
//! 名前はファイルの中だけに持ち、ファイル名には使わない。

use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::gaps::Gap;
use super::images;
use super::{canonical, carried_assist, Group, ImportMeta, UserBrush, MAX_NAME_CHARS};
use crate::engine::{
    AntiAlias, Brush, BrushEffect, ColorItem, ColorMix, ColorTarget, CoreError, DVec2, DualBrush,
    DualBrushMode, ExpandMode, Influence, Influences, InputResponse, InputUse, MixBlur, MixGround,
    MixMode, MixSpace, PaperTexture, PostCorrection, ReferenceLines, StabilizerSpeed, StrokeAssist,
    StrokeColorChange, TaperTargets, TextureMode, TipColorChange,
};
use crate::lang::Lang;
use pigmentra_core::brush::{builtin_tip, FlipRule, Input, Item, TipSelection, MAX_CURVE_POINTS};
use pigmentra_core::generator::CurvePoint;
use pigmentra_core::BrushTip;
use pigmentra_core::DualItem;
use pigmentra_core::WaterEdge;
use pigmentra_core::{Spray, SprayDirection, SprayItem};
use pigmentra_io::brushes::bundled;

pub const HEADER: &str = "pigmentra-brush 1";
/// 筆圧の応え（最小値・曲線・硬さの切り替え）を使うブラシの版。使わないブラシは版 1 のままで、今までと同じバイト。版 1 しか読めない
/// 古いアプリは、このファイルを「新しい形式」として理由つきで読み飛ばす。
pub const HEADER_V2: &str = "pigmentra-brush 2";
/// 色の混ぜ（厚塗り）を使うブラシの版。使わないブラシは版 1・2 のままで、今までと同じバイト。版 2 までしか読めない古いアプリは、
/// このファイルを「新しい形式」として理由つきで読み飛ばす。
pub const HEADER_V3: &str = "pigmentra-brush 3";
/// 入り抜き・手ぶれ補正を持つブラシの版（`assist.stabilizer`・`assist.taper_in`・`assist.taper_out`）。使わないブラシは版 1〜3 のままで、
/// 今までと同じバイト。版 3 までしか読めない古いアプリは、このファイルを「新しい形式」として理由つきで読み飛ばす。
pub const HEADER_V4: &str = "pigmentra-brush 4";
/// 縁のアンチエイリアス（`anti_alias`）が なし でないブラシの版。なし のブラシは版 1〜4 のままで、今までと同じバイト（読むときも、
/// 版 4 までのファイルは なし）。版 4 までしか読めない古いアプリは、このファイルを「新しい形式」として理由つきで読み飛ばす。
pub const HEADER_V5: &str = "pigmentra-brush 5";
/// 最低 1 ピクセル（`controls.min_one_pixel`）を使うブラシの版。使わないブラシは版 1〜5 のままで、今までと同じバイト（読むときも、
/// 版 5 までのファイルは切）。版 5 までしか読めない古いアプリは、このファイルを「新しい形式」として理由つきで読み飛ばす。
pub const HEADER_V6: &str = "pigmentra-brush 6";
/// 版 1〜6 の項目で書けない影響元を使うブラシの版（影響元は `influence.<項目>.<入力>.on`・`.min`・`.curve` だけで書く）。書けるブラシは
/// 版 1〜6 のままで、今までと同じバイト。版 6 までしか読めない古いアプリは、このファイルを「新しい形式」として理由つきで読み飛ばす。
pub const HEADER_V7: &str = "pigmentra-brush 7";
/// バージョン 7 までの項目で書けない物を使うブラシのバージョン。バージョン 8 はバージョン 7 の書き方（影響元は `influence.<項目>.<入力>.…`）に、
/// 入り抜きを掛ける項目と最小値（`assist.taper.<項目>`。既定の大きさだけ・最小値 0 でないとき）と、筆先の繰り返し方法・反転のしかた・
/// 先端同士の比較暗・質感の回転を足す（水彩境界の `water_edge.*` もバージョン 8 の項目）。使わないブラシはバージョン 1〜7 のままで、今までと同じバイト。バージョン 7 までしか読めない古いアプリは、
/// このファイルを「新しい形式」として理由つきで読み飛ばす。バージョン 8 の鍵がバージョン 7 までのファイルにあれば、知らない項目として断る。
pub const HEADER_V8: &str = "pigmentra-brush 8";
/// バージョン 8 までの項目で書けない物を使うブラシのバージョン。バージョン 9 はバージョン 8 の書き方に、ツールプロパティに出す行の目の印
/// （`rows.shown`。初めの形でないとき）・画面上のサイズで指定（`controls.size_by_screen=1`）・傾きの最大値（`influence.<項目>.tilt.max`。100% でないとき）・
/// 連続吹き付け（`tip.continuous=1`）・リボン（`tip.ribbon=1`）を足す。
/// 使わないブラシはバージョン 1〜8 のままで、今までと同じバイト。バージョン 8 までしか読めない古いアプリは、このファイルを「新しい形式」として
/// 理由つきで読み飛ばす。バージョン 9 の鍵がバージョン 8 までのファイルにあれば、知らない項目として断る（読み戻しても目の印が初めの形・画面上のサイズで指定が切・
/// 傾きの最大値が 100% のブラシは、前のバージョンで書くので、前のバージョンのファイルは今までと同じ値で読む）。
pub const HEADER_V9: &str = "pigmentra-brush 9";
const EXTENSION: &str = "pgbrush";
const ORDER_FILE: &str = "order.conf";
/// 1 ファイルの大きさの上限。
const MAX_FILE_BYTES: u64 = 64 * 1024;
/// 読むファイルの数の上限（これより多い分は読み飛ばす）。
#[doc(hidden)]
pub const MAX_FILES: usize = 1024;
/// 取り込んだブラシの出どころの名前の長さの上限（文字数）。
pub const MAX_SOURCE_CHARS: usize = 64;

/// 読み書きの失敗の種類（言語ごとの短い理由は `describe`）。
#[derive(Debug)]
pub enum StoreError {
    Io(io::Error),
    TooLarge,
    /// 1 行目がこの形式でない。
    NotABrush,
    /// 今の版より新しい形式。
    NewerVersion(String),
    /// `key=value` でない行（行番号）。
    Syntax(usize),
    UnknownKey(String),
    DuplicateKey(String),
    BadValue(String),
    /// 組み込みにない筆先・質感の名前。
    UnknownTip(String),
    /// core の検証が断った設定。
    Invalid(CoreError),
    /// 画像のファイルが読めない・壊れている・名前（指紋）と中身が合わない（先頭の数文字）。
    BadImage(String),
    /// 書いたファイルを読み戻したら、書いた設定と違った。
    Mismatch,
    TooMany,
}

impl From<io::Error> for StoreError {
    fn from(e: io::Error) -> Self {
        StoreError::Io(e)
    }
}

impl StoreError {
    pub fn describe(&self, lang: Lang) -> String {
        match self {
            StoreError::Io(e) => lang.file_error(e),
            StoreError::TooLarge => lang.t("brushes-the-file-is-too-large").into(),
            StoreError::NotABrush => lang.t("brushes-not-a-brush-file").into(),
            StoreError::NewerVersion(v) => lang.f("brushes-a-newer-format", &[("v", &v)]),
            StoreError::Syntax(line) => lang.f("brushes-cannot-read-line", &[("line", &line)]),
            StoreError::UnknownKey(k) => lang.f("brushes-unknown-item", &[("k", &k)]),
            StoreError::DuplicateKey(k) => lang.f("brushes-repeated-item", &[("k", &k)]),
            StoreError::BadValue(k) => lang.f("brushes-invalid-value-of", &[("k", &k)]),
            StoreError::UnknownTip(n) => lang.f("brushes-unknown-image", &[("n", &n)]),
            StoreError::Invalid(e) => lang.core_error(e),
            StoreError::BadImage(short) => {
                lang.f("brushes-cannot-read-the-image", &[("short", &short)])
            }
            StoreError::Mismatch => lang.t("brushes-the-written-file-did-not").into(),
            StoreError::TooMany => lang.t("brushes-too-many-files").into(),
        }
    }
}

/// 読めなかったファイルと、その理由。
#[derive(Debug)]
pub struct Problem {
    pub file: String,
    pub reason: StoreError,
}

impl Problem {
    pub fn describe(&self, lang: Lang) -> String {
        self.reason.describe(lang)
    }
}

/// フォルダを読んだ結果。
#[derive(Debug, Default)]
pub struct LoadReport {
    pub brushes: Vec<UserBrush>,
    /// フォルダにあるブラシのファイル名（`brush-<番号>.pgbrush`）の番号の最大。読めなかったもの・数の上限で読まなかったもの・
    /// ファイルでないものも含む（次に付ける番号が、それらの番号に当たって置き換えてしまわないように）。
    pub max_file_id: Option<u32>,
    /// フォルダにあるのに読み込まなかったブラシのファイルの番号（読めなかった物・数の上限で読まなかった物）。ツールの並びが、
    /// この番号の札を消さずに覚えておくために使う（フォルダに無い番号の札は覚えない）。
    pub unloaded: Vec<u32>,
    /// 並びの札（`BrushKey::token`）。
    pub order: Vec<String>,
    pub problems: Vec<Problem>,
}

// ───────── 文字の形式 ─────────

fn mode_id(mode: TextureMode) -> &'static str {
    match mode {
        TextureMode::Multiply => "multiply",
        TextureMode::Subtract => "subtract",
        TextureMode::Darken => "darken",
        TextureMode::Overlay => "overlay",
        TextureMode::ColorDodge => "color-dodge",
        TextureMode::ColorBurn => "color-burn",
        TextureMode::LinearBurn => "linear-burn",
        TextureMode::HardMix => "hard-mix",
    }
}

fn dual_mode_id(mode: DualBrushMode) -> &'static str {
    match mode {
        DualBrushMode::Multiply => "multiply",
        DualBrushMode::Darken => "darken",
        DualBrushMode::Overlay => "overlay",
        DualBrushMode::ColorDodge => "color-dodge",
        DualBrushMode::ColorBurn => "color-burn",
        DualBrushMode::LinearBurn => "linear-burn",
        DualBrushMode::HardMix => "hard-mix",
        DualBrushMode::Subtract => "subtract",
        DualBrushMode::Normal => "normal",
        DualBrushMode::Add => "add",
        DualBrushMode::Lighten => "lighten",
        DualBrushMode::Screen => "screen",
        DualBrushMode::LinearHeight => "linear-height",
    }
}

/// 同梱の Krita の筆先を読み込み済みか（読み込む前は、書くときに同梱の筆先かどうかを調べない）。同梱の筆先は読み込みが済んでから
/// でないとブラシの中にいない（`img:` で置いても内容は同じ）ので、書くために 100 ms 級の読み込みを画面の側で待たない。
static KRITA_LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 同梱の Krita の筆先（初めて呼ぶと全部を読むので、画面のスレッドでは呼ばない）。呼んだことを覚える。
pub fn krita() -> &'static bundled::BundledSet {
    let set = bundled::krita4();
    KRITA_LOADED.store(true, std::sync::atomic::Ordering::Release);
    set
}

/// 読み込み済みなら同梱の Krita の筆先（読み込みを待たない）。
pub fn krita_loaded() -> Option<&'static bundled::BundledSet> {
    KRITA_LOADED
        .load(std::sync::atomic::Ordering::Acquire)
        .then(krita)
}

const IMAGE_PREFIX: &str = "img:";

/// 書き出すブラシが指す取り込んだ画像（指紋と画像。重ならない）。
#[derive(Default)]
struct Pending {
    images: Vec<(String, Arc<BrushTip>)>,
}

impl Pending {
    /// 画像 1 枚の札: 組み込みの名前（名前だけ同じで中身が違う画像は組み込みとして扱わない）、同梱の Krita の筆先の ID、
    /// そうでなければ取り込んだ画像（`img:<指紋>`）。
    fn token(&mut self, tip: &Arc<BrushTip>) -> String {
        if let Some(b) = builtin_tip(tip.name()).filter(|b| **b == **tip) {
            return b.name().to_owned();
        }
        if let Some(set) = krita_loaded() {
            let found = set
                .brushes
                .iter()
                .find(|b| b.brush.tip.image.as_deref() == Some(&**tip));
            if let Some(b) = found {
                return b.id.clone();
            }
        }
        let hash = images::fingerprint(tip);
        if !self.images.iter().any(|(h, _)| *h == hash) {
            self.images.push((hash.clone(), tip.clone()));
        }
        format!("{IMAGE_PREFIX}{hash}")
    }

    /// 複数の筆先（ホース）の札: 同梱の Krita のホースと同じなら ID 1 つ、そうでなければ札の並び。
    fn list(&mut self, tips: &[Arc<BrushTip>]) -> String {
        if let Some(set) = krita_loaded() {
            let found = set
                .brushes
                .iter()
                .find(|b| !b.brush.tip.images.is_empty() && b.brush.tip.images == tips);
            if let Some(b) = found {
                return b.id.clone();
            }
        }
        let tokens: Vec<String> = tips.iter().map(|t| self.token(t)).collect();
        tokens.join(",")
    }
}

/// 札から画像の並びへ（同梱のホースは複数、それ以外は 1 枚）。`load` は取り込んだ画像（指紋）を読む。
fn resolve(
    token: &str,
    load: &mut dyn FnMut(&str) -> Result<Arc<BrushTip>, StoreError>,
) -> Result<Vec<Arc<BrushTip>>, StoreError> {
    if let Some(hash) = token.strip_prefix(IMAGE_PREFIX) {
        if !images::is_fingerprint(hash) {
            return Err(StoreError::UnknownTip(token.chars().take(32).collect()));
        }
        return Ok(vec![load(hash)?]);
    }
    if token.starts_with(bundled::ID_PREFIX) {
        let b = krita()
            .brushes
            .iter()
            .find(|b| b.id == token)
            .ok_or_else(|| StoreError::UnknownTip(token.chars().take(64).collect()))?;
        return Ok(match &b.brush.tip.image {
            Some(image) => vec![image.clone()],
            None => b.brush.tip.images.clone(),
        });
    }
    builtin_tip(token)
        .map(|t| vec![t])
        .ok_or_else(|| StoreError::UnknownTip(token.chars().take(64).collect()))
}

struct Writer(String);

impl Writer {
    fn line(&mut self, key: &str, value: impl std::fmt::Display) {
        self.0.push_str(&format!("{key}={value}\n"));
    }
    fn bool(&mut self, key: &str, value: bool) {
        self.line(key, value as u8);
    }
    /// 画面の精度（f32）で持つ値。
    fn single(&mut self, key: &str, value: f64) {
        self.line(key, value as f32);
    }
}

/// 書き出した結果: ブラシの文と、その文が指す取り込んだ画像（指紋と画像。先に置いてから文を置く）。
#[derive(Debug)]
pub struct Encoded {
    pub text: String,
    pub images: Vec<(String, Arc<BrushTip>)>,
}

/// ブラシを書き出す（`brush` は正規の形でなくても、画面が持たない項目は書かない）。
pub fn encode(user: &UserBrush) -> Result<Encoded, StoreError> {
    let b = canonical(&user.brush);
    let assist = carried_assist(user.assist);
    let mut pending = Pending::default();
    let v9 = needs_v9(&b, assist);
    let v8 = needs_v8(&b, assist) || v9;
    let v7 = needs_v7(&b) || v8;
    let mut w = Writer(format!(
        "{}\n",
        header_for(&b, assist.is_some(), v7, v8, v9)
    ));
    write_base(&mut w, user, &b, v7);
    write_tip_and_jitter(&mut w, &mut pending, &b);
    write_texture_and_dual(&mut w, &mut pending, &b);
    write_color_and_controls(&mut w, &b, v7);
    if v8 {
        write_water_edge(&mut w, &b);
        write_color_change(&mut w, &b);
        write_spray(&mut w, &b);
        write_dual_v8(&mut w, &mut pending, &b);
        write_reference_lines(&mut w, &b);
    }
    if v7 {
        write_influences(&mut w, &b);
    } else {
        write_pressure_responses(&mut w, &b);
    }
    // 色の混ぜ（版 3。混ぜ方が切のブラシは書かない）
    if uses_mix(&b) {
        write_mix(&mut w, &b, v7);
    }
    // 入り抜き・手ぶれ補正（版 4。持たないブラシは書かない）
    if let Some(a) = assist {
        w.line("assist.stabilizer", a.stabilizer);
        w.line("assist.taper_in", a.taper_in);
        w.line("assist.taper_out", a.taper_out);
        // 入り抜きを掛ける項目と最小値（バージョン 8。既定の大きさだけ・最小値 0 は書かない）
        if v8 && !a.taper_targets.is_default() {
            write_taper_targets(&mut w, &a.taper_targets);
        }
        // 手ぶれ補正の速度による調整・はらい・後補正（バージョン 9。既定は書かない）
        if v9 {
            write_correction(&mut w, &a);
        }
    }
    // バージョン 9 の項目（使うブラシだけ書く）
    if v9 {
        write_v9(&mut w, &b);
    }
    write_effect(&mut w, &b.effect);
    if let Some(meta) = user.import.as_ref().map(ImportMeta::normalized) {
        write_import(&mut w, &meta);
    }
    Ok(Encoded {
        text: w.0,
        images: pending.images,
    })
}

/// 書き出すファイルの版（使う項目が一番新しい版）。
fn header_for(b: &Brush, has_assist: bool, v7: bool, v8: bool, v9: bool) -> &'static str {
    if v9 {
        HEADER_V9
    } else if v8 {
        HEADER_V8
    } else if v7 {
        HEADER_V7
    } else if b.controls.min_one_pixel {
        HEADER_V6
    } else if b.base.anti_alias != AntiAlias::None {
        HEADER_V5
    } else if has_assist {
        HEADER_V4
    } else if uses_mix(b) {
        HEADER_V3
    } else if uses_pressure_response(b) {
        HEADER_V2
    } else {
        HEADER
    }
}

/// 入り抜きを掛ける項目と最小値（`assist.taper.<項目>` を 8 項目とも。掛けない項目は `off`）。
fn write_taper_targets(w: &mut Writer, targets: &TaperTargets) {
    for item in Item::ALL {
        let key = format!("assist.taper.{}", item.id());
        match targets.min(item) {
            Some(min) => w.line(&key, min),
            None => w.line(&key, "off"),
        }
    }
}

/// 名前・グループ・基本の数値（版 1〜6 は筆圧の切り替えも）・縁のアンチエイリアス。
fn write_base(w: &mut Writer, user: &UserBrush, b: &Brush, v7: bool) {
    let name: String = user.name.chars().take(MAX_NAME_CHARS).collect();
    w.line("name", name.replace(['\n', '\r'], " "));
    w.line("group", user.group.id());
    w.single("radius", b.base.radius);
    w.single("hardness", b.base.hardness);
    w.single("spacing", b.base.spacing);
    w.single("opacity", b.base.opacity);
    w.single("flow", b.base.flow);
    if !v7 {
        let inf = &b.influences;
        w.bool("pressure_size", inf.size.pressure.on);
        w.bool("pressure_opacity", inf.opacity.pressure.on);
        w.bool("pressure_flow", inf.flow.pressure.on);
    }
    // 縁のアンチエイリアス（版 5。なし のブラシは書かない）
    if b.base.anti_alias != AntiAlias::None {
        w.line("anti_alias", b.base.anti_alias.id());
    }
}

/// 筆先（`tip.*`）とばらつき（`jitter.*`）。
fn write_tip_and_jitter(w: &mut Writer, pending: &mut Pending, b: &Brush) {
    let t = &b.tip;
    match &t.image {
        Some(image) => w.line("tip.image", pending.token(image)),
        None => w.line("tip.image", "none"),
    }
    if t.images.is_empty() {
        w.line("tip.images", "none");
    } else {
        w.line("tip.images", pending.list(&t.images));
    }
    w.line("tip.selection", selection_id(t.selection));
    w.line("tip.angle", t.angle);
    w.line("tip.roundness", t.roundness);
    w.bool("tip.follow", t.follow_direction);
    w.bool("tip.flip_x", flip_keys(t.flip_x).0);
    w.bool("tip.flip_y", flip_keys(t.flip_y).0);
    // バージョン 8 の項目（使うブラシだけ書く）
    if let Some(id) = flip_keys(t.flip_x).1 {
        w.line("tip.flip_x_rule", id);
    }
    if let Some(id) = flip_keys(t.flip_y).1 {
        w.line("tip.flip_y_rule", id);
    }
    if t.darken_overlap {
        w.bool("tip.darken", true);
    }
    let j = &b.jitter;
    w.line("jitter.size", j.size);
    w.line("jitter.angle", j.angle);
    w.line("jitter.roundness", j.roundness);
    w.line("jitter.opacity", j.opacity);
    w.line("jitter.flow", j.flow);
    w.line("jitter.scatter", j.scatter);
    w.line("jitter.count", j.count);
}

/// 紙の質感（`texture*`）とデュアルブラシ（`dual*`）。持たなければ書かない。
fn write_texture_and_dual(w: &mut Writer, pending: &mut Pending, b: &Brush) {
    if let Some(tex) = &b.texture {
        w.line("texture", pending.token(&tex.image));
        w.line("texture.depth", tex.depth);
        w.line("texture.scale", tex.scale);
        w.line("texture.mode", mode_id(tex.mode));
        if tex.angle != 0.0 {
            w.line("texture.angle", tex.angle);
        }
    }
    if let Some(d) = &b.dual {
        w.line("dual", 1);
        match &d.tip {
            Some(image) => w.line("dual.tip", pending.token(image)),
            None => w.line("dual.tip", "none"),
        }
        w.line("dual.radius", d.radius);
        w.line("dual.hardness", d.hardness);
        w.line("dual.spacing", d.spacing);
        w.line("dual.angle", d.angle);
        w.line("dual.roundness", d.roundness);
        w.line("dual.scatter", d.scatter);
        w.line("dual.count", d.count);
        w.line("dual.mode", dual_mode_id(d.mode));
    }
}

/// 色のゆらぎ（`color.*`）と操作（`controls.*`。版 1〜6 は傾き・速さの切り替えも）。
fn write_color_and_controls(w: &mut Writer, b: &Brush, v7: bool) {
    let c = &b.color;
    w.line("color.fg_bg", c.foreground_background);
    w.line("color.hue", c.hue);
    w.line("color.saturation", c.saturation);
    w.line("color.brightness", c.brightness);
    w.line("color.purity", c.purity);
    w.bool("color.per_tip", c.per_tip);
    let k = &b.controls;
    let inf = &b.influences;
    w.line("controls.fade_size", k.fade_size);
    w.line("controls.fade_opacity", k.fade_opacity);
    w.line("controls.fade_flow", k.fade_flow);
    if !v7 {
        w.bool("controls.tilt_size", inf.size.tilt.on);
        w.bool("controls.tilt_opacity", inf.opacity.tilt.on);
        w.bool("controls.tilt_flow", inf.flow.tilt.on);
    }
    w.bool("controls.tilt_angle", k.tilt_angle);
    w.bool("controls.rotation_angle", k.rotation_angle);
    if !v7 {
        w.bool("controls.speed_size", inf.size.speed.on);
        w.bool("controls.speed_opacity", inf.opacity.speed.on);
        w.bool("controls.speed_flow", inf.flow.speed.on);
    }
    w.line("controls.speed_max", inf.speed_max);
    // 最低 1 ピクセル（版 6。切は書かない）
    if k.min_one_pixel {
        w.bool("controls.min_one_pixel", true);
    }
}

/// 色の変化（バージョン 8。`color.tip.*`・`color.sub_mix`・`color.stroke.*`・`color.target`。切・0・メインは書かない）。
fn write_color_change(w: &mut Writer, b: &Brush) {
    let c = &b.color;
    if let Some(t) = &c.tip {
        w.single("color.tip.hue", t.hue);
        w.single("color.tip.saturation", t.saturation);
        w.single("color.tip.value", t.value);
    }
    if c.sub_mix != 0.0 {
        w.single("color.sub_mix", c.sub_mix);
    }
    if let Some(s) = &c.stroke {
        w.single("color.stroke.hue", s.hue);
        w.single("color.stroke.saturation", s.saturation);
        w.single("color.stroke.value", s.value);
        w.single("color.stroke.sub_mix", s.sub_mix);
    }
    if c.target != ColorTarget::Main {
        w.line("color.target", c.target.id());
    }
}

/// 水彩境界（バージョン 8 の `water_edge.*`。ドラッグ後に処理が切・ぼかし幅 0 は書かない）。水彩境界の無いブラシは何も書かない。
fn write_water_edge(w: &mut Writer, b: &Brush) {
    let Some(e) = &b.water_edge else {
        return;
    };
    w.single("water_edge.width", e.width);
    w.single("water_edge.opacity", e.opacity);
    w.single("water_edge.darkness", e.darkness);
    if e.after_stroke {
        w.bool("water_edge.after_stroke", true);
    }
    if e.blur != 0.0 {
        w.single("water_edge.blur", e.blur);
    }
}

/// 散布効果（バージョン 8。`spray.*`。無いブラシは書かない。粒子サイズと粒子密度はいつも書き、ほかは既定（切・0・なし）なら書かない）。
fn write_spray(w: &mut Writer, b: &Brush) {
    if let Some(s) = &b.spray {
        write_spray_keys(w, "spray", s);
    }
}

/// はみ出し防止（`refer.*`。切のブラシは書かない）。
fn write_reference_lines(w: &mut Writer, b: &Brush) {
    let l = &b.reference_lines;
    if !l.enabled {
        return;
    }
    w.bool("refer.on", true);
    w.single("refer.margin", l.margin);
    if l.expand {
        w.bool("refer.expand", true);
    }
    w.single("refer.amount", l.amount);
    w.line("refer.mode", expand_mode_id(l.mode));
}

fn expand_mode_id(mode: ExpandMode) -> &'static str {
    match mode {
        ExpandMode::Square => "square",
        ExpandMode::Round => "round",
        ExpandMode::Darkest => "darkest",
    }
}

/// 散布効果の鍵（`<prefix>.size` など。主は `spray`、2 つ目は `dual.spray`）。
fn write_spray_keys(w: &mut Writer, prefix: &str, s: &Spray) {
    let key = |name: &str| format!("{prefix}.{name}");
    w.single(&key("size"), s.size);
    if s.link_size {
        w.bool(&key("link_size"), true);
    }
    w.single(&key("density"), s.density);
    if s.bias != 0.0 {
        w.single(&key("bias"), s.bias);
    }
    if s.angle != 0.0 {
        w.single(&key("angle"), s.angle);
    }
    if s.direction != SprayDirection::None {
        w.line(&key("direction"), s.direction.id());
    }
    if let Some(r) = s.random_angle {
        w.single(&key("random_angle"), r);
    }
}

/// デュアルブラシのバージョン 8 の項目（`dual.*`。サイズの連動・濃度・2 つ目のアンチエイリアス・向きの足し・複数の筆先と選び方・反転・
/// 比較暗・紙の質感・散布効果）。既定（切・1・主と同じ・0・空・ランダム・なし）は書かない。
fn write_dual_v8(w: &mut Writer, pending: &mut Pending, b: &Brush) {
    let Some(d) = &b.dual else {
        return;
    };
    write_dual_tips(w, pending, d);
    if d.link_size {
        w.bool("dual.link_size", true);
    }
    if d.flow != 1.0 {
        w.single("dual.flow", d.flow);
    }
    if let Some(level) = d.anti_alias {
        w.line("dual.anti_alias", level.id());
    }
    for (key, on) in [
        ("dual.angle_tilt", d.angle_tilt),
        ("dual.angle_rotation", d.angle_rotation),
        ("dual.angle_line", d.angle_line),
    ] {
        if on {
            w.bool(key, true);
        }
    }
    if d.angle_random != 0.0 {
        w.single("dual.angle_random", d.angle_random);
    }
    if let Some(tex) = &d.texture {
        w.line("dual.texture", pending.token(&tex.image));
        w.single("dual.texture.depth", tex.depth);
        w.single("dual.texture.scale", tex.scale);
        w.line("dual.texture.mode", mode_id(tex.mode));
        if tex.angle != 0.0 {
            w.single("dual.texture.angle", tex.angle);
        }
    }
    if let Some(s) = &d.spray {
        write_spray_keys(w, "dual.spray", s);
    }
}

/// 2 つ目の複数の筆先と選び方・反転・比較暗（主の `tip.*` と同じ値の名前）。
fn write_dual_tips(w: &mut Writer, pending: &mut Pending, d: &DualBrush) {
    if !d.tips.is_empty() {
        w.line("dual.tips", pending.list(&d.tips));
    }
    if d.selection != TipSelection::Random {
        w.line("dual.selection", selection_id(d.selection));
    }
    for (key, rule) in [("dual.flip_x", d.flip_x), ("dual.flip_y", d.flip_y)] {
        if flip_keys(rule).0 {
            w.bool(key, true);
        }
    }
    for (key, rule) in [
        ("dual.flip_x_rule", d.flip_x),
        ("dual.flip_y_rule", d.flip_y),
    ] {
        if let Some(id) = flip_keys(rule).1 {
            w.line(key, id);
        }
    }
    if d.darken_overlap {
        w.bool("dual.darken", true);
    }
}

/// 影響元（バージョン 7。使わない入力・既定の最小値と曲線は書かない。色と散布とデュアルの項目はバージョン 8）。
fn write_influences(w: &mut Writer, b: &Brush) {
    let item_keys = Item::ALL
        .into_iter()
        .map(|i| (i.id(), b.influences.get(i)))
        .chain(
            ColorItem::ALL
                .into_iter()
                .map(|i| (i.id(), b.influences.color(i))),
        )
        .chain(
            SprayItem::ALL
                .into_iter()
                .map(|i| (i.id(), b.influences.spray(i))),
        )
        .chain(
            DualItem::ALL
                .into_iter()
                .map(|i| (i.id(), b.influences.dual(i))),
        );
    for (id, influence) in item_keys {
        for input in Input::ALL {
            let u = influence.input(input);
            let key = format!("influence.{id}.{}", input.id());
            if u.on {
                w.bool(&format!("{key}.on"), true);
            }
            if u.response.min() != 0.0 {
                w.single(&format!("{key}.min"), u.response.min());
            }
            if !u.response.curve().is_empty() {
                w.line(&format!("{key}.curve"), curve_text(u.response.curve()));
            }
            // 傾きの最大値（バージョン 9。100% は書かない）
            if input == Input::Tilt && u.response.max() != 1.0 {
                w.single(&format!("{key}.max"), u.response.max());
            }
        }
    }
}

/// バージョン 9 の項目: 画面上のサイズで指定・ツールプロパティに出す行の目の印（`rows.shown`。行の名前のコンマ区切り。1 つも出さないときは空）・
/// 連続吹き付け（`tip.continuous`）・リボン（`tip.ribbon`）。切の項目は書かない。
fn write_v9(w: &mut Writer, b: &Brush) {
    if b.controls.size_by_screen {
        w.bool("controls.size_by_screen", true);
    }
    if b.tip.continuous {
        w.bool("tip.continuous", true);
    }
    if b.tip.ribbon {
        w.bool("tip.ribbon", true);
    }
    if let Some(rows) = &b.shown_rows {
        w.line("rows.shown", rows.join(","));
    }
}

/// バージョン 9 の補正の項目: 手ぶれ補正の速度による調整（`assist.stabilizer_speed`。`fast` すばやく描いたときに弱く補正・`slow` ゆっくり
/// 描いたときに補正）・はらい（`assist.sweep`。0〜1）・後補正（`assist.post`・`.strength`・`.by_speed`・`.by_view_scale`）。既定の項目は書かない
/// （後補正は、4 つの値のどれかが既定でなければ 4 つとも書く）。
fn write_correction(w: &mut Writer, a: &StrokeAssist) {
    if let Some(kind) = a.stabilizer_speed {
        w.line("assist.stabilizer_speed", stabilizer_speed_id(kind));
    }
    if a.sweep > 0.0 {
        w.line("assist.sweep", a.sweep);
    }
    if !a.post.is_default_setting() {
        w.bool("assist.post", a.post.on);
        w.line("assist.post.strength", a.post.strength);
        w.bool("assist.post.by_speed", a.post.by_speed);
        w.bool("assist.post.by_view_scale", a.post.by_view_scale);
    }
}

fn stabilizer_speed_id(kind: StabilizerSpeed) -> &'static str {
    match kind {
        StabilizerSpeed::WeakenWhenFast => "fast",
        StabilizerSpeed::SlowOnly => "slow",
    }
}

/// 筆圧の応え（版 2。既定の項目は書かない）。
fn write_pressure_responses(w: &mut Writer, b: &Brush) {
    if b.influences.hardness.pressure.on {
        w.bool("controls.pressure_hardness", true);
    }
    for (name, r) in pressure_items(b) {
        if r.min() != 0.0 {
            w.single(&format!("pressure.{name}.min"), r.min());
        }
        if !r.curve().is_empty() {
            w.line(&format!("pressure.{name}.curve"), curve_text(r.curve()));
        }
    }
}

/// 色の混ぜ（`mix.*`）。絵の具の量・濃さの筆圧は版 3〜6 の鍵で書き、版 7 は影響元の項目に書いた。
fn write_mix(w: &mut Writer, b: &Brush, v7: bool) {
    let m = &b.mix;
    w.line("mix.mode", mix_mode_id(m.mode));
    w.single("mix.paint", m.paint);
    w.single("mix.density", m.density);
    w.single("mix.stretch", m.stretch);
    w.line("mix.ground", mix_ground_id(m.ground));
    // バージョン 8 の項目（既定は書かない）
    if m.space != MixSpace::Standard {
        w.line("mix.space", mix_space_id(m.space));
    }
    if m.correction != 0 {
        w.line("mix.correction", m.correction);
    }
    match m.blur {
        MixBlur::Auto => {}
        MixBlur::Fixed(px) => w.single("mix.blur", px),
        MixBlur::Linked => w.line("mix.blur", "linked"),
    }
    if m.load != 1.0 {
        w.single("mix.load", m.load);
    }
    for (name, on, r) in mix_pressure_items(b).into_iter().filter(|_| !v7) {
        if on {
            w.bool(&format!("mix.{name}.pressure"), true);
        }
        if r.min() != 0.0 {
            w.single(&format!("mix.{name}.min"), r.min());
        }
        if !r.curve().is_empty() {
            w.line(&format!("mix.{name}.curve"), curve_text(r.curve()));
        }
    }
}

/// 効果（`effect*`）。
fn write_effect(w: &mut Writer, effect: &BrushEffect) {
    match *effect {
        BrushEffect::Paint => w.line("effect", "paint"),
        BrushEffect::Blur { radius } => {
            w.line("effect", "blur");
            w.line("effect.radius", radius);
        }
        BrushEffect::Smudge { strength } => {
            w.line("effect", "smudge");
            w.line("effect.strength", strength);
        }
        BrushEffect::Clone { offset } => {
            w.line("effect", "clone");
            w.line("effect.x", offset.x);
            w.line("effect.y", offset.y);
        }
    }
}

/// 取り込んだブラシの出どころと、表せなかった項目の印（`import.*`）。
fn write_import(w: &mut Writer, meta: &ImportMeta) {
    w.line(
        "import.source",
        meta.source.replace(|c: char| c.is_control(), " "),
    );
    if meta.pattern {
        w.bool("import.pattern", true);
    }
    if !meta.gaps.is_empty() {
        let ids: Vec<&str> = meta.gaps.iter().map(|g| g.id()).collect();
        w.line("import.gaps", ids.join(","));
    }
    if !meta.mapped.is_empty() {
        let ids: Vec<&str> = meta
            .mapped
            .iter()
            .map(|m| super::gaps::mapped_id(*m))
            .collect();
        w.line("import.mapped", ids.join(","));
    }
}

/// 項目を取り出しながら読む（取り出さなかった項目は最後に「知らない項目」として断る）。
struct Reader {
    map: HashMap<String, String>,
}

impl Reader {
    fn take(&mut self, key: &str) -> Option<String> {
        self.map.remove(key)
    }
    fn parse<T: std::str::FromStr>(&mut self, key: &str, default: T) -> Result<T, StoreError> {
        match self.take(key) {
            None => Ok(default),
            Some(v) => v.parse().map_err(|_| StoreError::BadValue(key.into())),
        }
    }
    /// 有限の f64。
    fn float(&mut self, key: &str, default: f64) -> Result<f64, StoreError> {
        let v: f64 = self.parse(key, default)?;
        if v.is_finite() {
            Ok(v)
        } else {
            Err(StoreError::BadValue(key.into()))
        }
    }
    /// 画面の精度（f32）で書いた値。
    fn single(&mut self, key: &str, default: f64) -> Result<f64, StoreError> {
        let v: f32 = self.parse(key, default as f32)?;
        if v.is_finite() {
            Ok(v as f64)
        } else {
            Err(StoreError::BadValue(key.into()))
        }
    }
    fn bool(&mut self, key: &str, default: bool) -> Result<bool, StoreError> {
        match self.take(key).as_deref() {
            None => Ok(default),
            Some("1") => Ok(true),
            Some("0") => Ok(false),
            Some(_) => Err(StoreError::BadValue(key.into())),
        }
    }
    /// 画像 1 枚の札（1 枚に決まらない札は値が読めない）。
    fn tip(
        &mut self,
        key: &str,
        load: &mut dyn FnMut(&str) -> Result<Arc<BrushTip>, StoreError>,
    ) -> Result<Option<Arc<BrushTip>>, StoreError> {
        match self.take(key) {
            None => Ok(None),
            Some(token) if token == "none" => Ok(None),
            Some(token) => {
                let mut tips = resolve(&token, load)?;
                match (tips.pop(), tips.is_empty()) {
                    (Some(tip), true) => Ok(Some(tip)),
                    _ => Err(StoreError::BadValue(key.into())),
                }
            }
        }
    }
}

/// 版 2 の筆圧の応えの項目（ファイルの名前と応え）。
fn pressure_items(b: &Brush) -> [(&'static str, &InputResponse); 4] {
    let i = &b.influences;
    [
        ("size", &i.size.pressure.response),
        ("opacity", &i.opacity.pressure.response),
        ("flow", &i.flow.pressure.response),
        ("hardness", &i.hardness.pressure.response),
    ]
}

/// 筆圧の応え（最小値・曲線・硬さの切り替え）を 1 つでも使うか（使えば版 2 で書く）。
fn uses_pressure_response(b: &Brush) -> bool {
    b.influences.hardness.pressure.on || pressure_items(b).iter().any(|(_, r)| !r.is_identity())
}

/// 版 1〜6 の項目で書けない影響元を使うか（使えば版 7 で書く）。版 1〜6 が書けるのは、大きさ・不透明度・流量・硬さの筆圧（切り替えと
/// 最小値・曲線）、大きさ・不透明度・流量の傾き・速度の切り替え（応えは直線）、混ぜるブラシの絵の具の量・濃さの筆圧だけ。`b` は正規の形
/// （混ぜないブラシの絵の具の影響元は既定）。
fn needs_v7(b: &Brush) -> bool {
    let i = &b.influences;
    let switch_only = |u: &InputUse| u.response.is_identity();
    let scalar = [&i.size, &i.opacity, &i.flow]
        .into_iter()
        .any(|f| !switch_only(&f.tilt) || !switch_only(&f.speed) || !f.random.is_default());
    let pressure_only =
        |f: &Influence| f.tilt.is_default() && f.speed.is_default() && f.random.is_default();
    scalar
        || !pressure_only(&i.hardness)
        || !i.roundness.is_default()
        || !i.texture_density.is_default()
        || !pressure_only(&i.mix_paint)
        || !pressure_only(&i.mix_density)
}

/// バージョン 7 までの項目で書けない物を使うか（使えばバージョン 8 で書く）。入り抜きの影響先が既定（大きさだけ・最小値 0）でないブラシと、
/// 筆先の繰り返し方法・反転のしかた・先端同士の比較暗・質感の回転を使うブラシ。バージョン 8 にする条件は、ここに `||` で足す。
fn needs_v8(b: &Brush, assist: Option<StrokeAssist>) -> bool {
    b.water_edge.is_some()
        || assist.is_some_and(|a| !a.taper_targets.is_default())
        || b.reference_lines.enabled
        || uses_tip_rules(b)
        || uses_color_change(b)
        || uses_spray(b)
        || uses_dual_v8(b)
        || uses_mix_v8(b)
}

/// 色の混ぜのバージョン 8 の項目（重ねる方式・知覚的な混ぜ・輝度の補正・にじむ強さの固定値・筆の初めの絵の具の量）を使うか。混ぜ方が切なら、
/// 使っていない（`canonical` が既定へそろえる）。
fn uses_mix_v8(b: &Brush) -> bool {
    let m = &b.mix;
    m.is_active()
        && (m.mode == MixMode::Layer
            || m.space != MixSpace::Standard
            || m.correction != 0
            || m.blur != MixBlur::Auto
            || m.load != 1.0)
}

/// バージョン 8 までの項目で書けない物を使うか（使えばバージョン 9 で書く）: 目の印が初めの形でない・画面上のサイズで指定・傾きの最大値が 100% でない・
/// ブラシが持つ補正が速度による調整・はらい・後補正を使う・連続吹き付け・リボン。`b` は正規の形（目の印は初めの形なら None）。バージョン 9 にする条件は、ここに `||` で足す。
fn needs_v9(b: &Brush, assist: Option<StrokeAssist>) -> bool {
    b.shown_rows.is_some()
        || b.controls.size_by_screen
        || uses_tilt_max(b)
        || assist.is_some_and(|a| a.uses_correction())
        || b.tip.continuous
        || b.tip.ribbon
}

/// どれかの項目の傾きの最大値が 100% でないか。
fn uses_tilt_max(b: &Brush) -> bool {
    let i = &b.influences;
    let tilt = |f: &Influence| f.tilt.response.max() != 1.0;
    Item::ALL.into_iter().any(|x| tilt(i.get(x)))
        || ColorItem::ALL.into_iter().any(|x| tilt(i.color(x)))
        || SprayItem::ALL.into_iter().any(|x| tilt(i.spray(x)))
        || DualItem::ALL.into_iter().any(|x| tilt(i.dual(x)))
}

/// デュアルブラシのバージョン 8 の項目（足したモード・サイズの連動・濃度・2 つ目のアンチエイリアス・向きの足し・複数の筆先と選び方・反転・
/// 比較暗・紙の質感・散布効果と、デュアルの項目の影響元）を使うか。
fn uses_dual_v8(b: &Brush) -> bool {
    b.dual.as_ref().is_some_and(|d| {
        d.mode.is_extended()
            || d.link_size
            || d.flow != 1.0
            || d.anti_alias.is_some()
            || d.angle_tilt
            || d.angle_rotation
            || d.angle_line
            || d.angle_random != 0.0
            || uses_dual_tips_texture_spray(d)
    }) || DualItem::ALL
        .into_iter()
        .any(|i| !b.influences.dual(i).is_default())
}

/// 2 つ目の複数の筆先・選び方・反転・比較暗・紙の質感・散布効果を使うか。
fn uses_dual_tips_texture_spray(d: &DualBrush) -> bool {
    !d.tips.is_empty()
        || d.selection != TipSelection::Random
        || d.flip_x != FlipRule::Off
        || d.flip_y != FlipRule::Off
        || d.darken_overlap
        || d.texture.is_some()
        || d.spray.is_some()
}

/// 散布効果（と、散布の項目の影響元）を使うか。
fn uses_spray(b: &Brush) -> bool {
    b.spray.is_some()
        || SprayItem::ALL
            .into_iter()
            .any(|i| !b.influences.spray(i).is_default())
}

/// 色の変化（先端・サブ描画色混合率・ストロークごと・変化対象と、色の項目の影響元）を使うか。
fn uses_color_change(b: &Brush) -> bool {
    let c = &b.color;
    c.tip.is_some()
        || c.sub_mix != 0.0
        || c.stroke.is_some()
        || c.target != ColorTarget::Main
        || ColorItem::ALL
            .into_iter()
            .any(|i| !b.influences.color(i).is_default())
}

/// 筆先の繰り返し方法（バージョン 1〜7 が書ける乱数・順だけでない）・反転のしかた・先端同士の比較暗・質感の回転を使うか。
fn uses_tip_rules(b: &Brush) -> bool {
    let t = &b.tip;
    !matches!(t.selection, TipSelection::Random | TipSelection::Sequential)
        || flip_keys(t.flip_x).1.is_some()
        || flip_keys(t.flip_y).1.is_some()
        || t.darken_overlap
        || b.texture.as_ref().is_some_and(|tex| tex.angle != 0.0)
}

/// 筆先の繰り返し方法のファイルに書く名前（`random`・`sequential` はバージョン 1〜7 の値）。
fn selection_id(selection: TipSelection) -> &'static str {
    match selection {
        TipSelection::Random => "random",
        TipSelection::Sequential => "sequential",
        TipSelection::PingPong => "pingpong",
        TipSelection::Hold => "hold",
        TipSelection::Once => "once",
        TipSelection::Shuffle => "shuffle",
    }
}

/// 繰り返し方法の名前（バージョン 8 の値をすべて読む。2 つ目の筆先の値はバージョン 8 にしか無い）。
fn selection(id: &str) -> Option<TipSelection> {
    [
        TipSelection::Random,
        TipSelection::Sequential,
        TipSelection::PingPong,
        TipSelection::Hold,
        TipSelection::Once,
        TipSelection::Shuffle,
    ]
    .into_iter()
    .find(|s| selection_id(*s) == id)
}

/// 反転のしかたを、ファイルの 2 つの鍵（`…flip_x` の旗と `…flip_x_rule` の名前）へ分ける。いつも反転は旗（バージョン 1 から）、ランダムと
/// 折り返し時はバージョン 8 の規則の名前。反転のしかたは 1 つの列挙で持つので、旗と規則が同時に立つ書き方は書かない。
fn flip_keys(rule: FlipRule) -> (bool, Option<&'static str>) {
    match rule {
        FlipRule::Off => (false, None),
        FlipRule::On => (true, None),
        FlipRule::Random => (false, Some("random")),
        FlipRule::OnFold => (false, Some("fold")),
    }
}

/// ファイルの 2 つの鍵から反転のしかたを読む（`rule` は規則の名前。`fixed` と、鍵が無いときは旗に従う。規則があれば規則を優先する:
/// 旗と規則が両方ある前の書き方でも、ランダム・折り返し時のとき旗は見なかった）。
fn flip_from_keys(flag: bool, rule: Option<&str>) -> Option<FlipRule> {
    match rule {
        None | Some("fixed") => Some(if flag { FlipRule::On } else { FlipRule::Off }),
        Some("random") => Some(FlipRule::Random),
        Some("fold") => Some(FlipRule::OnFold),
        Some(_) => None,
    }
}

/// 色の混ぜを使うか（使えば版 3 で書く）。混ぜ方が切なら、ほかの値が既定でなくても使っていない（`canonical` が既定へそろえる）。
fn uses_mix(b: &Brush) -> bool {
    b.mix.is_active()
}

fn mix_mode_id(mode: MixMode) -> &'static str {
    match mode {
        MixMode::Off => "off",
        MixMode::Mix => "mix",
        MixMode::Smear => "smear",
        MixMode::Layer => "layer",
    }
}

fn mix_space_id(space: MixSpace) -> &'static str {
    match space {
        MixSpace::Standard => "standard",
        MixSpace::Perceptual => "perceptual",
    }
}

fn mix_ground_id(ground: MixGround) -> &'static str {
    match ground {
        MixGround::Layer => "layer",
        MixGround::Composite => "composite",
    }
}

/// 色の混ぜの筆圧の項目（版 3 のファイルの名前・筆圧で変えるか・応え）。
fn mix_pressure_items(b: &Brush) -> [(&'static str, bool, &InputResponse); 2] {
    let i = &b.influences;
    [
        (
            "paint",
            i.mix_paint.pressure.on,
            &i.mix_paint.pressure.response,
        ),
        (
            "density",
            i.mix_density.pressure.on,
            &i.mix_density.pressure.response,
        ),
    ]
}

/// 曲線の点を `x:y,x:y,…`（画面の精度 f32 の最短の表記）にする。
pub(crate) fn curve_text(points: &[CurvePoint]) -> String {
    let parts: Vec<String> = points
        .iter()
        .map(|p| format!("{}:{}", p.x as f32, p.y as f32))
        .collect();
    parts.join(",")
}

/// `x:y,x:y,…` を読む（f32 で書いた値。形が違えば None）。点の数は上限（16）の 1 つ上まで数え、多すぎる曲線は呼び手の検査が断る。
pub(crate) fn parse_curve(text: &str) -> Option<Vec<CurvePoint>> {
    let mut points = Vec::new();
    for part in text.split(',').take(MAX_CURVE_POINTS + 1) {
        let (x, y) = part.split_once(':')?;
        let (x, y): (f32, f32) = (x.parse().ok()?, y.parse().ok()?);
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        points.push(CurvePoint {
            x: x as f64,
            y: y as f64,
        });
    }
    Some(points)
}

fn texture_mode(id: &str) -> Option<TextureMode> {
    TextureMode::ALL.into_iter().find(|m| mode_id(*m) == id)
}

/// 保存の名前のモード。足したモード（[`DualBrushMode::EXTENDED`]）はバージョン 8 の値（バージョン 7 までのファイルにあれば None）。
fn dual_mode(id: &str, version: u32) -> Option<DualBrushMode> {
    DualBrushMode::EVERY
        .into_iter()
        .filter(|m| version >= 8 || !m.is_extended())
        .find(|m| dual_mode_id(*m) == id)
}

/// 読んだブラシ 1 つ（ブラシは正規の形）。
#[derive(Clone, Debug, PartialEq)]
pub struct Decoded {
    pub name: String,
    pub group: Group,
    pub brush: Brush,
    pub import: Option<ImportMeta>,
    /// 入り抜き・手ぶれ補正を持つブラシの値（版 4）。
    pub assist: Option<StrokeAssist>,
}

/// ファイルの中身から、名前・グループ・ブラシ（正規の形）を読む。取り込んだ画像（`img:`）は読めない（`decode_user`）。
pub fn decode(text: &str) -> Result<(String, Group, Brush), StoreError> {
    let d = decode_user(text, &mut |hash| {
        Err(StoreError::UnknownTip(format!(
            "{IMAGE_PREFIX}{}",
            hash.chars().take(8).collect::<String>()
        )))
    })?;
    Ok((d.name, d.group, d.brush))
}

/// ファイルの中身から読む。取り込んだ画像は `load`（指紋 → 画像）で読む。
pub fn decode_user(
    text: &str,
    load: &mut dyn FnMut(&str) -> Result<Arc<BrushTip>, StoreError>,
) -> Result<Decoded, StoreError> {
    let (version, mut r) = split_file(text)?;
    let name = r.take("name").ok_or(StoreError::BadValue("name".into()))?;
    let name = super::clean_name(&name).ok_or(StoreError::BadValue("name".into()))?;
    let group = r
        .take("group")
        .and_then(|g| Group::from_id(&g))
        .ok_or(StoreError::BadValue("group".into()))?;
    let mut b = Brush::default();
    // 版 7 の影響元は、書いた項目だけ（無い入力は使わない）。版 1〜6 は今までの既定（筆圧で大きさと不透明度）から読む
    if version >= 7 {
        b.influences = Influences::none();
    }
    let legacy = version <= 6;
    read_base(&mut r, &mut b, version)?;
    read_tip_and_jitter(&mut r, &mut b, version, load)?;
    read_texture_and_dual(&mut r, &mut b, version, load)?;
    read_color_and_controls(&mut r, &mut b, version)?;
    // 色の変化はバージョン 8 の項目（バージョン 7 までのファイルにあれば、知らない項目として断る）
    if version >= 8 {
        read_water_edge(&mut r, &mut b)?;
        read_color_change(&mut r, &mut b)?;
        read_spray(&mut r, &mut b)?;
        read_reference_lines(&mut r, &mut b)?;
    }
    // 画面上のサイズで指定・目の印はバージョン 9 の項目（バージョン 8 までのファイルにあれば、知らない項目として断る）
    if version >= 9 {
        read_v9(&mut r, &mut b)?;
    }
    // 筆圧の応えは版 2〜6 の項目（版 1・7 のファイルにあれば、知らない項目として断る）
    if (2..=6).contains(&version) {
        read_pressure_responses(&mut r, &mut b)?;
    }
    // 影響元は版 7 の項目（版 6 までのファイルにあれば、知らない項目として断る）
    if version >= 7 {
        read_influences(&mut r, &mut b, version)?;
    }
    // 色の混ぜは版 3 の項目（版 1・2 のファイルにあれば、知らない項目として断る）。絵の具の量・濃さの筆圧は版 3〜6 の鍵
    if version >= 3 {
        b.mix = read_mix(&mut r, &mut b.influences, legacy, version >= 8)?;
    }
    // 入り抜き・手ぶれ補正は版 4 の項目（版 3 までのファイルにあれば、知らない項目として断る）。版 4 でも、1 つも無ければ持たない
    let assist = if version >= 4 {
        read_assist(&mut r, version)?
    } else {
        None
    };
    b.effect = read_effect(&mut r)?;
    let import = read_import(&mut r)?;
    if let Some(key) = r.map.keys().min() {
        return Err(StoreError::UnknownKey(key.clone()));
    }
    // 範囲（有限・0〜10000）は core の検査に任せる
    if let Some(a) = assist {
        b.assist = a;
    }
    b.validate().map_err(StoreError::Invalid)?;
    Ok(Decoded {
        name,
        group,
        brush: canonical(&b),
        import,
        assist: carried_assist(assist),
    })
}

/// 先頭の行から版を決め、残りの `key=value` の行を項目の表にする。
fn split_file(text: &str) -> Result<(u32, Reader), StoreError> {
    let mut lines = text.lines();
    let version = match lines.next() {
        Some(HEADER) => 1,
        Some(HEADER_V2) => 2,
        Some(HEADER_V3) => 3,
        Some(HEADER_V4) => 4,
        Some(HEADER_V5) => 5,
        Some(HEADER_V6) => 6,
        Some(HEADER_V7) => 7,
        Some(HEADER_V8) => 8,
        Some(HEADER_V9) => 9,
        Some(first) if first.starts_with("pigmentra-brush ") => {
            return Err(StoreError::NewerVersion(first.to_owned()))
        }
        _ => return Err(StoreError::NotABrush),
    };
    let mut map = HashMap::new();
    for (i, line) in lines.enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let (key, value) = line.split_once('=').ok_or(StoreError::Syntax(i + 2))?;
        if map.insert(key.to_owned(), value.to_owned()).is_some() {
            return Err(StoreError::DuplicateKey(key.to_owned()));
        }
    }
    Ok((version, Reader { map }))
}

/// 基本の数値・版 1〜6 の筆圧の切り替え・縁のアンチエイリアスを読む。
fn read_base(r: &mut Reader, b: &mut Brush, version: u32) -> Result<(), StoreError> {
    b.base.radius = r.single("radius", b.base.radius)?;
    b.base.hardness = r.single("hardness", b.base.hardness)?;
    b.base.spacing = r.single("spacing", b.base.spacing)?;
    b.base.opacity = r.single("opacity", b.base.opacity)?;
    b.base.flow = r.single("flow", b.base.flow)?;
    if version <= 6 {
        let i = &mut b.influences;
        i.size.pressure.on = r.bool("pressure_size", i.size.pressure.on)?;
        i.opacity.pressure.on = r.bool("pressure_opacity", i.opacity.pressure.on)?;
        i.flow.pressure.on = r.bool("pressure_flow", i.flow.pressure.on)?;
    }
    // 縁のアンチエイリアスは版 5 の項目（版 4 までのファイルにあれば、知らない項目として断る。無ければ なし）
    if version >= 5 {
        if let Some(id) = r.take("anti_alias") {
            b.base.anti_alias =
                AntiAlias::from_id(&id).ok_or(StoreError::BadValue("anti_alias".into()))?;
        }
    }
    Ok(())
}

/// 筆先（`tip.*`）とばらつき（`jitter.*`）を読む。
fn read_tip_and_jitter(
    r: &mut Reader,
    b: &mut Brush,
    version: u32,
    load: &mut dyn FnMut(&str) -> Result<Arc<BrushTip>, StoreError>,
) -> Result<(), StoreError> {
    b.tip.image = r.tip("tip.image", load)?;
    if let Some(list) = r.take("tip.images") {
        if list != "none" {
            for token in list.split(',') {
                b.tip.images.extend(resolve(token, load)?);
            }
        }
    }
    // 繰り返し方法の新しい値はバージョン 8 のもの（バージョン 7 までのファイルにあれば、値が読めないものとして断る）
    b.tip.selection = match r.take("tip.selection").as_deref() {
        None | Some("random") => TipSelection::Random,
        Some("sequential") => TipSelection::Sequential,
        Some("pingpong") if version >= 8 => TipSelection::PingPong,
        Some("hold") if version >= 8 => TipSelection::Hold,
        Some("once") if version >= 8 => TipSelection::Once,
        Some("shuffle") if version >= 8 => TipSelection::Shuffle,
        Some(_) => return Err(StoreError::BadValue("tip.selection".into())),
    };
    b.tip.angle = r.float("tip.angle", b.tip.angle)?;
    b.tip.roundness = r.float("tip.roundness", b.tip.roundness)?;
    b.tip.follow_direction = r.bool("tip.follow", b.tip.follow_direction)?;
    let flags = [r.bool("tip.flip_x", false)?, r.bool("tip.flip_y", false)?];
    let mut rules = [None, None];
    // 反転のしかた・先端同士の比較暗はバージョン 8 の項目（バージョン 7 までのファイルにあれば、知らない項目として断る）
    if version >= 8 {
        for (key, rule) in ["tip.flip_x_rule", "tip.flip_y_rule"]
            .into_iter()
            .zip(&mut rules)
        {
            *rule = r.take(key).map(|id| (key, id));
        }
        b.tip.darken_overlap = r.bool("tip.darken", false)?;
    }
    for ((flag, rule), slot) in flags
        .into_iter()
        .zip(rules)
        .zip([&mut b.tip.flip_x, &mut b.tip.flip_y])
    {
        let name = rule.as_ref().map(|(_, id)| id.as_str());
        *slot = flip_from_keys(flag, name).ok_or_else(|| {
            StoreError::BadValue(rule.as_ref().map_or_else(String::new, |(k, _)| (*k).into()))
        })?;
    }
    b.jitter.size = r.float("jitter.size", b.jitter.size)?;
    b.jitter.angle = r.float("jitter.angle", b.jitter.angle)?;
    b.jitter.roundness = r.float("jitter.roundness", b.jitter.roundness)?;
    b.jitter.opacity = r.float("jitter.opacity", b.jitter.opacity)?;
    b.jitter.flow = r.float("jitter.flow", b.jitter.flow)?;
    b.jitter.scatter = r.float("jitter.scatter", b.jitter.scatter)?;
    b.jitter.count = r.parse("jitter.count", b.jitter.count)?;
    Ok(())
}

/// 紙の質感（`texture*`）とデュアルブラシ（`dual*`）を読む。
fn read_texture_and_dual(
    r: &mut Reader,
    b: &mut Brush,
    version: u32,
    load: &mut dyn FnMut(&str) -> Result<Arc<BrushTip>, StoreError>,
) -> Result<(), StoreError> {
    if let Some(image) = r.tip("texture", load)? {
        let mut texture = PaperTexture::new(image, 0.5);
        texture.depth = r.float("texture.depth", texture.depth)?;
        texture.scale = r.float("texture.scale", texture.scale)?;
        // 質感の回転はバージョン 8 の項目（バージョン 7 までのファイルにあれば、知らない項目として断る）
        if version >= 8 {
            texture.angle = r.float("texture.angle", texture.angle)?;
        }
        if let Some(mode) = r.take("texture.mode") {
            texture.mode =
                texture_mode(&mode).ok_or(StoreError::BadValue("texture.mode".into()))?;
        }
        b.texture = Some(texture);
    }
    if r.bool("dual", false)? {
        let mut dual = DualBrush::default();
        dual.tip = r.tip("dual.tip", load)?;
        dual.radius = r.float("dual.radius", dual.radius)?;
        dual.hardness = r.float("dual.hardness", dual.hardness)?;
        dual.spacing = r.float("dual.spacing", dual.spacing)?;
        dual.angle = r.float("dual.angle", dual.angle)?;
        dual.roundness = r.float("dual.roundness", dual.roundness)?;
        dual.scatter = r.float("dual.scatter", dual.scatter)?;
        dual.count = r.parse("dual.count", dual.count)?;
        if let Some(mode) = r.take("dual.mode") {
            dual.mode =
                dual_mode(&mode, version).ok_or(StoreError::BadValue("dual.mode".into()))?;
        }
        // サイズの連動・濃度・2 つ目のアンチエイリアス・向きの足しはバージョン 8 の項目（バージョン 7 までのファイルにあれば、知らない項目として断る）
        if version >= 8 {
            read_dual_v8(r, &mut dual)?;
            read_dual_tips(r, &mut dual, load)?;
            dual.texture = read_dual_texture(r, load)?;
            dual.spray = read_spray_keys(r, "dual.spray")?;
        }
        b.dual = Some(dual);
    }
    Ok(())
}

/// 色のゆらぎ（`color.*`）と操作（`controls.*`。版 1〜6 は傾き・速さの切り替えも）を読む。
fn read_color_and_controls(r: &mut Reader, b: &mut Brush, version: u32) -> Result<(), StoreError> {
    b.color.foreground_background = r.float("color.fg_bg", b.color.foreground_background)?;
    b.color.hue = r.float("color.hue", b.color.hue)?;
    b.color.saturation = r.float("color.saturation", b.color.saturation)?;
    b.color.brightness = r.float("color.brightness", b.color.brightness)?;
    b.color.purity = r.float("color.purity", b.color.purity)?;
    b.color.per_tip = r.bool("color.per_tip", b.color.per_tip)?;
    let legacy = version <= 6;
    let k = &mut b.controls;
    k.fade_size = r.parse("controls.fade_size", k.fade_size)?;
    k.fade_opacity = r.parse("controls.fade_opacity", k.fade_opacity)?;
    k.fade_flow = r.parse("controls.fade_flow", k.fade_flow)?;
    if legacy {
        let i = &mut b.influences;
        i.size.tilt.on = r.bool("controls.tilt_size", i.size.tilt.on)?;
        i.opacity.tilt.on = r.bool("controls.tilt_opacity", i.opacity.tilt.on)?;
        i.flow.tilt.on = r.bool("controls.tilt_flow", i.flow.tilt.on)?;
    }
    let k = &mut b.controls;
    k.tilt_angle = r.bool("controls.tilt_angle", k.tilt_angle)?;
    k.rotation_angle = r.bool("controls.rotation_angle", k.rotation_angle)?;
    if legacy {
        let i = &mut b.influences;
        i.size.speed.on = r.bool("controls.speed_size", i.size.speed.on)?;
        i.opacity.speed.on = r.bool("controls.speed_opacity", i.opacity.speed.on)?;
        i.flow.speed.on = r.bool("controls.speed_flow", i.flow.speed.on)?;
    }
    b.influences.speed_max = r.float("controls.speed_max", b.influences.speed_max)?;
    // 最低 1 ピクセルは版 6 の項目（版 5 までのファイルにあれば、知らない項目として断る。無ければ切）
    if version >= 6 {
        b.controls.min_one_pixel = r.bool("controls.min_one_pixel", false)?;
    }
    Ok(())
}

/// 版 2〜6 の筆圧の応え（硬さの切り替えと、大きさ・不透明度・流量・硬さの最小値と曲線）を読む。
fn read_pressure_responses(r: &mut Reader, b: &mut Brush) -> Result<(), StoreError> {
    b.influences.hardness.pressure.on = r.bool("controls.pressure_hardness", false)?;
    for (name, item) in [
        ("size", Item::Size),
        ("opacity", Item::Opacity),
        ("flow", Item::Flow),
        ("hardness", Item::Hardness),
    ] {
        let response = read_response(r, &format!("pressure.{name}"), false, false)?;
        b.influences.get_mut(item).pressure.response = response;
    }
    Ok(())
}

/// 色の変化（`color.tip.*`・`color.sub_mix`・`color.stroke.*`・`color.target`）を読む。先端・ストロークごとは、鍵が 1 つでもあれば持ち、
/// 無い値は 0 とする。範囲は core の検査に任せる。
fn read_color_change(r: &mut Reader, b: &mut Brush) -> Result<(), StoreError> {
    let has = |r: &Reader, keys: &[&str]| keys.iter().any(|k| r.map.contains_key(*k));
    let tip_keys = ["color.tip.hue", "color.tip.saturation", "color.tip.value"];
    if has(r, &tip_keys) {
        b.color.tip = Some(TipColorChange {
            hue: r.single(tip_keys[0], 0.0)?,
            saturation: r.single(tip_keys[1], 0.0)?,
            value: r.single(tip_keys[2], 0.0)?,
        });
    }
    b.color.sub_mix = r.single("color.sub_mix", 0.0)?;
    let stroke_keys = [
        "color.stroke.hue",
        "color.stroke.saturation",
        "color.stroke.value",
        "color.stroke.sub_mix",
    ];
    if has(r, &stroke_keys) {
        b.color.stroke = Some(StrokeColorChange {
            hue: r.single(stroke_keys[0], 0.0)?,
            saturation: r.single(stroke_keys[1], 0.0)?,
            value: r.single(stroke_keys[2], 0.0)?,
            sub_mix: r.single(stroke_keys[3], 0.0)?,
        });
    }
    if let Some(id) = r.take("color.target") {
        b.color.target = ColorTarget::ALL
            .into_iter()
            .find(|t| t.id() == id)
            .ok_or(StoreError::BadValue("color.target".into()))?;
    }
    Ok(())
}

/// バージョン 7 の影響元（項目ごと・入力ごとの `.on`・`.min`・`.curve`）を読む。色の項目はバージョン 8 の項目。
fn read_influences(r: &mut Reader, b: &mut Brush, version: u32) -> Result<(), StoreError> {
    for item in Item::ALL {
        for input in Input::ALL {
            let key = format!("influence.{}.{}", item.id(), input.id());
            let on = r.bool(&format!("{key}.on"), false)?;
            let response = read_response(r, &key, false, version >= 9 && input == Input::Tilt)?;
            *b.influences.get_mut(item).input_mut(input) = InputUse { on, response };
        }
    }
    if version >= 8 {
        for item in ColorItem::ALL {
            for input in Input::ALL {
                let key = format!("influence.{}.{}", item.id(), input.id());
                let on = r.bool(&format!("{key}.on"), false)?;
                let response =
                    read_response(r, &key, item.signed(), version >= 9 && input == Input::Tilt)?;
                *b.influences.color_mut(item).input_mut(input) = InputUse { on, response };
            }
        }
        for item in SprayItem::ALL {
            for input in Input::ALL {
                let key = format!("influence.{}.{}", item.id(), input.id());
                let on = r.bool(&format!("{key}.on"), false)?;
                let response = read_response(r, &key, false, version >= 9 && input == Input::Tilt)?;
                *b.influences.spray_mut(item).input_mut(input) = InputUse { on, response };
            }
        }
        for item in DualItem::ALL {
            for input in Input::ALL {
                let key = format!("influence.{}.{}", item.id(), input.id());
                let on = r.bool(&format!("{key}.on"), false)?;
                let response = read_response(r, &key, false, version >= 9 && input == Input::Tilt)?;
                *b.influences.dual_mut(item).input_mut(input) = InputUse { on, response };
            }
        }
    }
    Ok(())
}

/// デュアルブラシのバージョン 8 の項目（`dual.link_size`・`dual.flow`・`dual.anti_alias`・`dual.angle_*`）を読む。範囲は core の検査に任せる。
fn read_dual_v8(r: &mut Reader, d: &mut DualBrush) -> Result<(), StoreError> {
    d.link_size = r.bool("dual.link_size", false)?;
    d.flow = r.single("dual.flow", 1.0)?;
    if let Some(id) = r.take("dual.anti_alias") {
        d.anti_alias =
            Some(AntiAlias::from_id(&id).ok_or(StoreError::BadValue("dual.anti_alias".into()))?);
    }
    d.angle_tilt = r.bool("dual.angle_tilt", false)?;
    d.angle_rotation = r.bool("dual.angle_rotation", false)?;
    d.angle_line = r.bool("dual.angle_line", false)?;
    d.angle_random = r.single("dual.angle_random", 0.0)?;
    Ok(())
}

/// 水彩境界（`water_edge.*`）を読む。鍵が 1 つも無ければ無し。範囲は core の検査に任せる。
fn read_water_edge(r: &mut Reader, b: &mut Brush) -> Result<(), StoreError> {
    const NAMES: [&str; 5] = ["width", "opacity", "darkness", "after_stroke", "blur"];
    let key = |name: &str| format!("water_edge.{name}");
    if !NAMES.iter().any(|n| r.map.contains_key(&key(n))) {
        return Ok(());
    }
    let d = WaterEdge::default();
    b.water_edge = Some(WaterEdge {
        width: r.single(&key("width"), d.width)?,
        opacity: r.single(&key("opacity"), d.opacity)?,
        darkness: r.single(&key("darkness"), d.darkness)?,
        after_stroke: r.bool(&key("after_stroke"), false)?,
        blur: r.single(&key("blur"), 0.0)?,
    });
    Ok(())
}

/// はみ出し防止（`refer.*`）を読む。鍵が無ければ切。`refer.on=1` が無いのに ほかの `refer.*`（や `refer.on=0`）があるファイルは、書き戻すと
/// 同じバイトにならない（切のブラシは何も書かない）ので、知らない項目として断る。
fn read_reference_lines(r: &mut Reader, b: &mut Brush) -> Result<(), StoreError> {
    if r.map.get("refer.on").map(String::as_str) != Some("1") {
        if let Some(key) = r.map.keys().filter(|k| k.starts_with("refer.")).min() {
            return Err(StoreError::UnknownKey(key.clone()));
        }
    }
    let d = ReferenceLines::default();
    let mode = match r.take("refer.mode") {
        None => d.mode,
        Some(id) => [ExpandMode::Square, ExpandMode::Round, ExpandMode::Darkest]
            .into_iter()
            .find(|m| expand_mode_id(*m) == id)
            .ok_or_else(|| StoreError::BadValue("refer.mode".into()))?,
    };
    b.reference_lines = ReferenceLines {
        enabled: r.bool("refer.on", false)?,
        margin: r.single("refer.margin", d.margin)?,
        expand: r.bool("refer.expand", false)?,
        amount: r.single("refer.amount", d.amount)?,
        mode,
    };
    Ok(())
}

/// 散布効果（`spray.*`）を読む。鍵が 1 つでもあれば持ち、無い値は既定（粒子サイズ・粒子密度は [`Spray::default`]）。範囲は core の検査に任せる。
fn read_spray(r: &mut Reader, b: &mut Brush) -> Result<(), StoreError> {
    b.spray = read_spray_keys(r, "spray")?;
    Ok(())
}

/// 散布効果の鍵（`<prefix>.size` など）を読む。鍵が 1 つも無ければ None。
fn read_spray_keys(r: &mut Reader, prefix: &str) -> Result<Option<Spray>, StoreError> {
    const NAMES: [&str; 7] = [
        "size",
        "link_size",
        "density",
        "bias",
        "angle",
        "direction",
        "random_angle",
    ];
    let key = |name: &str| format!("{prefix}.{name}");
    if !NAMES.iter().any(|n| r.map.contains_key(&key(n))) {
        return Ok(None);
    }
    let d = Spray::default();
    let direction = match r.take(&key("direction")) {
        None => SprayDirection::None,
        Some(id) => SprayDirection::ALL
            .into_iter()
            .find(|v| v.id() == id)
            .ok_or_else(|| StoreError::BadValue(key("direction")))?,
    };
    let random_angle = if r.map.contains_key(&key("random_angle")) {
        Some(r.single(&key("random_angle"), 0.0)?)
    } else {
        None
    };
    Ok(Some(Spray {
        size: r.single(&key("size"), d.size)?,
        link_size: r.bool(&key("link_size"), false)?,
        density: r.single(&key("density"), d.density)?,
        bias: r.single(&key("bias"), 0.0)?,
        angle: r.single(&key("angle"), 0.0)?,
        direction,
        random_angle,
    }))
}

/// 2 つ目の複数の筆先と選び方・反転・比較暗（`dual.tips`・`dual.selection`・`dual.flip_*`・`dual.darken`）を読む。
fn read_dual_tips(
    r: &mut Reader,
    d: &mut DualBrush,
    load: &mut dyn FnMut(&str) -> Result<Arc<BrushTip>, StoreError>,
) -> Result<(), StoreError> {
    if let Some(list) = r.take("dual.tips") {
        for token in list.split(',') {
            d.tips.extend(resolve(token, load)?);
        }
    }
    if let Some(id) = r.take("dual.selection") {
        d.selection = selection(&id).ok_or(StoreError::BadValue("dual.selection".into()))?;
    }
    let flags = [r.bool("dual.flip_x", false)?, r.bool("dual.flip_y", false)?];
    for ((key, flag), slot) in [
        ("dual.flip_x_rule", flags[0]),
        ("dual.flip_y_rule", flags[1]),
    ]
    .into_iter()
    .zip([&mut d.flip_x, &mut d.flip_y])
    {
        let id = r.take(key);
        *slot = flip_from_keys(flag, id.as_deref()).ok_or(StoreError::BadValue(key.into()))?;
    }
    d.darken_overlap = r.bool("dual.darken", false)?;
    Ok(())
}

/// 2 つ目の紙の質感（`dual.texture`・`dual.texture.*`）を読む。無ければ None。範囲は core の検査に任せる。
fn read_dual_texture(
    r: &mut Reader,
    load: &mut dyn FnMut(&str) -> Result<Arc<BrushTip>, StoreError>,
) -> Result<Option<PaperTexture>, StoreError> {
    let Some(image) = r.tip("dual.texture", load)? else {
        return Ok(None);
    };
    let mut texture = PaperTexture::new(image, 0.5);
    texture.depth = r.single("dual.texture.depth", texture.depth)?;
    texture.scale = r.single("dual.texture.scale", texture.scale)?;
    texture.angle = r.single("dual.texture.angle", texture.angle)?;
    if let Some(mode) = r.take("dual.texture.mode") {
        texture.mode =
            texture_mode(&mode).ok_or(StoreError::BadValue("dual.texture.mode".into()))?;
    }
    Ok(Some(texture))
}

/// 入り抜き・手ぶれ補正（`assist.*`）を読む。1 つも無ければ持たない。入り抜きの影響先（`assist.taper.*`）はバージョン 8 の項目、速度による調整・
/// はらい・後補正（[`write_correction`]）はバージョン 9 の項目（前のバージョンのファイルにあれば、知らない項目として断る）。
fn read_assist(r: &mut Reader, version: u32) -> Result<Option<StrokeAssist>, StoreError> {
    let keys = ["assist.stabilizer", "assist.taper_in", "assist.taper_out"];
    let present = keys.iter().any(|k| r.map.contains_key(*k));
    let value = |r: &mut Reader, key: &str| r.float(key, 0.0);
    let (stabilizer, taper_in, taper_out) =
        (value(r, keys[0])?, value(r, keys[1])?, value(r, keys[2])?);
    let targets = if version >= 8 {
        read_taper_targets(r)?
    } else {
        None
    };
    let mut assist = StrokeAssist {
        stabilizer,
        taper_in,
        taper_out,
        taper_targets: targets.unwrap_or_default(),
        curve: false,
        ..StrokeAssist::default()
    };
    let corrected = version >= 9 && read_correction(r, &mut assist)?;
    Ok((present || targets.is_some() || corrected).then_some(assist))
}

/// バージョン 9 の補正の項目（[`write_correction`]）を読む（無い項目は既定）。1 つでもあれば true。
fn read_correction(r: &mut Reader, a: &mut StrokeAssist) -> Result<bool, StoreError> {
    let keys = [
        "assist.stabilizer_speed",
        "assist.sweep",
        "assist.post",
        "assist.post.strength",
        "assist.post.by_speed",
        "assist.post.by_view_scale",
    ];
    let present = keys.iter().any(|k| r.map.contains_key(*k));
    a.stabilizer_speed = match r.take(keys[0]).as_deref() {
        None => None,
        Some("fast") => Some(StabilizerSpeed::WeakenWhenFast),
        Some("slow") => Some(StabilizerSpeed::SlowOnly),
        Some(_) => return Err(StoreError::BadValue(keys[0].into())),
    };
    a.sweep = r.float(keys[1], 0.0)?;
    let d = PostCorrection::default();
    a.post = PostCorrection {
        on: r.bool(keys[2], d.on)?,
        strength: r.float(keys[3], d.strength)?,
        by_speed: r.bool(keys[4], d.by_speed)?,
        by_view_scale: r.bool(keys[5], d.by_view_scale)?,
        ..d
    };
    Ok(present)
}

/// 入り抜きを掛ける項目と最小値（`assist.taper.<項目>`）。1 つも無ければ None（既定）。あれば 8 項目とも要る（`off` か 0〜1 の最小値）。
fn read_taper_targets(r: &mut Reader) -> Result<Option<TaperTargets>, StoreError> {
    let key = |item: Item| format!("assist.taper.{}", item.id());
    if !Item::ALL.into_iter().any(|i| r.map.contains_key(&key(i))) {
        return Ok(None);
    }
    let mut targets = TaperTargets::NONE;
    for item in Item::ALL {
        let k = key(item);
        let text = r.take(&k).ok_or_else(|| StoreError::BadValue(k.clone()))?;
        let min = match text.as_str() {
            "off" => None,
            number => Some(
                number
                    .parse::<f64>()
                    .map_err(|_| StoreError::BadValue(k.clone()))?,
            ),
        };
        targets = targets
            .with(item, min)
            .map_err(|_| StoreError::BadValue(k.clone()))?;
    }
    Ok(Some(targets))
}

/// 効果（`effect*`）を読む。
fn read_effect(r: &mut Reader) -> Result<BrushEffect, StoreError> {
    Ok(match r.take("effect").as_deref() {
        None | Some("paint") => BrushEffect::Paint,
        Some("blur") => BrushEffect::Blur {
            radius: r.parse("effect.radius", 3)?,
        },
        Some("smudge") => BrushEffect::Smudge {
            strength: r.float("effect.strength", 0.5)?,
        },
        Some("clone") => BrushEffect::Clone {
            offset: DVec2::new(r.float("effect.x", 0.0)?, r.float("effect.y", 0.0)?),
        },
        Some(_) => return Err(StoreError::BadValue("effect".into())),
    })
}

/// 取り込んだブラシの出どころと、表せなかった項目の印（`import.*`）を読む。1 つも無ければ取り込みではない。
fn read_import(r: &mut Reader) -> Result<Option<ImportMeta>, StoreError> {
    let source = r.take("import.source");
    let pattern = r.take("import.pattern");
    let gaps = r.take("import.gaps");
    let mapped = r.take("import.mapped");
    if source.is_none() && pattern.is_none() && gaps.is_none() && mapped.is_none() {
        return Ok(None);
    }
    let source: String = source
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_SOURCE_CHARS)
        .collect();
    let pattern = match pattern.as_deref() {
        None | Some("0") => false,
        Some("1") => true,
        Some(_) => return Err(StoreError::BadValue("import.pattern".into())),
    };
    // 知らない項目の名前は読み飛ばす（新しい版が足した項目。描き方には関わらない情報）
    let gaps = gaps
        .unwrap_or_default()
        .split(',')
        .filter_map(Gap::from_id)
        .collect();
    let mapped = mapped
        .unwrap_or_default()
        .split(',')
        .filter_map(super::gaps::mapped_from_id)
        .collect();
    Ok(Some(
        ImportMeta::new(source, pattern, gaps).with_mapped(mapped),
    ))
}

/// 応えの最小値 `<key>.min` と曲線 `<key>.curve` を読む（無ければ既定）。`signed` なら最小値は −1〜1（色相・彩度・明度の影響元）、でなければ 0〜1。
fn read_response(
    r: &mut Reader,
    key: &str,
    signed: bool,
    max: bool,
) -> Result<InputResponse, StoreError> {
    let min = r.single(&format!("{key}.min"), 0.0)?;
    // 傾きの最大値（バージョン 9）。読まない入力・バージョンでは、鍵があれば知らない項目として断る
    let max = if max {
        r.single(&format!("{key}.max"), 1.0)?
    } else {
        1.0
    };
    let curve_key = format!("{key}.curve");
    let curve = match r.take(&curve_key) {
        Some(text) => parse_curve(&text).ok_or(StoreError::BadValue(curve_key))?,
        None => Vec::new(),
    };
    let response = if signed {
        InputResponse::new_signed(min, curve)
    } else {
        InputResponse::new(min, curve)
    };
    response
        .and_then(|response| response.with_max(max))
        .map_err(StoreError::Invalid)
}

/// バージョン 9 の項目（`controls.size_by_screen`・`rows.shown`・`tip.continuous`・`tip.ribbon`）を読む。目の印は、行の名前の並び（知らない名前は断る）。
fn read_v9(r: &mut Reader, b: &mut Brush) -> Result<(), StoreError> {
    b.controls.size_by_screen = r.bool("controls.size_by_screen", false)?;
    b.tip.continuous = r.bool("tip.continuous", false)?;
    b.tip.ribbon = r.bool("tip.ribbon", false)?;
    if let Some(text) = r.take("rows.shown") {
        let mut ids = Vec::new();
        for id in text.split(',').filter(|s| !s.is_empty()) {
            if super::rows::Row::from_id(id).is_none() {
                return Err(StoreError::BadValue("rows.shown".into()));
            }
            ids.push(id.to_owned());
        }
        // 初めの形と同じ並びでも、書いてあれば持つ（正規の形が決める）
        b.shown_rows = Some(ids);
    }
    Ok(())
}

/// 版 3 の色の混ぜの項目を読む（無い項目は既定）。`legacy`（版 3〜6）なら絵の具の量・濃さの筆圧の鍵も読み、影響元へ写す。
fn read_mix(
    r: &mut Reader,
    influences: &mut Influences,
    legacy: bool,
    v8: bool,
) -> Result<ColorMix, StoreError> {
    let mut m = ColorMix::default();
    m.mode = match r.take("mix.mode").as_deref() {
        None | Some("off") => MixMode::Off,
        Some("mix") => MixMode::Mix,
        Some("smear") => MixMode::Smear,
        // 重ねる方式はバージョン 8 の値（バージョン 7 までのファイルにあれば、読めない値として断る）
        Some("layer") if v8 => MixMode::Layer,
        Some(_) => return Err(StoreError::BadValue("mix.mode".into())),
    };
    m.paint = r.single("mix.paint", m.paint)?;
    m.density = r.single("mix.density", m.density)?;
    m.stretch = r.single("mix.stretch", m.stretch)?;
    m.ground = match r.take("mix.ground").as_deref() {
        None | Some("layer") => MixGround::Layer,
        Some("composite") => MixGround::Composite,
        Some(_) => return Err(StoreError::BadValue("mix.ground".into())),
    };
    // バージョン 8 の項目（バージョン 7 までのファイルにあれば、知らない項目として断る）
    if v8 {
        m.space = match r.take("mix.space").as_deref() {
            None | Some("standard") => MixSpace::Standard,
            Some("perceptual") => MixSpace::Perceptual,
            Some(_) => return Err(StoreError::BadValue("mix.space".into())),
        };
        m.correction = r.parse("mix.correction", 0u8)?;
        m.blur = match r.take("mix.blur").as_deref() {
            None => MixBlur::Auto,
            Some("linked") => MixBlur::Linked,
            Some(v) => match v.parse::<f32>() {
                Ok(px) if px.is_finite() => MixBlur::Fixed(f64::from(px)),
                _ => return Err(StoreError::BadValue("mix.blur".into())),
            },
        };
        m.load = r.single("mix.load", m.load)?;
    }
    if legacy {
        for (name, item) in [("paint", Item::MixPaint), ("density", Item::MixDensity)] {
            let on = r.bool(&format!("mix.{name}.pressure"), false)?;
            let response = read_response(r, &format!("mix.{name}"), false, false)?;
            influences.get_mut(item).pressure = InputUse { on, response };
        }
    }
    Ok(m)
}

// ───────── フォルダ ─────────

/// `brush-<8 桁の 16 進>.pgbrush` の番号。
fn id_from_file(name: &str) -> Option<u32> {
    let hex = name
        .strip_prefix("brush-")?
        .strip_suffix(&format!(".{EXTENSION}"))?;
    if hex.len() != 8 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

#[doc(hidden)]
pub fn file_name(id: u32) -> String {
    format!("brush-{id:08x}.{EXTENSION}")
}

/// 大きさを上限で止めて読む。
fn read_text(path: &Path) -> Result<String, StoreError> {
    let file = std::fs::File::open(path)?;
    let mut text = String::new();
    file.take(MAX_FILE_BYTES + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(StoreError::TooLarge);
    }
    Ok(text)
}

/// 大きさを上限で止めて、バイト列で読む。
fn read_bytes(path: &Path, limit: u64) -> Result<Vec<u8>, StoreError> {
    let file = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(StoreError::TooLarge);
    }
    Ok(bytes)
}

/// 一時ファイルに書いて同期し、`verify` が読み戻しを確かめたら `path` へ置き換える。失敗したら一時ファイルを消す。
fn replace_file(path: &Path, text: &str, verify: impl Fn(&str) -> bool) -> Result<(), StoreError> {
    replace_bytes(path, text.as_bytes(), MAX_FILE_BYTES, |read| {
        std::str::from_utf8(read).is_ok_and(&verify)
    })
}

/// 設定のフォルダの文のファイルを置く（一時ファイルへ書いて読み戻して確かめ、最後の 1 回の置換で確定）。ブラシ以外の設定のファイル
/// （サブツールのプリセット）も、同じ置き方を使う。`limit` はそのファイルの大きさの上限（読み戻しもここまで。超えれば `TooLarge`）。
pub(crate) fn replace_text(
    path: &Path,
    text: &str,
    limit: u64,
    verify: impl Fn(&str) -> bool,
) -> Result<(), StoreError> {
    replace_bytes(path, text.as_bytes(), limit, |read| {
        std::str::from_utf8(read).is_ok_and(&verify)
    })
}

/// `replace_file` のバイト列版（画像）。読み戻しは `limit` バイトまで（超えれば `TooLarge`）。
fn replace_bytes(
    path: &Path,
    bytes: &[u8],
    limit: u64,
    verify: impl Fn(&[u8]) -> bool,
) -> Result<(), StoreError> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "brush directory missing"))?;
    std::fs::create_dir_all(parent)?;
    let opts = pigmentra_io::atomic::ReplaceOptions {
        limit: Some(limit),
        verify: Some(&verify),
        create_dirs: false,
    };
    pigmentra_io::atomic::replace_with(path, &opts, |f| f.write_all(bytes)).map_err(|e| {
        match pigmentra_io::atomic::rejected(&e) {
            Some(pigmentra_io::atomic::Rejected::TooLarge) => StoreError::TooLarge,
            Some(pigmentra_io::atomic::Rejected::Mismatch) => StoreError::Mismatch,
            None => StoreError::Io(e),
        }
    })
}

/// ブラシのファイルの文が指す取り込んだ画像の指紋（文字として探す。読めない値のファイルでも数える）。
fn image_hashes(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in text.lines() {
        let Some((_, value)) = line.split_once('=') else {
            continue;
        };
        for token in value.split(',') {
            if let Some(hash) = token.trim().strip_prefix(IMAGE_PREFIX) {
                if images::is_fingerprint(hash) && !found.iter().any(|h| h == hash) {
                    found.push(hash.to_owned());
                }
            }
        }
    }
    found
}

/// 設定のフォルダの `brushes/`。
#[derive(Clone, Debug)]
pub struct BrushStore {
    dir: PathBuf,
    /// この実行で、置いた（読み戻して確かめた）画像の指紋。同じ筆先を使うブラシをまとめて置くとき・名前を変えて書き直すときに、
    /// 画像を読み直さない（複製したストアも共有する。別のスレッドの取り込みの仕事と画面の側で同じ集合を使う）。
    placed: Arc<std::sync::Mutex<HashSet<String>>>,
}

impl BrushStore {
    pub fn new(dir: PathBuf) -> BrushStore {
        BrushStore {
            dir,
            placed: Arc::default(),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn path_of(&self, id: u32) -> PathBuf {
        self.dir.join(file_name(id))
    }

    /// この番号のファイル（読めない・ファイルでないものも）がもうあるか。新しいブラシの保存は置換なので、あるなら使わない。
    pub fn is_taken(&self, id: u32) -> bool {
        std::fs::symlink_metadata(self.path_of(id)).is_ok()
    }

    /// 取り込んだ画像のフォルダ。
    pub fn images_dir(&self) -> PathBuf {
        self.dir.join("images")
    }

    pub fn image_path(&self, hash: &str) -> PathBuf {
        self.images_dir().join(format!("{hash}.png"))
    }

    /// 取り込んだ画像を読む（指紋と中身が合わなければ断る）。ファイルが無ければ知らない画像。
    pub fn load_image(&self, hash: &str) -> Result<BrushTip, StoreError> {
        let short = || hash.chars().take(8).collect::<String>();
        if !images::is_fingerprint(hash) {
            return Err(StoreError::BadImage(short()));
        }
        let bytes = match read_bytes(&self.image_path(hash), images::MAX_IMAGE_FILE_BYTES) {
            Ok(bytes) => bytes,
            Err(StoreError::Io(e)) if e.kind() == io::ErrorKind::NotFound => {
                return Err(StoreError::UnknownTip(format!("{IMAGE_PREFIX}{}", short())))
            }
            Err(StoreError::TooLarge) => return Err(StoreError::BadImage(short())),
            Err(e) => return Err(e),
        };
        let tip = images::decode(&bytes).map_err(|_| StoreError::BadImage(short()))?;
        if images::fingerprint(&tip) != hash {
            return Err(StoreError::BadImage(short()));
        }
        Ok(tip)
    }

    /// 画像を置く（同じ指紋のファイルが読めるなら、そのまま）。一時ファイルへ書いて読み戻して確かめてから置換する。
    /// この実行で置いたものは、ファイルがまだあれば確かめ直さない。
    fn save_image(&self, hash: &str, tip: &BrushTip) -> Result<(), StoreError> {
        let placed = |s: &BrushStore| s.placed.lock().is_ok_and(|set| set.contains(hash));
        if (placed(self) && self.image_path(hash).is_file()) || self.load_image(hash).is_ok() {
            if let Ok(mut set) = self.placed.lock() {
                set.insert(hash.to_owned());
            }
            return Ok(());
        }
        let png = images::encode(tip)?;
        replace_bytes(
            &self.image_path(hash),
            &png,
            images::MAX_IMAGE_FILE_BYTES,
            |read| images::decode(read).is_ok_and(|got| got == *tip),
        )?;
        if let Ok(mut set) = self.placed.lock() {
            set.insert(hash.to_owned());
        }
        Ok(())
    }

    /// ブラシを置く。画像を先に、ブラシのファイルを最後の 1 回の置換で。
    pub fn save_brush(&self, user: &UserBrush) -> Result<(), StoreError> {
        let encoded = encode(user)?;
        for (hash, tip) in &encoded.images {
            self.save_image(hash, tip)?;
        }
        let expect = Decoded {
            name: super::clean_name(&user.name).unwrap_or_default(),
            group: user.group,
            brush: canonical(&user.brush),
            import: user.import.as_ref().map(ImportMeta::normalized),
            assist: carried_assist(user.assist),
        };
        // 読み戻しの確かめでは、置いたばかりの画像は手元のものを使う（画像は置くときに読み戻して確かめ済み）
        let have: HashMap<&str, &Arc<BrushTip>> = encoded
            .images
            .iter()
            .map(|(hash, tip)| (hash.as_str(), tip))
            .collect();
        replace_file(&self.path_of(user.id), &encoded.text, |read| {
            let mut load = |hash: &str| {
                have.get(hash).map(|tip| Arc::clone(tip)).ok_or_else(|| {
                    StoreError::UnknownTip(format!(
                        "{IMAGE_PREFIX}{}",
                        hash.chars().take(8).collect::<String>()
                    ))
                })
            };
            decode_user(read, &mut load).is_ok_and(|got| got == expect)
        })
    }

    /// ブラシのファイルを消す。そのブラシだけが使っていた取り込んだ画像も消す（ほかのブラシのファイルが 1 つでも指していれば残す。
    /// 読めないファイル・新しい版のファイルも、文字として探して数える）。画像を消せなくてもブラシを消したことは変わらない。
    pub fn delete_brush(&self, id: u32) -> Result<(), StoreError> {
        let path = self.path_of(id);
        let used = read_text(&path)
            .map(|text| image_hashes(&text))
            .unwrap_or_default();
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        if !used.is_empty() {
            self.remove_unused_images(used);
        }
        Ok(())
    }

    fn remove_unused_images(&self, mut candidates: Vec<String>) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if id_from_file(&name).is_none() {
                continue;
            }
            // 読めないファイルがあれば、何が指しているか分からないので、何も消さない
            let Ok(text) = read_text(&entry.path()) else {
                return;
            };
            let kept = image_hashes(&text);
            candidates.retain(|hash| !kept.contains(hash));
            if candidates.is_empty() {
                return;
            }
        }
        for hash in candidates {
            if std::fs::remove_file(self.image_path(&hash)).is_ok() {
                if let Ok(mut set) = self.placed.lock() {
                    set.remove(&hash);
                }
            }
        }
    }

    pub fn save_order(&self, tokens: &[String]) -> Result<(), StoreError> {
        let text: String = tokens.iter().map(|t| format!("{t}\n")).collect();
        replace_file(&self.dir.join(ORDER_FILE), &text, |read| read == text)
    }
}

/// フォルダのブラシを全部読む。読めないファイルは読み飛ばして `problems` に残す。フォルダが無ければ空。
pub fn load_all(dir: &Path) -> LoadReport {
    let mut report = LoadReport::default();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return report,
        Err(e) => {
            report.problems.push(Problem {
                file: dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                reason: e.into(),
            });
            return report;
        }
    };
    let mut files: Vec<(u32, String, bool)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let is_file = e.file_type().is_ok_and(|t| t.is_file());
            id_from_file(&name).map(|id| (id, name, is_file))
        })
        .collect();
    files.sort();
    report.max_file_id = files.iter().map(|(id, _, _)| *id).max();
    files.retain(|(_, _, is_file)| *is_file);
    let on_disk: Vec<u32> = files.iter().map(|(id, _, _)| *id).collect();
    if files.len() > MAX_FILES {
        report.problems.push(Problem {
            file: dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            reason: StoreError::TooMany,
        });
        files.truncate(MAX_FILES);
    }
    // 取り込んだ画像は指紋ごとに 1 回だけ読み、同じ画像を使うブラシで共有する
    let store = BrushStore::new(dir.to_path_buf());
    let mut shared: HashMap<String, Arc<BrushTip>> = HashMap::new();
    let mut load = |hash: &str| -> Result<Arc<BrushTip>, StoreError> {
        if let Some(tip) = shared.get(hash) {
            return Ok(tip.clone());
        }
        let tip = Arc::new(store.load_image(hash)?);
        shared.insert(hash.to_owned(), tip.clone());
        Ok(tip)
    };
    for (id, name, _) in files {
        let loaded = read_text(&dir.join(&name)).and_then(|text| decode_user(&text, &mut load));
        match loaded {
            Ok(d) => report.brushes.push(UserBrush {
                id,
                name: d.name,
                group: d.group,
                brush: d.brush,
                import: d.import,
                assist: d.assist,
            }),
            Err(reason) => report.problems.push(Problem { file: name, reason }),
        }
    }
    let loaded: HashSet<u32> = report.brushes.iter().map(|b| b.id).collect();
    report.unloaded = on_disk
        .into_iter()
        .filter(|id| !loaded.contains(id))
        .collect();
    match read_text(&dir.join(ORDER_FILE)) {
        Ok(text) => {
            report.order = text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .take(MAX_FILES + 64)
                .map(str::to_owned)
                .collect()
        }
        Err(StoreError::Io(e)) if e.kind() == io::ErrorKind::NotFound => {}
        Err(reason) => report.problems.push(Problem {
            file: ORDER_FILE.into(),
            reason,
        }),
    }
    report
}
