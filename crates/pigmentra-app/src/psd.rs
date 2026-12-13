//! PSD の読み込みと書き出し（RGB8 の PSD。Unity 版の `ImportPsd`・`ExportPsd` と同じ考え方）。コーデックは pigmentra-io の `psd`。
//!
//! - **読み込み**（新しいテクスチャセットか、今のセットの文書として）: **写しとしての取り込み**。別のスレッドで、ファイルを流して読み
//!   （`psd::import_copy`。原本のバイト列は持たない）、core の文書にする。グループ（入れ子・通過/分離）・塗りつぶし（単色）・調整・マスク・
//!   クリッピングは core のレイヤーになり、レイヤーのロック（lspf）は core のレイヤーのロックとして入る。合成に効かない情報は持たず、評価できない効果などはレイヤーの
//!   画素のまま取り込み、**無視・落とす・変わるものは、取り込む前に確認のウィンドウへレイヤーの名前と機能の名前で並べる**（0 件ならウィンドウを出さない。「取り込む」を
//!   押すまで何も入れない）。取り込めない（PSB・RGB8 以外・予算を超える・壊れている）ものだけ、何も変えずに理由を結果のウィンドウで見せる。レイヤーの数・
//!   画素の上限は設定の「レイヤーのメモリ」の予算（`load_source_bytes`）から決まる。レイヤー ID は PSD のものを持つが、欠落・重複には新しい ID を振る
//!   （名前では結び付けない）。PSD の原本は書き換えない（取り込んだファイルへ書き出すときは置き換える前に確かめ、書き出しはいつも新しい PSD）。
//!   今のセットの文書を替える読み込みは、確かめを終えて入れるときに描いている最中か、読んでいる間に文書が変わっていれば入れない
//!   （描きかけのストロークを取り残さず、描いたものを黙って捨てない）。
//! - **書き出し**（今の文書）: チャンネルごとに 1 つの PSD を書く（ウィンドウで方式とチャンネルを選ぶ。既定は Color だけを「焼き込んで書く」）。
//!   ラスター・グループ・単色の塗りつぶし・調整・クリッピング・マスク（有効/無効・濃度）・レイヤーのロックは PSD の形で書き、PSD に形の無いもの
//!   （フィルター・Generator・画像・パス・反転したマスク・半透明の塗りつぶし・クリッピングされたグループなど）は、評価した画素にして書く・
//!   刻みへ丸める・落とすのどれかにして、書く前の確認のウィンドウにレイヤーの名前つきで全部並べる（利用者が「書く」を押すまで何も書かない。黙って捨てない）。
//!   文書は 1 バイトも変えない（効果は文書に残る。書き出しは写し）。始めるときに文書の写し（履歴の無い、タイルを共有する写し）を取り、
//!   計画・焼き込み・書き込みは別のスレッドで行う: 計画（何を焼くか）→ 確かめ → レイヤーを 1 枚ずつ評価して RLE で圧縮し、一時ファイルへ流して書く →
//!   一時ファイルを流して読み戻して確かめる（`psd::verify_stream`）→ 最後に置き換え。メモリにはレイヤー 1 枚ぶんだけを持つので、実物の大きさ（4096²・
//!   数十レイヤー）の文書を書ける。キャンバス・レイヤーの記録の数の上限は設定の「レイヤーのメモリ」の予算（`load_source_bytes`。取り込みと同じ）から決まり、
//!   PSD の 2 GiB は圧縮したあとの大きさで書きながら見る。超えたらレイヤーの名前つきの理由（`Overrun`）で断り、一時ファイルは残さない。
//!   取り込んだ PSD と同じファイル・複数のチャンネルで名前が重なるファイルは、置き換える前に確かめる。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use pigmentra_core::{Channel, Document};
use pigmentra_io::psd::{
    self, CopyOptions, CopyOutcome, CopyRefusal, ExportControl, ExportError, ExportMode,
    ExportNote, ExportOptions, ExportPlan, ImportNote, Overrun,
};

use crate::features::{Feature, PollStage};
use crate::jobs::CloseJob;
use crate::jobs::{JobCard, JobSpec, Polled, Worker};
use crate::lang::Lang;
use crate::notice::{Kind as NoticeKind, Source};
use crate::psd_export::blocker_text;
use crate::sets::{guid_string, unique_name, MaterialRef};
use crate::state::{Action, AppState, DialogRequest};
use crate::userfiles::same_file;

/// 取り込み・書き出しの計画・書き込みのスレッドのスタック。グループの入れ子（文書は `MAX_GROUP_DEPTH` 段まで。取り込みは統合画像と
/// 照らすために合成し、書き出しは計画で再帰する）の再帰に足りる大きさ（合成の実測は `MAX_GROUP_DEPTH` の説明: 64 段は Linux で 320KB。
/// 計画・書き込みの再帰は測っていない。8MiB は標準の 2MiB より大きく取った余裕）。
const PSD_THREAD_STACK: usize = 8 * 1024 * 1024;

/// PSD の仕事のスレッドの作り方（名前と、大きなスタック）。
fn psd_thread(name: &str) -> std::thread::Builder {
    std::thread::Builder::new()
        .name(name.into())
        .stack_size(PSD_THREAD_STACK)
}

/// 読み込んだ PSD の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PsdTarget {
    /// 新しいテクスチャセットとして足す。
    NewSet,
    /// 今のセットの文書を、読み込んだ文書に替える（今の文書は Undo で戻せない）。
    CurrentSet,
}

/// PSD の操作（`Action::Psd`）。
#[derive(Clone, Debug, PartialEq)]
pub enum PsdAction {
    /// 読み込む PSD を選ぶウィンドウを頼む。
    ImportDialog(PsdTarget),
    /// PSD を読み込む（別のスレッド）。
    Import { path: PathBuf, target: PsdTarget },
    /// 書き出しの設定のウィンドウ（方式・チャンネル）を開く。
    ExportDialog,
    /// 設定のウィンドウで方式を選ぶ。
    SetExportMode(ExportMode),
    /// 設定のウィンドウでチャンネルを入れる・外す（最後の 1 つは外せない）。
    ToggleExportChannel(Channel),
    /// 設定のウィンドウの「やめる」。
    CancelExportOptions,
    /// 設定のウィンドウの「書き出し…」: 書き出す先を選ぶウィンドウを頼む（ウィンドウは閉じる）。
    ChooseExportFile,
    /// 今の文書を、選んだ設定で PSD に書き出す（先のファイルが決まった）。複数のチャンネルでは `<名前>_<チャンネル>.psd` を並べて書く。
    Export(PathBuf),
    /// 取り込みの確かめ（無視・落とす・変わるもの）の「取り込む」。
    ConfirmImport,
    /// 取り込みの確かめの「やめる」。
    CancelImport,
    /// 置き換える確かめの「置き換える」。
    ConfirmReplace,
    /// 置き換える確かめの「やめる」。
    CancelConfirm,
    /// 書く前の確かめ（焼く・丸める・落とす）の「書く」。
    ConfirmWrite,
    /// 書く前の確かめの「やめる」。
    CancelWrite,
    /// 読み書きの取消。
    Cancel,
    /// 結果のウィンドウを閉じる。
    DismissReport,
}

