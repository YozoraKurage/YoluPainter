//! 書き出しのテンプレート（`pigmentra_core::export`）の画像を、フォルダへ PNG として書く。
//!
//! 名前は Unity 版と同じ規則: `<名前>[_<セット名>]_<接尾辞>.png`（セットが複数のときだけ `_<セット名>`）。書くのは 3 段:
//! (1) 名前・上書き・大きさを確かめる（ここで断れば何も作らない）、(2) 画像を 1 枚ずつ作り、PNG にして**隠しの一時ファイル**へ書き、
//! 読み戻して RGBA が一致することを確かめる、(3) 全部が済んでから、1 枚ずつ置き換える（一時ファイルからの `rename`。既にある
//! ファイルを置き換えない設定のときは `hard_link` で、先にできていたら断る）。(2) までに失敗・取消すれば、元のファイルは 1 つも
//! 変わらず一時ファイルも残らない。(3) の途中で失敗したときだけ、済んだ分が置き換わっているので [`ExportError::Partial`] で知らせる
//! （新しく作った分は消し、置き換えた分は元に戻せない）。
//!
//! Unity のインポートの設定（sRGB・ノーマルマップ）はファイルに書かない。返す [`WrittenImage`] に載せるので、Live Link や画面が使う。

use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use pigmentra_core::export::{
    build, should_write, ExportError as CalcError, ExportImage, ExportImageKind, ExportTemplate,
};
use pigmentra_core::padding::{self, Reach};
use pigmentra_core::Document;

/// PNG の 1 辺の上限（Unity 版の `ImageContent.MaxSide` と同じ）。
pub const MAX_SIDE: u32 = 8192;
/// ファイル名の長さの上限（UTF-8 のバイト数。多くのファイルシステムの上限）。
const MAX_NAME_BYTES: usize = 255;

#[doc(hidden)]
pub static NEXT: AtomicU64 = AtomicU64::new(0);

/// 書き出しの失敗。
#[derive(Debug)]
pub enum ExportError {
    /// ファイル名にできない名前（空・使えない文字・長すぎる）。
    InvalidName(String),
    /// 同じファイル名（大文字小文字を区別しない）になる画像が複数。
    NameClash(Vec<String>),
    /// 置き換えない設定（既定）で、もうあるファイル。何も書いていない。
    WouldReplace(Vec<PathBuf>),
    /// 行き先がフォルダ・リンクなど、通常のファイルでない。
    NotAFile(PathBuf),
    /// 取り消した。何も置き換えていない。
    Cancelled,
    /// 画像の大きさ・長さが合わない、PNG の上限（[`MAX_SIDE`]）を超える。
    InvalidImage(String),
    /// 画像を作る計算（作業の予算超過・AO の長さなど）か、パディングが断った。
    Calc(CalcError),
    /// ファイルの読み書きの失敗。
    Io(String),
    /// 一時ファイルの読み戻しが、書いた画像と一致しなかった。
    Verify(String),
    /// 置き換えの途中で失敗した。`written` はもう置き換わった分。
    Partial {
        written: Vec<WrittenImage>,
        cause: String,
    },
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExportError::InvalidName(n) => write!(f, "ファイル名にできない名前: {n}"),
            ExportError::NameClash(names) => {
                write!(f, "同じファイルになる画像がある: {}", names.join("、"))
            }
            ExportError::WouldReplace(paths) => write!(
                f,
                "もうあるファイルは置き換えない: {}",
                paths
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join("、")
            ),
            ExportError::NotAFile(p) => write!(f, "通常のファイルではない: {}", p.display()),
            ExportError::Cancelled => write!(f, "取り消した（何も置き換えていない）"),
            ExportError::InvalidImage(why) => write!(f, "画像が書けない: {why}"),
            ExportError::Calc(e) => write!(f, "{e}"),
            ExportError::Io(why) => write!(f, "ファイルの操作に失敗: {why}"),
            ExportError::Verify(why) => write!(f, "書いた PNG の読み戻しが一致しない: {why}"),
            ExportError::Partial { written, cause } => write!(
                f,
                "置き換えの途中で失敗した（{} 枚は置き換わった）: {cause}",
                written.len()
            ),
        }
    }
}

impl std::error::Error for ExportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ExportError::Calc(e) => Some(e),
            _ => None,
        }
    }
}

impl From<CalcError> for ExportError {
    /// 計算が取り消しで止まったときは、書き出しの取消（[`ExportError::Cancelled`]）として返す（`Calc` に包まない）。
    fn from(e: CalcError) -> Self {
        match e {
            CalcError::Cancelled => ExportError::Cancelled,
            other => ExportError::Calc(other),
        }
    }
}

impl From<std::io::Error> for ExportError {
    fn from(e: std::io::Error) -> Self {
        ExportError::Io(e.to_string())
    }
}

impl From<ExportError> for crate::Error {
    fn from(e: ExportError) -> Self {
        crate::Error::InvalidData(e.to_string())
    }
}

/// もうあるファイルの扱い。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overwrite {
    /// 1 つでもあれば、何も書かずに [`ExportError::WouldReplace`]（既定。呼び手が [`existing_files`] で見せて確かめてから `Replace`）。
    #[default]
    Refuse,
    /// 通常のファイルなら置き換える。
    Replace,
}

/// 書き出しの設定。
#[derive(Clone, Copy, Debug, Default)]
pub struct WriteOptions<'a> {
    pub overwrite: Overwrite,
    /// 立つと、次の画像の前か塗り広げの途中で [`ExportError::Cancelled`]（置き換えを始めた後は止めない）。
    pub cancel: Option<&'a AtomicBool>,
}

/// 書く画像 1 枚の取り決め（中身は [`write_images`] が呼び手の関数から 1 枚ずつ受け取る）。
#[derive(Clone, Debug)]
pub struct ExportFile<'a> {
    /// ファイル名（[`file_name`] の結果）。
    pub name: String,
    pub image: &'a ExportImage,
    pub width: u32,
    pub height: u32,
}

/// 書いた画像 1 枚。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenImage {
    pub path: PathBuf,
    pub file_name: String,
    pub suffix: String,
    pub kind: ExportImageKind,
    /// Unity の取り込み: sRGB の色か（そうでなければリニア）。
    pub srgb: bool,
    /// Unity の取り込み: ノーマルマップか。
    pub normal_map: bool,
    /// Unity の取り込み: アルファを透明度として扱うか。
    pub alpha_is_transparency: bool,
    pub width: u32,
    pub height: u32,
    /// 既にあったファイルを置き換えたか（false なら新しく作った）。
    pub replaced: bool,
}

// ───────── 名前 ─────────

/// ファイル名に使えない文字（Windows の分を全部。Unity 版は実行する OS の `Path.GetInvalidFileNameChars()` だが、どの OS で書いても
/// 同じ名前になるように揃える）を `_` に置き換え、前後の空白を除く。
pub fn sanitize(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '"' | '*' | '/' | ':' | '<' | '>' | '?' | '\\' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// 画像のファイル名: `<名前>[_<セット名>]_<接尾辞>.png`。`set_name` はセットが複数のときだけ渡す（Unity 版の `SetFileSuffix`）。
/// 名前とセット名は [`sanitize`] し、接尾辞は使えない文字・空を断る。
pub fn file_name(
    stem: &str,
    set_name: Option<&str>,
    image: &ExportImage,
) -> Result<String, ExportError> {
    let stem_clean = sanitize(stem);
    if stem_clean.is_empty() {
        return Err(ExportError::InvalidName(stem.to_string()));
    }
    let suffix = image.suffix();
    if suffix.is_empty() || sanitize(suffix) != suffix || suffix.starts_with('.') {
        return Err(ExportError::InvalidName(suffix.to_string()));
    }
    let set_part = set_name
        .map(|s| format!("_{}", sanitize(s)))
        .unwrap_or_default();
    let name = format!("{stem_clean}{set_part}_{suffix}.png");
    if name.len() > MAX_NAME_BYTES {
        return Err(ExportError::InvalidName(name));
    }
    Ok(name)
}

/// 計画した 1 画像。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedFile {
    /// セットの番号（渡した並びの）。
    pub set: usize,
    /// テンプレートの画像の番号。
    pub image: usize,
    pub file_name: String,
}