/// 結果のウィンドウの 1 行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// 注意（読み込めない理由・見え方が変わる所）か、お知らせか。
    pub warning: bool,
    pub text: String,
    /// 行のツールチップ（説明はここに置く）。
    pub tooltip: Option<String>,
}
impl Line {
    fn new(warning: bool, text: impl Into<String>) -> Self {
        Self {
            warning,
            text: text.into(),
            tooltip: None,
        }
    }
}

/// 読み書きの結果（ウィンドウに出す）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub importing: bool,
    pub file: String,
    /// 読み込めた・書けた。
    pub ok: bool,
    /// ウィンドウの見出しの下の 1 行（名前・状態・短い理由）。
    pub summary: String,
    pub lines: Vec<Line>,
}

enum Output {
    Imported {
        doc: Box<Document>,
        notes: Vec<ImportNote>,
    },
    /// 取り込めない理由（何も変えない）。
    Refused(CopyRefusal),
    /// 計画ができた（書く前の確かめか、すぐ書く）。
    Planned(Box<Run>),
    /// 書いた PSD（ファイルと大きさ）。
    Exported { files: Vec<(PathBuf, usize)> },
}

/// 別のスレッドの仕事が失敗した理由。文は画面の言語で作り（`text`）、取消などの判定は文字列でなく種類で見る。
#[derive(Debug)]
#[doc(hidden)]
pub enum Failure {
    /// 利用者の取消。
    Canceled,
    /// 仕事のスレッドが結果を返さずに止まった。
    Stopped,
    /// ファイルの読み書きの失敗。
    File(std::io::Error),
    /// 書き出しの中の失敗（予算・書けない中身など。取消は `Canceled`）。
    Export(pigmentra_io::Error),
    /// 書いた PSD を読み戻して確かめたが、読めなかった（壊れている・取り込みで落とすものがある・長さが合わない）。
    Unreadable(pigmentra_io::Error),
    /// 予算・形式の上限（キャンバス・レイヤーの数・画素の合計・ファイルの 2 GiB）で書けない。レイヤーの名前つき。
    Overrun(Overrun),
    /// 置き換えの途中で失敗した。先の `done` 個は置き換わっている。
    PartlyReplaced { done: usize, cause: std::io::Error },
    /// 上のどれでもない理由（日本語・英語）。
    Message { ja: String, en: String },
}

impl Failure {
    /// 言語ごとの文（呼ぶ側が言語ごとに .ftl の文から作る）。
    #[doc(hidden)]
    pub fn keyed(text: impl Fn(Lang) -> String) -> Self {
        Self::Message {
            ja: text(Lang::Ja),
            en: text(Lang::En),
        }
    }

    /// ウィンドウと状態の帯に出す理由。`importing` は取消のとき「何も書いていません」を付けるかの違いだけ。
    #[doc(hidden)]
    pub fn text(&self, lang: Lang, importing: bool) -> String {
        match self {
            Self::Canceled if importing => lang.t("psd-cancelled").into(),
            Self::Canceled => lang.t("psd-cancelled-nothing-was-written").into(),
            Self::Stopped => lang.t("psd-the-psd-job-stopped").into(),
            Self::File(e) => lang.file_error(e),
            Self::Export(e) => lang.io_error(e),
            Self::Unreadable(e) => {
                lang.with_reason(lang.t("psd-cannot-read-back-the-psd"), lang.io_error(e))
            }
            Self::Overrun(over) => overrun_text(lang, over),
            Self::PartlyReplaced { done, cause } => {
                let cause = lang.file_error(cause);
                lang.f(
                    "psd-failed-partway-through-replacing-earlier",
                    &[("cause", &cause), ("done", &done)],
                )
            }
            Self::Message { ja, en } => lang.pick(ja.clone(), en.clone()),
        }
    }

    /// 理由のツールチップ（予算で断ったものは、設定で上げられること。説明はここに置く）。
    #[doc(hidden)]
    pub fn tooltip(&self, lang: Lang) -> Option<String> {
        let Self::Overrun(over) = self else {
            return None;
        };
        Some(overrun_tooltip(lang, over).into())
    }
}

/// 予算・形式の上限で書けない理由（レイヤーの名前つき。取り込みの断りと同じ言い回し）。
fn overrun_text(lang: Lang, over: &Overrun) -> String {
    match over {
        Overrun::Canvas { width, height } => lang.f(
            "psd-canvas-too-large",
            &[("width", &width), ("height", &height)],
        ),
        Overrun::Side {
            width,
            height,
            limit,
        } => lang.f(
            "psd-canvas-side-too-long-up",
            &[("width", &width), ("height", &height), ("limit", &limit)],
        ),
        Overrun::Layers { count, limit } => lang.f(
            "psd-too-many-layers-limit",
            &[("value", &count), ("limit", &limit)],
        ),
        Overrun::Memory { layer } if layer.is_empty() => lang.t("psd-pixel-budget-exceeded").into(),
        Overrun::Memory { layer } => {
            lang.f("psd-layer-memory-budget-exceeded-at", &[("layer", &layer)])
        }
        Overrun::Extra => lang.t("psd-layer-extra-data-exceeds-the").into(),
        Overrun::FileSize { layer } if layer.is_empty() => {
            lang.t("psd-the-psd-would-exceed-2").into()
        }
        Overrun::FileSize { layer } => {
            lang.f("psd-writing-would-make-the-psd", &[("layer", &layer)])
        }
    }
}

/// 上限の理由のツールチップ: 予算で断ったものは設定で上げられること、PSD の 2 GiB・辺 30000 は形式の上限であること。
fn overrun_tooltip(lang: Lang, over: &Overrun) -> &'static str {
    match over {
        Overrun::FileSize { .. } => lang.t("psd-a-psd-file-is-limited-tip"),
        Overrun::Side { .. } if !over.raised_by_budget() => lang.t("psd-a-psd-side-is-limited-tip"),
        Overrun::Layers { .. } => lang.t("psd-the-limit-follows-layer-memory-tip"),
        _ => lang.t("psd-the-limit-follows-layer-memory-2-tip"),
    }
}