/// 計画に渡す 1 セット。
#[derive(Clone, Copy)]
pub struct PlanSet<'a> {
    /// セットが複数のときだけ Some（ファイル名に入る）。
    pub name: Option<&'a str>,
    pub document: &'a Document,
    /// 焼いた AO があるか（AO を読む画像を書くかに効く）。
    pub has_occlusion: bool,
}

/// 全セットの、書く画像（読むものがある画像だけ。[`should_write`]）とそのファイル名。
pub fn plan_template(
    stem: &str,
    sets: &[PlanSet<'_>],
    template: &ExportTemplate,
) -> Result<Vec<PlannedFile>, ExportError> {
    let mut planned = Vec::new();
    for (s, set) in sets.iter().enumerate() {
        for (i, image) in template.images.iter().enumerate() {
            if should_write(set.document, image, set.has_occlusion) {
                planned.push(PlannedFile {
                    set: s,
                    image: i,
                    file_name: file_name(stem, set.name, image)?,
                });
            }
        }
    }
    Ok(planned)
}

/// 同じファイル名（大文字小文字を区別しない）になる名前（Unity 版の重なりの確かめと同じ）。
pub fn clashes<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut clashing: Vec<String> = Vec::new();
    for name in names {
        let key = name.to_lowercase();
        if !seen.insert(key) && !clashing.iter().any(|c| c.eq_ignore_ascii_case(name)) {
            clashing.push(name.to_string());
        }
    }
    clashing
}

/// `dir` にもうある（置き換えることになる）ファイル。フォルダやリンクも含む（[`write_images`] はそれを置き換えない）。
pub fn existing_files<'a>(dir: &Path, names: impl IntoIterator<Item = &'a str>) -> Vec<PathBuf> {
    names
        .into_iter()
        .map(|n| dir.join(n))
        .filter(|p| fs::symlink_metadata(p).is_ok())
        .collect()
}

// ───────── 書く ─────────

/// 画像の中身（straight RGBA8、行は下から上）を `produce(i)` から 1 枚ずつ受け取り、`files[i]` の名前で `dir` へ PNG として書く
/// （手順はモジュールの説明）。中身は 1 枚ずつしか持たない。
pub fn write_images(
    dir: &Path,
    files: &[ExportFile<'_>],
    options: &WriteOptions<'_>,
    mut produce: impl FnMut(usize) -> Result<Vec<u8>, ExportError>,
) -> Result<Vec<WrittenImage>, ExportError> {
    write_images_inner(dir, files, options, &mut produce, &mut |_, _| Ok(()))
}

/// 試験が各段で失敗を差し込む口（`phase(段, 一時ファイルか行き先)`）。
type Phase<'a> = &'a mut dyn FnMut(&str, &Path) -> Result<(), ExportError>;

/// 一時ファイル。置き換えるまでの間、持ち主が消えれば（失敗・取消・パニック）消す。
struct Pending {
    temp: PathBuf,
    target: PathBuf,
    committed: bool,
}

impl Drop for Pending {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.temp);
        }
    }
}

fn io(what: &str, path: &Path, e: std::io::Error) -> ExportError {
    ExportError::Io(format!("{what}（{}）: {e}", path.display()))
}

fn cancelled(options: &WriteOptions<'_>) -> bool {
    options.cancel.is_some_and(|c| c.load(Ordering::Relaxed))
}