enum Kind {
    Import(PsdTarget),
    /// 書き出し（計画の仕事も、書く仕事も）。
    Export,
}

struct Job {
    kind: Kind,
    file: String,
    worker: Worker<Result<Output, Failure>>,
    /// 今のセットの文書を替える読み込みが始まったときの、セットの uid・文書の ID・版（読んでいる間に変わっていたら入れない）。
    guard: Option<(u32, u128, u64)>,
}

/// 書き出しの設定（ウィンドウで選ぶ）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportSettings {
    /// 方式。
    pub mode: ExportMode,
    /// 書くチャンネル（番号の順。1 つ以上）。
    pub channels: Vec<Channel>,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            mode: ExportMode::Bake,
            channels: vec![Channel::Color],
        }
    }
}

/// 置き換える確かめ（書き出す先として選んだファイルと、置き換えるファイルの一覧）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replace {
    /// 書き出す先として選んだファイル（「置き換える」で同じ書き出しをもう一度始める）。
    pub path: PathBuf,
    /// 置き換えるファイル。
    pub files: Vec<PathBuf>,
    /// 取り込んだ PSD を含む。
    pub imported: bool,
}

/// 1 回の書き出し: 計画した文書の写しと、書く先・計画（`targets` と `plans` は同じ並び）。
pub struct Run {
    snapshot: Arc<Document>,
    targets: Vec<(Channel, PathBuf)>,
    plans: Vec<ExportPlan>,
    /// 選んだファイルの名前（札・ウィンドウの見出しの下）。
    file: String,
    /// 書き出しに許すレイヤーの画素のバイト数（設定の「レイヤーのメモリ」。始めたときの値）。
    budget: u64,
}

/// 書く前の確かめ（焼く・丸める・落とす）の待ち。
pub struct NotesConfirm {
    run: Run,
}

impl NotesConfirm {
    /// 計画した文書の写し（チャンネルの名前を引く）。
    pub fn document(&self) -> &Document {
        &self.run.snapshot
    }
    /// 選んだファイルの名前。
    pub fn file(&self) -> &str {
        &self.run.file
    }
    /// チャンネルごとの注記（書く順）。注記の無いチャンネルは含めない。
    pub fn sections(&self) -> Vec<(Channel, Vec<ExportNote>)> {
        self.run
            .targets
            .iter()
            .zip(&self.run.plans)
            .filter(|(_, p)| !p.notes.is_empty())
            .map(|((c, _), p)| (*c, p.notes.clone()))
            .collect()
    }
}

/// PSD の状態。
#[derive(Default)]
pub struct PsdState {
    pub report: Option<Report>,
    /// 取り込んだ PSD の場所（同じファイルへ書き出すときに確かめる）。
    pub imported: Vec<PathBuf>,
    /// 置き換えるかの確かめ。
    pub confirm: Option<Replace>,
    /// 取り込みの確かめ（無視・落とす・変わるもの）の待ち。読んだ文書をここに持ち、「取り込む」で入れる。
    pub import_check: Option<crate::psd_import::ImportCheck>,
    /// 書き出しの設定と、そのウィンドウ。
    pub export: ExportSettings,
    pub options_open: bool,
    pub options_scroll: f32,
    /// 書く前の確かめ（焼く・丸める・落とす）の待ち。
    pub notes_confirm: Option<NotesConfirm>,
    job: Option<Job>,
    /// 試験用: 次の仕事を、取消が来るまで始めずに止めておく（始めるときに下ろす）。
    #[doc(hidden)]
    pub park_next: bool,
    /// 試験用: 次の書く仕事（確かめのあと）を、取消が来るまで始めずに止めておく。
    #[doc(hidden)]
    pub park_write: bool,
}

/// 進み具合（仕事の札）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub importing: bool,
    pub file: String,
    pub canceling: bool,
}

impl PsdState {
    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    /// ほかの道（Live Link の元の絵）で取り込んだ PSD の場所を覚える（同じファイルへ書き出すときに確かめる）。走っている取り込みは
    /// 失敗・取消で最後の 1 つを外すので、先頭に入れる。
    pub(crate) fn remember_imported(&mut self, path: PathBuf) {
        self.imported.insert(0, path);
    }

    pub fn progress(&self) -> Option<Progress> {
        let job = self.job.as_ref()?;
        Some(Progress {
            importing: matches!(job.kind, Kind::Import(_)),
            file: job.file.clone(),
            canceling: job.worker.is_canceled(),
        })
    }
}

/// PSD の取り込み・書き出し（札・閉じる前の確かめ・止める）。置き換え・設定・書く前・取り込みの確認のウィンドウは、キーの割り当てを止める。
pub(crate) const JOB: JobSpec = JobSpec {
    repaint: true,
    card: Some(|app, lang| {
        let p = app.psd.progress()?;
        Some(JobCard {
            text: format!(
                "{} — {}",
                if p.importing {
                    lang.t("psd-reading-psd")
                } else {
                    lang.t("psd-writing-psd")
                },
                p.file
            ),
            fraction: None,
            cancel: Some(Action::Psd(PsdAction::Cancel)),
            canceling: p.canceling,
        })
    }),
    close: Some(|app| {
        let progress = app.psd.progress()?;
        Some(if progress.importing {
            CloseJob::PsdImport
        } else {
            CloseJob::PsdExport
        })
    }),
    cancel: Some(|app| app.apply(Action::Psd(PsdAction::Cancel))),
    poll_while_stopping: Some(AppState::poll_psd),
    modal: Some(|app| {
        app.psd.confirm.is_some()
            || app.psd.options_open
            || app.psd.notes_confirm.is_some()
            || app.psd.import_check.is_some()
    }),
    ..JobSpec::new("psd", |app| app.psd.is_busy())
};

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// ファイル名からセットの名前の元を作る（拡張子を除き、制御文字は `_` に、長すぎれば 128 文字まで。空なら "PSD"）。
#[doc(hidden)]
pub fn set_name_from(file: &str) -> String {
    let stem: String = Path::new(file)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_control() { '_' } else { c })
        .take(128)
        .collect();
    if stem.trim().is_empty() {
        "PSD".into()
    } else {
        stem.trim().to_owned()
    }
}