#[doc(hidden)]
pub fn write_images_inner(
    dir: &Path,
    files: &[ExportFile<'_>],
    options: &WriteOptions<'_>,
    produce: &mut dyn FnMut(usize) -> Result<Vec<u8>, ExportError>,
    phase: Phase<'_>,
) -> Result<Vec<WrittenImage>, ExportError> {
    // (1) 作る前に断れることは全部ここで
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    for f in files {
        if f.name.is_empty()
            || f.name == "."
            || f.name == ".."
            || sanitize(&f.name) != f.name
            || f.name.len() > MAX_NAME_BYTES
        {
            return Err(ExportError::InvalidName(f.name.clone()));
        }
        if f.width == 0 || f.height == 0 || f.width > MAX_SIDE || f.height > MAX_SIDE {
            return Err(ExportError::InvalidImage(format!(
                "{}: 大きさは 1〜{MAX_SIDE}（{} × {}）",
                f.name, f.width, f.height
            )));
        }
    }
    let clash = clashes(names.iter().copied());
    if !clash.is_empty() {
        return Err(ExportError::NameClash(clash));
    }
    let mut existing = Vec::new();
    for f in files {
        let path = dir.join(&f.name);
        match fs::symlink_metadata(&path) {
            Ok(m) if m.is_file() => existing.push(path),
            Ok(_) => return Err(ExportError::NotAFile(path)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io("行き先を調べられない", &path, e)),
        }
    }
    if options.overwrite == Overwrite::Refuse && !existing.is_empty() {
        return Err(ExportError::WouldReplace(existing));
    }
    if cancelled(options) {
        return Err(ExportError::Cancelled);
    }

    // (2) 1 枚ずつ作り、一時ファイルへ書き、読み戻して確かめる
    let mut pending: Vec<Pending> = Vec::with_capacity(files.len());
    for (i, f) in files.iter().enumerate() {
        if cancelled(options) {
            return Err(ExportError::Cancelled);
        }
        let rgba = produce(i)?;
        let expected = f.width as usize * f.height as usize * 4;
        if rgba.len() != expected {
            return Err(ExportError::InvalidImage(format!(
                "{}: 中身は幅 × 高さ × 4 バイト（{} バイトのはずが {}）",
                f.name,
                expected,
                rgba.len()
            )));
        }
        let png = crate::composite_png::encode_export(&rgba, f.width, f.height)
            .map_err(|e| ExportError::InvalidImage(format!("{}: {e}", f.name)))?;
        fs::create_dir_all(dir).map_err(|e| io("フォルダを作れない", dir, e))?;
        let nonce = NEXT.fetch_add(1, Ordering::Relaxed);
        // 行き先の名前から切り離す（名前が上限いっぱいでも一時ファイルを作れるように）
        let temp = dir.join(format!(
            ".pigmentra-export-{}-{nonce}.pending~",
            std::process::id()
        ));
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)
            .map_err(|e| io("一時ファイルを作れない", &temp, e))?;
        // 作れたからは自分のもの。以降の失敗・取消・パニックでは、持ち主（guard）が消える
        let guard = Pending {
            temp: temp.clone(),
            target: dir.join(&f.name),
            committed: false,
        };
        file.write_all(&png).map_err(|e| io("書けない", &temp, e))?;
        file.sync_all()
            .map_err(|e| io("書き出しを確定できない", &temp, e))?;
        drop(file);
        drop(png);
        phase("flushed", &temp)?;
        verify_png(&temp, &rgba, f.width, f.height)?;
        phase("verified", &temp)?;
        pending.push(guard);
    }
    if cancelled(options) {
        return Err(ExportError::Cancelled);
    }
    phase("before-commit", dir)?;

    // (3) 置き換える。ここから先は止めない
    let mut written: Vec<WrittenImage> = Vec::with_capacity(files.len());
    let mut failure: Option<ExportError> = None;
    for (f, p) in files.iter().zip(pending.iter_mut()) {
        match phase("before-rename", &p.target)
            .and_then(|()| commit(p, options.overwrite, &mut *phase))
        {
            Ok(replaced) => written.push(WrittenImage {
                path: p.target.clone(),
                file_name: f.name.clone(),
                suffix: f.image.suffix().to_string(),
                kind: f.image.kind(),
                srgb: f.image.srgb(),
                normal_map: f.image.normal_map(),
                alpha_is_transparency: f.image.alpha_is_transparency(),
                width: f.width,
                height: f.height,
                replaced,
            }),
            Err(e) => {
                failure = Some(e);
                break;
            }
        }
    }
    let Some(cause) = failure else {
        return Ok(written);
    };
    // 新しく作った分は消す（元からあったファイルではない）。置き換えた分は戻せないので知らせる
    let mut kept = Vec::new();
    for w in written {
        if w.replaced {
            kept.push(w);
        } else {
            let _ = fs::remove_file(&w.path);
        }
    }
    if kept.is_empty() {
        Err(cause)
    } else {
        Err(ExportError::Partial {
            written: kept,
            cause: cause.to_string(),
        })
    }
}