/// 書き出す先のファイル（チャンネルごと）。1 つのチャンネルは選んだファイルそのまま、複数のチャンネルは `<名前>_<チャンネル>.psd` を並べる
/// （名前は選んだファイルの拡張子を除いたもの。チャンネルの綴りは書き出しの画像と同じ）。名前が重なるときは理由を返す。
fn export_targets(
    doc: &Document,
    path: &Path,
    channels: &[Channel],
) -> Result<Vec<(Channel, PathBuf)>, String> {
    if let [only] = channels {
        return Ok(vec![(*only, path.to_path_buf())]);
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Texture".into());
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let targets: Vec<(Channel, PathBuf)> = channels
        .iter()
        .map(|c| {
            (
                *c,
                dir.join(format!(
                    "{stem}_{}.psd",
                    crate::export::channel_suffix(doc, *c)
                )),
            )
        })
        .collect();
    let mut seen: Vec<String> = Vec::new();
    for (_, p) in &targets {
        let name = file_name(p).to_lowercase();
        if seen.contains(&name) {
            return Err(name);
        }
        seen.push(name);
    }
    Ok(targets)
}

/// 書き出しの設定のうち、文書にあるチャンネルだけ（空なら Color）。
fn export_channels(doc: &Document, settings: &ExportSettings) -> Vec<Channel> {
    let have = doc.channels();
    let mut channels: Vec<Channel> = settings
        .channels
        .iter()
        .copied()
        .filter(|c| have.contains(c))
        .collect();
    if channels.is_empty() {
        channels.push(Channel::Color);
    }
    channels
}

/// 書き出す先を選ぶウィンドウに出す初めのファイル名（1 つのチャンネルが Color 以外なら末尾にチャンネルの名前）。
pub fn default_export_name(state: &AppState) -> String {
    let stem = crate::export::stem(state);
    let base = if state.session.sets.len() > 1 {
        format!("{stem}_{}", state.session.sets.current().name)
    } else {
        stem
    };
    match export_channels(&state.session.doc, &state.psd.export).as_slice() {
        [only] if *only != Channel::Color => {
            format!(
                "{base}_{}.psd",
                crate::export::channel_suffix(&state.session.doc, *only)
            )
        }
        _ => format!("{base}.psd"),
    }
}

impl AppState {
    pub fn psd_apply(&mut self, action: PsdAction) {
        let lang = self.lang;
        let stroking = self.is_stroking();
        let refuse =
            |s: &mut AppState| s.refuse(Source::Psd, crate::lang::refusals::during_stroke(lang));
        match action {
            PsdAction::ImportDialog(target) => {
                if stroking {
                    return refuse(self);
                }
                if target == PsdTarget::CurrentSet {
                    if let Some(reason) = self.read_only_reason() {
                        self.refuse(
                            Source::Psd,
                            crate::lang::refusals::read_only_set(lang, reason),
                        );
                        return;
                    }
                }
                self.outbox.dialog_request = Some(DialogRequest::PsdImport(target));
            }
            PsdAction::Import { path, target } => {
                if stroking {
                    return refuse(self);
                }
                self.start_psd_import(&path, target);
            }
            PsdAction::ExportDialog => {
                if stroking {
                    return refuse(self);
                }
                if let Some(reason) = self.read_only_reason() {
                    self.refuse(
                        Source::Psd,
                        crate::lang::refusals::read_only_set(lang, reason),
                    );
                    return;
                }
                // 文書にあるチャンネルだけを残す（消したユーザーチャンネルを選んだままにしない）
                self.psd.export.channels = export_channels(&self.session.doc, &self.psd.export);
                self.psd.options_scroll = 0.0;
                self.psd.options_open = true;
            }
            PsdAction::SetExportMode(mode) => self.psd.export.mode = mode,
            PsdAction::ToggleExportChannel(c) => {
                let channels = &mut self.psd.export.channels;
                if let Some(at) = channels.iter().position(|x| *x == c) {
                    // 最後の 1 つは外せない（書くチャンネルが無くならない）
                    if channels.len() > 1 {
                        channels.remove(at);
                    }
                } else {
                    channels.push(c);
                    channels.sort();
                }
            }
            PsdAction::CancelExportOptions => self.psd.options_open = false,
            PsdAction::ChooseExportFile => {
                if stroking {
                    return refuse(self);
                }
                self.psd.options_open = false;
                self.outbox.dialog_request = Some(DialogRequest::PsdExport);
            }
            PsdAction::Export(path) => {
                if stroking {
                    return refuse(self);
                }
                self.start_psd_export(&path, false);
            }
            PsdAction::ConfirmImport => {
                if let Some(check) = self.psd.import_check.take() {
                    let crate::psd_import::ImportCheck {
                        doc,
                        file,
                        target,
                        guard,
                        ..
                    } = check;
                    self.install_checked(*doc, &file, target, guard);
                }
            }
            PsdAction::CancelImport => {
                if self.psd.import_check.take().is_some() {
                    self.psd.imported.pop();
                    self.info(Source::Psd, lang.t("psd-psd-import-canceled"));
                }
            }
            PsdAction::ConfirmReplace => {
                if let Some(replace) = self.psd.confirm.take() {
                    self.start_psd_export(&replace.path, true);
                }
            }
            PsdAction::CancelConfirm => {
                if self.psd.confirm.take().is_some() {
                    self.info(Source::Psd, lang.t("psd-psd-export-canceled"));
                }
            }
            PsdAction::ConfirmWrite => {
                if let Some(confirm) = self.psd.notes_confirm.take() {
                    self.start_psd_write(confirm.run);
                }
            }
            PsdAction::CancelWrite => {
                if self.psd.notes_confirm.take().is_some() {
                    self.info(Source::Psd, lang.t("psd-psd-export-canceled"));
                }
            }
            PsdAction::Cancel => {
                if let Some(job) = &self.psd.job {
                    job.worker.cancel();
                    self.info(Source::Psd, lang.t("psd-canceling-the-psd-job"));
                }
            }
            PsdAction::DismissReport => self.psd.report = None,
        }
    }

    fn start_psd_import(&mut self, path: &Path, target: PsdTarget) {
        let lang = self.lang;
        if self.psd.job.is_some() || self.psd.import_check.is_some() {
            self.refuse(Source::Psd, lang.t("psd-a-psd-job-is-running"));
            return;
        }
        if target == PsdTarget::CurrentSet {
            if let Some(reason) = self.read_only_reason() {
                self.refuse(
                    Source::Psd,
                    crate::lang::refusals::read_only_set(lang, reason),
                );
                return;
            }
        }
        // 新しいセットとして足す PSD は、セットの数の上限に当たっているなら、読み始める前に断る
        if target == PsdTarget::NewSet && self.session.sets.len() >= crate::newproject::MAX_SETS {
            self.refuse(Source::Psd, crate::lang::refusals::set_limit(lang));
            return;
        }
        let path_owned = path.to_path_buf();
        let park = std::mem::take(&mut self.psd.park_next);
        // レイヤーの数・画素の上限は、設定の「レイヤーのメモリ」の予算から決める（.pgt を開くときと同じ）
        let budget = self.load_source_bytes();
        let spawned = Worker::spawn_on(
            psd_thread("pigmentra-psd-import"),
            Arc::default(),
            move |tx, flag| {
                if park {
                    crate::windows::park_until_canceled(flag.flag());
                }
                let _ = tx.send(import_worker(&path_owned, budget, flag.flag()));
            },
        );
        let worker = match spawned {
            Ok(w) => w,
            Err(e) => {
                self.fail(
                    Source::Psd,
                    lang.with_reason(lang.t("psd-cannot-read-the-psd"), lang.thread_error(&e)),
                );
                return;
            }
        };
        let file = file_name(path);
        self.info(Source::Psd, lang.f("psd-reading-psd-2", &[("file", &file)]));
        let guard = (target == PsdTarget::CurrentSet).then(|| {
            (
                self.session.sets.current().uid,
                self.session.doc.id(),
                self.session.doc.revision(),
            )
        });
        self.psd.job = Some(Job {
            kind: Kind::Import(target),
            file,
            worker,
            guard,
        });
        // 取り込んだ場所を覚える（同じファイルへ書き出すときに確かめる）
        self.psd.imported.push(path.to_path_buf());
    }

    /// 書き出せない理由をウィンドウ（結果のウィンドウ）に並べ、何も書かない。
    /// `kind` は知らせの種類（読むだけのセットは断り、名前の重なり・予算・書けない場所は失敗）。
    fn refuse_psd_export(&mut self, kind: NoticeKind, file: &str, why: Vec<String>) {
        let lines = why.into_iter().map(|text| Line::new(true, text)).collect();
        self.refuse_psd_export_lines(kind, file, lines)
    }

    /// `refuse_psd_export` の、行にツールチップ（設定で上げられること）が付くもの。
    fn refuse_psd_export_lines(&mut self, kind: NoticeKind, file: &str, lines: Vec<Line>) {
        let lang = self.lang;
        let text = lang.with_reason(
            lang.t("psd-cannot-export-psd"),
            lines.first().map(|l| l.text.clone()).unwrap_or_default(),
        );
        self.notify(kind, Source::Psd, text);
        self.psd.report = Some(Report {
            importing: false,
            file: file.to_owned(),
            ok: false,
            summary: lang.t("psd-cannot-export-nothing-was-written").into(),
            lines,
        });
    }

    fn start_psd_export(&mut self, path: &Path, confirmed: bool) {
        let lang = self.lang;
        if self.psd.job.is_some() {
            self.refuse(Source::Psd, lang.t("psd-a-psd-job-is-running"));
            return;
        }
        let file = file_name(path);
        if let Some(reason) = self.read_only_reason() {
            let why = vec![crate::lang::refusals::read_only_set(lang, reason)];
            return self.refuse_psd_export(NoticeKind::Refusal, &file, why);
        }
        let channels = export_channels(&self.session.doc, &self.psd.export);
        let mode = self.psd.export.mode;
        let targets = match export_targets(&self.session.doc, path, &channels) {
            Ok(t) => t,
            Err(name) => {
                let why = vec![lang.f(
                    "psd-the-channel-file-name-clashes",
                    &[("name", &lang.quote(&name))],
                )];
                return self.refuse_psd_export(NoticeKind::Error, &file, why);
            }
        };
        // 文書そのものが書き出せるか（キャンバス・レイヤーの数の予算。設定の「レイヤーのメモリ」から決まる）を、何も作らずに断る
        let budget = self.load_source_bytes();
        let ctl = ExportControl {
            source_budget: Some(budget),
            ..ExportControl::default()
        };
        for (channel, _) in &targets {
            if let Err(e) = psd::check_exportable(&self.session.doc, *channel, &ctl) {
                let failure = export_failure(e);
                let line = Line {
                    warning: true,
                    text: failure.text(lang, false),
                    tooltip: failure.tooltip(lang),
                };
                return self.refuse_psd_export_lines(NoticeKind::Error, &file, vec![line]);
            }
        }
        // 置き換えるファイル: 取り込んだ PSD と、複数のチャンネルで書き分けた名前のうちもうあるもの（選ぶウィンドウが確かめたのは選んだ名前だけ）
        if !confirmed {
            let imported: Vec<&(Channel, PathBuf)> = targets
                .iter()
                .filter(|(_, t)| self.psd.imported.iter().any(|p| same_file(p, t)))
                .collect();
            let files: Vec<PathBuf> = targets
                .iter()
                .filter(|(_, t)| {
                    self.psd.imported.iter().any(|p| same_file(p, t))
                        || (targets.len() > 1 && t.exists())
                })
                .map(|(_, t)| t.clone())
                .collect();
            if !files.is_empty() {
                self.psd.confirm = Some(Replace {
                    path: path.to_path_buf(),
                    files,
                    imported: !imported.is_empty(),
                });
                return;
            }
        }
        // 文書の写し（履歴の無い、タイルを共有する写し。文書は変えず、描き続けてよい）
        let snapshot = match self.session.doc.capture_snapshot() {
            Ok(d) => Arc::new(d),
            Err(e) => {
                return self.refuse_psd_export(NoticeKind::Error, &file, vec![lang.core_error(&e)])
            }
        };
        self.psd.notes_confirm = None;
        let park = std::mem::take(&mut self.psd.park_next);
        let name = file.clone();
        let spawned = Worker::spawn_on(
            psd_thread("pigmentra-psd-plan"),
            Arc::default(),
            move |tx, flag| {
                if park {
                    crate::windows::park_until_canceled(flag.flag());
                }
                let _ = tx.send(plan_worker(
                    snapshot,
                    mode,
                    targets,
                    name,
                    budget,
                    flag.flag(),
                ));
            },
        );
        let worker = match spawned {
            Ok(w) => w,
            Err(e) => {
                self.fail(
                    Source::Psd,
                    lang.with_reason(lang.t("psd-cannot-export-psd"), lang.thread_error(&e)),
                );
                return;
            }
        };
        self.info(Source::Psd, lang.f("psd-writing-psd-2", &[("file", &file)]));
        self.psd.job = Some(Job {
            kind: Kind::Export,
            file,
            worker,
            guard: None,
        });
    }

    /// 計画（と、あれば利用者の確かめ）が済んだ書き出しを、別のスレッドで書く。
    fn start_psd_write(&mut self, run: Run) {
        let lang = self.lang;
        let file = run.file.clone();
        let park = std::mem::take(&mut self.psd.park_write);
        let spawned = Worker::spawn_on(
            psd_thread("pigmentra-psd-export"),
            Arc::default(),
            move |tx, flag| {
                if park {
                    crate::windows::park_until_canceled(flag.flag());
                }
                let _ = tx.send(write_worker(run, flag.flag()));
            },
        );
        let worker = match spawned {
            Ok(w) => w,
            Err(e) => {
                self.fail(
                    Source::Psd,
                    lang.with_reason(lang.t("psd-cannot-export-psd"), lang.thread_error(&e)),
                );
                return;
            }
        };
        self.info(Source::Psd, lang.f("psd-writing-psd-2", &[("file", &file)]));
        self.psd.job = Some(Job {
            kind: Kind::Export,
            file,
            worker,
            guard: None,
        });
    }

    /// 計画ができた: 書けないものがあれば理由を見せて何も書かず、焼く・丸める・落とすものがあれば確かめを待ち、無ければすぐ書く。
    fn finish_psd_plan(&mut self, run: Run) {
        let many = run.targets.len() > 1;
        let why: Vec<String> = run
            .targets
            .iter()
            .zip(&run.plans)
            .flat_map(|((c, _), plan)| {
                plan.blockers
                    .iter()
                    .map(|b| blocker_text(self.lang, &run.snapshot, many.then_some(*c), b))
                    .collect::<Vec<_>>()
            })
            .collect();
        if !why.is_empty() {
            let file = run.file.clone();
            return self.refuse_psd_export(NoticeKind::Error, &file, why);
        }
        if run.plans.iter().all(|p| p.notes.is_empty()) {
            self.start_psd_write(run);
        } else {
            self.psd.notes_confirm = Some(NotesConfirm { run });
        }
    }

    /// 終わった PSD の仕事を受ける（フレームの初めに）。
    pub fn poll_psd(&mut self) {
        let lang = self.lang;
        let Some(job) = &self.psd.job else {
            return;
        };
        let result = match job.worker.poll() {
            Polled::Message(r) => r,
            Polled::Empty => return,
            Polled::Lost => Err(Failure::Stopped),
        };
        let job = self.psd.job.take().expect("上で見た");
        let importing = matches!(job.kind, Kind::Import(_));
        let output = match result {
            Ok(o) => o,
            Err(e) => {
                if importing {
                    // 読めなかった取り込みは覚えない
                    self.psd.imported.pop();
                }
                let canceled = matches!(e, Failure::Canceled);
                let text = e.text(lang, importing);
                if canceled {
                    self.info(Source::Psd, text);
                } else if importing {
                    let message = lang.with_reason(lang.t("psd-cannot-read-the-psd"), text);
                    self.fail(Source::Psd, message);
                } else {
                    // 書き出せなかった理由（予算の超過・書けない場所など）は結果のウィンドウにも出す（知らせは `refuse_psd_export_lines` の 1 回）。
                    // 取消は利用者の操作なので出さない
                    let line = Line {
                        warning: true,
                        text,
                        tooltip: e.tooltip(lang),
                    };
                    self.refuse_psd_export_lines(NoticeKind::Error, &job.file, vec![line]);
                }
                return;
            }
        };
        match (output, job.kind) {
            (Output::Refused(why), _) => {
                self.psd.imported.pop();
                let reason = crate::lang::psd_copy_refusal(lang, &why);
                self.fail(
                    Source::Psd,
                    lang.with_reason(lang.t("psd-cannot-import-the-psd"), &reason),
                );
                self.psd.report = Some(Report {
                    importing: true,
                    file: job.file,
                    ok: false,
                    summary: lang.t("psd-cannot-import-the-file-was").into(),
                    lines: vec![Line {
                        warning: true,
                        text: reason,
                        tooltip: crate::lang::psd_copy_refusal_tooltip(lang, &why),
                    }],
                });
            }
            (Output::Imported { doc, notes }, Kind::Import(target)) => {
                // 無視だけ（見え方にも内容にも効かない）なら確かめずに取り込む。落とす・変わるものがあれば確認のウィンドウ
                if notes
                    .iter()
                    .all(|n| n.action == pigmentra_io::psd::ImportAction::Ignored)
                {
                    self.install_checked(*doc, &job.file, target, job.guard);
                } else {
                    // 無視・落とす・変わるものがある: 利用者が確かめるまで、何も入れない
                    self.info(
                        Source::Psd,
                        lang.f("psd-read-waiting-for-the-import", &[("file", &job.file)]),
                    );
                    self.psd.import_check = Some(crate::psd_import::ImportCheck {
                        doc,
                        notes,
                        file: job.file,
                        target,
                        guard: job.guard,
                    });
                }
            }
            (Output::Planned(run), Kind::Export) => self.finish_psd_plan(*run),
            (Output::Exported { files }, Kind::Export) => {
                self.info(
                    Source::Psd,
                    match files.as_slice() {
                        [(path, bytes)] => lang.f(
                            "psd-wrote-psd-bytes",
                            &[("path", &path.display()), ("bytes", &bytes)],
                        ),
                        many => {
                            let dir = many[0]
                                .0
                                .parent()
                                .map(|d| d.display().to_string())
                                .unwrap_or_default();
                            lang.f("psd-wrote-psds", &[("many", &many.len()), ("dir", &dir)])
                        }
                    },
                );
            }
            _ => {}
        }
    }

    /// 読み込んで確かめを終えた文書を入れる。今のセットの文書を替える読み込みは、描いている最中か、読み始めてから文書が変わっていれば
    /// 入れない（描いたものを黙って捨てず、描きかけのストロークを取り残さない。ストロークの確定で文書の版が進むので、終わるまで待っても入らない）。
    fn install_checked(
        &mut self,
        doc: Document,
        file: &str,
        target: PsdTarget,
        guard: Option<(u32, u128, u64)>,
    ) {
        let lang = self.lang;
        if let Some((uid, id, revision)) = guard {
            if self.is_stroking() {
                self.psd.imported.pop();
                self.warn(
                    Source::Psd,
                    lang.f("psd-finished-reading-while-drawing-so", &[("file", &file)]),
                );
                return;
            }
            if self.session.sets.current().uid != uid
                || self.session.doc.id() != id
                || self.session.doc.revision() != revision
            {
                self.psd.imported.pop();
                self.warn(
                    Source::Psd,
                    lang.f("psd-the-project-changed-while-reading", &[("file", &file)]),
                );
                return;
            }
        }
        // 読んでいる間にセットが増えて上限に当たったら、入れない（読み始める前の確かめと同じ理由）
        if target == PsdTarget::NewSet && self.session.sets.len() >= crate::newproject::MAX_SETS {
            self.psd.imported.pop();
            self.warn(Source::Psd, crate::lang::refusals::set_limit(lang));
            return;
        }
        let layers = doc.layers().len();
        let switched = self.install_psd(doc, target, file);
        let mut text = lang.f(
            "psd-imported-layers-the-psd-itself",
            &[("file", &file), ("layers", &layers)],
        );
        if switched {
            self.info(Source::Psd, text);
        } else {
            // 入れたが、描いている間なので足したセットへは切り替えていない（気をつけること）
            text += lang.t("psd-not-switched-to-it-while");
            self.warn(Source::Psd, text);
        }
    }

    /// 読み込んだ文書を行き先へ入れる。足したセットへ切り替えられたか（描いている間は切り替えない）を返す。
    #[doc(hidden)]
    pub fn install_psd(&mut self, doc: Document, target: PsdTarget, file: &str) -> bool {
        let mut switched = true;
        match target {
            PsdTarget::NewSet => {
                let stem = set_name_from(file);
                let name = unique_name(
                    &stem,
                    self.session
                        .sets
                        .iter()
                        .map(|s| s.name.as_str())
                        .collect::<Vec<_>>()
                        .into_iter(),
                );
                let index = self.session.sets.push(
                    guid_string(doc.id()),
                    name.clone(),
                    false,
                    vec![MaterialRef::Material { name, asset: None }],
                    None,
                    doc,
                );
                self.bind_model();
                switched = self.switch_set(index).is_ok();
            }
            PsdTarget::CurrentSet => {
                if let Some(set) = self.session.sets.get_mut(self.session.sets.current_index()) {
                    set.saved = None;
                }
                // 大きさが変わりうるので、表示は既定に戻す
                self.install_document(doc, crate::sets::Keep::reset());
            }
        }
        self.session.mark_modified();
        switched
    }

    /// 試験用: PSD の仕事が終わるまで待って受ける（待ちの上限は 120 秒）。
    #[doc(hidden)]
    pub fn wait_psd(&mut self) {
        crate::jobs::wait_until_idle(
            self,
            "PSD の処理が終わらない（ハング検出上限）",
            |s| s.psd.job.is_some(),
            Self::poll_psd,
        );
    }
}

/// 別のスレッドの読み込み: ファイルを流して読み（原本は持たない）、core の文書にする。取り込めなければ理由を `Refused` で返す（何も変えない）。
/// `budget` は、この文書のレイヤーの画素に許すバイト数（設定の「レイヤーのメモリ」）。レイヤーの数・キャンバス・レイヤーの画素の上限はここから決まる。
fn import_worker(path: &Path, budget: u64, cancel: &AtomicBool) -> Result<Output, Failure> {
    let outcome = read_copy(path, budget, cancel).map_err(|e| match e {
        ReadCopyError::File(io) => Failure::File(io),
        ReadCopyError::Canceled => Failure::Canceled,
        ReadCopyError::Other(e) => Failure::Export(e),
    })?;
    Ok(match outcome {
        CopyOutcome::Refused(why) => Output::Refused(why),
        CopyOutcome::Imported(imported) => {
            let psd::CopyImport { document, notes } = *imported;
            Output::Imported {
                doc: Box::new(document),
                notes,
            }
        }
    })
}

/// [`read_copy`] が読めなかった理由。
#[derive(Debug)]
pub(crate) enum ReadCopyError {
    /// ファイルを開けない・読めない。
    File(std::io::Error),
    /// 取消の旗が立った。
    Canceled,
    /// 上のどれでもない（core の誤りなど）。
    Other(pigmentra_io::Error),
}

/// PSD のファイルを流して読み、写しとして core の文書にする（取り込みの道。Live Link の元の絵もここを通り、同じ文書と知らせになる）。
/// 原本は開いて読むだけで、書き換えない。`budget` は、この文書のレイヤーの画素に許すバイト数。
pub(crate) fn read_copy(
    path: &Path,
    budget: u64,
    cancel: &AtomicBool,
) -> Result<CopyOutcome, ReadCopyError> {
    let file = std::fs::File::open(path).map_err(ReadCopyError::File)?;
    let mut reader = std::io::BufReader::with_capacity(256 * 1024, file);
    let outcome = psd::import_copy(
        &mut reader,
        &CopyOptions {
            source_budget: budget,
            cancel: Some(cancel),
        },
    )
    .map_err(|e| match e {
        pigmentra_io::Error::Io(io) => ReadCopyError::File(io),
        e if is_cancel(&e) => ReadCopyError::Canceled,
        e => ReadCopyError::Other(e),
    })?;
    if cancel.load(Ordering::Relaxed) {
        return Err(ReadCopyError::Canceled);
    }
    Ok(outcome)
}

/// [`read_copy`] を、取り込みの仕事と同じスタックの大きさのスレッドで読む（ほかの裏の仕事のスレッドから呼ぶ。統合画像と照らす合成の
/// グループの入れ子の再帰に、取り込みの仕事と同じだけの余裕を持たせる）。読み終えるまで待つ。
pub(crate) fn read_copy_on_psd_stack(
    path: &Path,
    budget: u64,
    cancel: &AtomicBool,
) -> Result<CopyOutcome, ReadCopyError> {
    std::thread::scope(|scope| {
        psd_thread("pigmentra-psd-import")
            .spawn_scoped(scope, || read_copy(path, budget, cancel))
            .map_err(|e| ReadCopyError::Other(pigmentra_io::Error::Io(e)))?
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn is_cancel(e: &pigmentra_io::Error) -> bool {
    matches!(
        e,
        pigmentra_io::Error::Core(pigmentra_core::CoreError::Cancelled)
    )
}

fn export_error(e: pigmentra_io::Error) -> Failure {
    if is_cancel(&e) {
        Failure::Canceled
    } else {
        Failure::Export(e)
    }
}

/// 書き出しの失敗: 予算・形式の上限は種類を保ち（レイヤーの名前つきの文とツールチップを作る）、ほかは取消かその文。
#[doc(hidden)]
pub fn export_failure(e: ExportError) -> Failure {
    match e {
        ExportError::Overrun(over) => Failure::Overrun(over),
        ExportError::Other(e) => export_error(e),
    }
}

/// 別のスレッドの計画: 選んだチャンネルごとに、何を焼き・丸め・落とすかを決める（画素は作らない。丸める調整は、丸めた文書との合成の差を測る）。
fn plan_worker(
    snapshot: Arc<Document>,
    mode: ExportMode,
    targets: Vec<(Channel, PathBuf)>,
    file: String,
    budget: u64,
    cancel: &AtomicBool,
) -> Result<Output, Failure> {
    let ctl = ExportControl {
        cancel: Some(cancel),
        source_budget: Some(budget),
        ..ExportControl::default()
    };
    let mut plans = Vec::with_capacity(targets.len());
    for (channel, _) in &targets {
        if cancel.load(Ordering::Relaxed) {
            return Err(Failure::Canceled);
        }
        plans.push(
            psd::plan_export(&snapshot, &ExportOptions::new(*channel, mode), &ctl)
                .map_err(export_error)?,
        );
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(Failure::Canceled);
    }
    Ok(Output::Planned(Box::new(Run {
        snapshot,
        targets,
        plans,
        file,
        budget,
    })))
}

/// 別のスレッドの書き出し: チャンネルごとに、PSD を一時ファイルへレイヤーを 1 枚ずつ流して書き（焼く・圧縮する。メモリにはレイヤー 1 枚ぶんだけ）、流して読み戻して
/// 確かめ（`pigmentra_io::psd::stage_verified`）、全部が済んでから最後に置き換える。途中の失敗・取消では一時ファイルを消し、元のファイルは変えない。
fn write_worker(run: Run, cancel: &AtomicBool) -> Result<Output, Failure> {
    let ctl = ExportControl {
        cancel: Some(cancel),
        source_budget: Some(run.budget),
        ..ExportControl::default()
    };
    // 一時ファイルは持ち主（`psd::Staged`）が消す（途中で抜けても）
    let mut staged: Vec<psd::Staged> = Vec::with_capacity(run.targets.len());
    for ((_, path), plan) in run.targets.iter().zip(&run.plans) {
        staged.push(
            psd::stage_verified(path, plan, &run.snapshot, &ctl)
                .map_err(|e| write_failure(path, e))?,
        );
        if cancel.load(Ordering::Relaxed) {
            return Err(Failure::Canceled);
        }
    }
    let files: Vec<(PathBuf, usize)> = staged
        .iter()
        .map(|s| (s.path().to_path_buf(), s.len() as usize))
        .collect();
    commit(staged)?;
    Ok(Output::Exported { files })
}

/// 検証つきの書き出しの失敗を、画面の理由にする。読み戻しの失敗は、壊れている（読めない）か、ファイルの読み込みの失敗か取消か。
fn write_failure(path: &Path, e: psd::WriteError) -> Failure {
    use psd::WriteError as W;
    match e {
        W::NotAFile if path.file_name().is_none() => {
            Failure::keyed(|l| l.t("psd-the-file-has-no-name").into())
        }
        W::NotAFile => Failure::keyed(|l| {
            l.f(
                "psd-is-not-a-regular-file",
                &[("path", &l.quote(&path.display().to_string()))],
            )
        }),
        W::CreateTemp { source, .. } | W::Sync { source, .. } | W::Rewind { source, .. } => {
            Failure::File(source)
        }
        W::Write(e) => export_failure(e),
        W::ReadBack(e) if is_cancel(&e) => Failure::Canceled,
        W::ReadBack(e) => Failure::Unreadable(e),
        W::Compare(e) => read_failure(e),
        W::Mismatch => Failure::keyed(|l| l.t("psd-the-written-file-does-not").into()),
        W::Commit(e) => Failure::File(e),
        W::Exists => Failure::File(std::io::ErrorKind::AlreadyExists.into()),
    }
}

/// 読み戻しの失敗: 取消、ファイルの読み込みの失敗、それ以外。
fn read_failure(e: pigmentra_io::Error) -> Failure {
    match e {
        e if is_cancel(&e) => Failure::Canceled,
        pigmentra_io::Error::Io(io) => Failure::File(io),
        e => Failure::Unreadable(e),
    }
}

/// 機能の表の行（毎フレーム、PSD の仕事の終わりを受ける）。
pub(crate) const FEATURE: Feature = Feature {
    poll: Some((PollStage::BeforeDroppedPsds, AppState::poll_psd)),
    ..Feature::new("psd")
};

/// 同じフォルダの一時ファイルへ `fill` で書き、`check` で確かめる（試験用: PSD でない中身で、一時ファイルの後始末と置き換えを確かめる）。
#[cfg(feature = "test-hooks")]
#[doc(hidden)]
pub fn stage(
    path: &Path,
    fill: impl FnOnce(&mut std::io::BufWriter<&mut std::fs::File>) -> Result<(), Failure>,
    check: impl FnOnce(&Path) -> Result<(), Failure>,
) -> Result<psd::Staged, Failure> {
    psd::stage_with(
        path,
        fill,
        |temp, _| check(temp),
        |e| write_failure(path, e),
    )
}

/// 書いた PSD を読み戻して確かめる（試験用: 書いた長さ・レイヤーの数・CRC を与えて、確かめの断り方を見る。`None` は書いた記録が無い）。
#[cfg(feature = "test-hooks")]
#[doc(hidden)]
pub fn verify_written(
    path: &Path,
    written: Option<psd::Written>,
    cancel: &AtomicBool,
) -> Result<(), Failure> {
    let written = written.ok_or_else(|| write_failure(path, psd::WriteError::Mismatch))?;
    let mut file = std::fs::File::open(path).map_err(Failure::File)?;
    psd::check_written(path, &mut file, written, Some(cancel)).map_err(|e| write_failure(path, e))
}

/// 同じ中身の書き出しを試験で使う: バイト列を書いて、読み戻して一致を確かめる。
#[cfg(feature = "test-hooks")]
#[doc(hidden)]
pub fn stage_bytes(path: &Path, bytes: &[u8]) -> Result<psd::Staged, Failure> {
    use std::io::Write;
    stage(
        path,
        |out| out.write_all(bytes).map_err(Failure::File),
        |temp| {
            if std::fs::read(temp).map_err(Failure::File)? != bytes {
                return Err(Failure::keyed(|l| {
                    l.t("psd-the-written-file-does-not").into()
                }));
            }
            Ok(())
        },
    )
}

/// 最後に 1 回ずつ置き換える。途中で失敗したら、残りの一時ファイルを消し（捨てた `psd::Staged` が消す）、済んだ分は置き換わっていると知らせる。
#[doc(hidden)]
pub fn commit(staged: Vec<psd::Staged>) -> Result<(), Failure> {
    for (done, s) in staged.into_iter().enumerate() {
        if let Err(e) = s.commit(psd::Commit::Replace) {
            let cause = match e {
                psd::WriteError::Commit(e) => e,
                other => std::io::Error::other(other.to_string()),
            };
            return Err(if done == 0 {
                Failure::File(cause)
            } else {
                Failure::PartlyReplaced { done, cause }
            });
        }
    }
    Ok(())
}

/// 1 つのファイルを、一時ファイルへ書き・読み戻し・置き換えまで通す（途中で失敗しても元のファイルは変わらず、一時ファイルは残らない）。試験用。
#[cfg(feature = "test-hooks")]
#[doc(hidden)]
pub fn write_replacing(path: &Path, bytes: &[u8]) -> Result<(), Failure> {
    commit(vec![stage_bytes(path, bytes)?])
}