/// 一時ファイルを行き先へ。置き換えた（元からあった）なら true。
fn commit(p: &mut Pending, overwrite: Overwrite, phase: Phase<'_>) -> Result<bool, ExportError> {
    let target = p.target.clone();
    let existed = match fs::symlink_metadata(&target) {
        Ok(m) if m.is_file() => true,
        Ok(_) => return Err(ExportError::NotAFile(target)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(io("行き先を調べられない", &target, e)),
    };
    match overwrite {
        Overwrite::Replace => {
            fs::rename(&p.temp, &target).map_err(|e| io("置き換えられない", &target, e))?;
            p.committed = true;
            Ok(existed)
        }
        Overwrite::Refuse => {
            if existed {
                return Err(ExportError::WouldReplace(vec![target]));
            }
            // 先にできていたら断る（調べてから置くまでの間に作られても上書きしない）
            phase("before-link", &target)?;
            match fs::hard_link(&p.temp, &target) {
                Ok(()) => {
                    let _ = fs::remove_file(&p.temp);
                    p.committed = true;
                    Ok(false)
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    Err(ExportError::WouldReplace(vec![target]))
                }
                Err(_) => {
                    // ハードリンクを作れないファイルシステム: 調べ直してから置く（間に作られる隙は残る）
                    if fs::symlink_metadata(&target).is_ok() {
                        return Err(ExportError::WouldReplace(vec![target]));
                    }
                    fs::rename(&p.temp, &target).map_err(|e| io("置けない", &target, e))?;
                    p.committed = true;
                    Ok(false)
                }
            }
        }
    }
}

/// 書いた PNG を読み戻し、1 行ずつ画像と照らす（CRC・zlib の検査も通る。ファイルは上の行から、画像は下の行から）。
fn verify_png(path: &Path, rgba: &[u8], width: u32, height: u32) -> Result<(), ExportError> {
    let file = File::open(path).map_err(|e| io("読み戻せない", path, e))?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_limits(png::Limits {
        bytes: crate::MAX_ENTRY_BYTES,
    });
    let mut reader = decoder
        .read_info()
        .map_err(|e| ExportError::Verify(format!("ヘッダー: {e}")))?;
    {
        let info = reader.info();
        if info.width != width
            || info.height != height
            || info.color_type != png::ColorType::Rgba
            || info.bit_depth != png::BitDepth::Eight
            || info.interlaced
        {
            return Err(ExportError::Verify("ヘッダーが違う".into()));
        }
    }
    let stride = width as usize * 4;
    for top in 0..height as usize {
        let row = reader
            .next_row()
            .map_err(|e| ExportError::Verify(format!("{top} 行目: {e}")))?
            .ok_or_else(|| ExportError::Verify(format!("{top} 行目が無い")))?;
        let source = &rgba[(height as usize - 1 - top) * stride..][..stride];
        if row.data() != source {
            return Err(ExportError::Verify(format!("{top} 行目の画素が違う")));
        }
    }
    reader
        .finish()
        .map_err(|e| ExportError::Verify(format!("終端: {e}")))?;
    Ok(())
}

// ───────── 1 セットぶん ─────────

/// 書き出しの塗り広げ（UV の外へ。`pigmentra_core::padding`）。
#[derive(Clone, Copy, Debug)]
pub struct PaddingSpec<'a> {
    /// UV の三角形が覆うテクセルの印（[`padding::coverage`]。文書と同じ大きさ）。
    pub coverage: &'a [bool],
    pub reach: Reach,
}

/// 1 セットぶんの書き出しの入力。
#[derive(Clone, Copy)]
pub struct SetExport<'a> {
    /// 名前の元（プロジェクトのファイル名の拡張子なしなど。無ければ `Texture`）。
    pub stem: &'a str,
    /// セットが複数のときだけ Some。
    pub set_name: Option<&'a str>,
    pub document: &'a Document,
    /// 焼いた AO（1 テクセル 1 バイト。無いテクセルは 255）。無ければ None。
    pub occlusion: Option<&'a [u8]>,
    /// None なら塗り広げない。
    pub padding: Option<PaddingSpec<'a>>,
    /// 画像を作る作業と塗り広げの作業のメモリの上限（Unity 版は `PainterSettings.StrokeBudgetBytes`）。
    pub max_working_bytes: u64,
}

/// 塗り広げがどうなったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaddingOutcome {
    /// 頼まれなかった。
    NotRequested,
    /// 覆いが空（UV の三角形が 1 つも無い）なので掛けなかった。
    NoCoverage,
    /// 掛けた。
    Applied,
}

/// 1 セットぶんの書き出しの結果。
#[derive(Clone, Debug)]
pub struct TemplateReport {
    pub written: Vec<WrittenImage>,
    /// 読むものが無くて書かなかった画像の接尾辞。
    pub skipped: Vec<String>,
    pub padding: PaddingOutcome,
}

/// 1 セットの、テンプレートの画像のうち読むものがある画像を作って（塗り広げて）書く。何も書く画像が無ければフォルダも作らず空を返す。
pub fn write_template(
    dir: &Path,
    template: &ExportTemplate,
    set: &SetExport<'_>,
    options: &WriteOptions<'_>,
) -> Result<TemplateReport, ExportError> {
    write_template_inner(dir, template, set, options, &mut |_| {})
}

/// [`write_template`]。`after_build(i)` は i 枚目を作り終えて、塗り広げる前に呼ばれる（試験が取消の旗をそこで立てる口）。
#[doc(hidden)]
pub fn write_template_inner(
    dir: &Path,
    template: &ExportTemplate,
    set: &SetExport<'_>,
    options: &WriteOptions<'_>,
    after_build: &mut dyn FnMut(usize),
) -> Result<TemplateReport, ExportError> {
    let doc = set.document;
    let has_occlusion = set.occlusion.is_some();
    let mut files = Vec::new();
    let mut images = Vec::new();
    let mut skipped = Vec::new();
    for image in &template.images {
        if should_write(doc, image, has_occlusion) {
            files.push(ExportFile {
                name: file_name(set.stem, set.set_name, image)?,
                image,
                width: doc.width(),
                height: doc.height(),
            });
            images.push(image);
        } else {
            skipped.push(image.suffix().to_string());
        }
    }
    let padding = match set.padding {
        None => PaddingOutcome::NotRequested,
        Some(p) if !p.coverage.contains(&true) => PaddingOutcome::NoCoverage,
        Some(_) => PaddingOutcome::Applied,
    };
    if let Some(p) = set.padding {
        if p.coverage.len() as u64 != doc.width() as u64 * doc.height() as u64 {
            return Err(ExportError::Calc(CalcError::InvalidArgument(
                "覆いはキャンバスと同じ大きさ（幅 × 高さ）",
            )));
        }
    }
    let written = write_images(dir, &files, options, |i| {
        let pixels = build(doc, images[i], set.occlusion, set.max_working_bytes)?;
        after_build(i);
        match set.padding {
            Some(p) if padding == PaddingOutcome::Applied => Ok(padding::dilate_cancellable(
                &pixels,
                doc.width(),
                doc.height(),
                p.coverage,
                p.reach,
                set.max_working_bytes,
                options.cancel,
            )?),
            _ => Ok(pixels),
        }
    })?;
    Ok(TemplateReport {
        written,
        skipped,
        padding,
    })
}
