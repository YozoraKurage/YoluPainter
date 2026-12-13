//! .pgt（Unity 版と同じ作業ファイル）の開く・保存・新規。読み書きと検証は pigmentra-io、ここは画面の状態（テクスチャセット）との受け渡しだけ。
//!
//! - 開く: pigmentra-io の `SaveTarget::open_within`（ZIP・manifest・正本を流して検証し、保存で外からの書き換えを見張る印を取る。上限は設定の
//!   「レイヤーのメモリ」の予算から）で読み、セットごとに正本（`SetDocument`）をレイヤーごとに流して core の文書へ変える（`to_core`。透明の画素の
//!   RGB・文書とレイヤーの ID を保つ。ファイル全体・正本全体をメモリに組まない）。core で扱えない中身
//!   （調整の種類が使わない値が既定でないものなど。`core_issues`）のあるセットは**読むだけ**にして理由を出す（黙って捨てない）。手動の ID の色は文書へ戻る。
//!   グループ・マスク・塗りつぶし・調整・クリッピング・チャンネルごとの合成・ユーザーチャンネルと、効果（フィルター・Generator・Anchor・
//!   塗りつぶしの画像・グラデーション・パス）は core が持つので、描けて保存で保たれる。
//!   読むだけのセットは、保存した合成の PNG（`composite/Color.png`）を 1 枚のレイヤーにして見せる（描けない。Live Link でも Unity に
//!   見せる）。
//! - 保存: 形式 7 で書く（開いたのが古い形式なら pigmentra-io の `upgraded` で上げてから）。開いた後に描いた・変えたセットだけ core の文書の
//!   写しを正本の元にし（`DocumentSource::from_core`。書くときにレイヤーごとに流して作り、大きければ版 26 で分ける。Color の合成の PNG も書く）、
//!   描いていないセット・読むだけのセット・知らないエントリは開いた時のバイト列のまま（ファイルから流して写す）残す。保存した後は、書いた
//!   ファイルを指すプロジェクト（`SaveReport::project`）を次の保存・書き置きの元にする。セットの並び・名前・マテリアルの鍵・今のセットは `with_sets`、ファイルが無かったプロジェクトは `create`。書くのは
//!   pigmentra-io の安全な保存（検証した一時ファイルから 1 回の置き換え。上書きなら前の版は `<名前>-backups~/` に、設定の「退避を残す数」
//!   （既定はすべて）だけ残す。開いた後に外で書き換えられていたら断る）。PSD を「今のセットへ」取り込み直して文書を替えたセットは、古い
//!   PSD の原本（Unity 版が持つ `imported-original.psd`）を持ち越さない（新しい文書の原本ではない。前の版は退避に残る）。
//!   画面のスレッドは頼みの組み立て（文書の写し）と結果を受けるところまでで、重い所は裏のスレッド（`save`・`capture`）。
//!   配布用に作品の写しを書く「配布用に保存」は `distribute`（材料と組み立ては `capture` を共有する）。

use std::path::{Path, PathBuf};

use pigmentra_core::mesh_maps::MeshMapKind;
use pigmentra_io::{Project, SaveTarget, SetDocument, WriterInfo};

pub(crate) mod capture;
pub(crate) mod save;
mod session;
pub use save::{
    save_for_ops, save_from, SaveHold, SaveOutcome, SaveProgress, SaveState, SavedFacts,
};
pub use session::Session;

/// 1 枚のメッシュマップの読み込みの上限（予算。壊れた・大きすぎるものは読まずに知らせる）。
const MESH_MAP_LIMIT_BYTES: usize = 512 * 1024 * 1024;

use crate::engine::{Channel, Document, TileCoord};
use crate::lang::{Count, Lang};
use crate::notice::{Kind as NoticeKind, Source};
use crate::sets::TextureSets;
use crate::shelf::ShelfState;
use crate::state::{starter_document_in, AppState, DEFAULT_DOCUMENT_SIZE};

/// 開いた・保存した .pgt。
pub struct ProjectFile {
    /// ファイルの場所。復旧から開いたもの（まだファイルが無い）は空。
    path: PathBuf,
    /// 開いた・保存した時の印（保存で、外から書き換えられていないかを見る）。復旧から開いたものは無い。
    target: Option<SaveTarget>,
    /// 開いた・保存した時の中身（次の保存で、描いていないセット・読むだけのセット・知らないエントリをそのまま残す）。`Arc` なのは、
    /// 復旧の書き置きが主のスレッドで毎回 `Project` を複製せず、共有して別のスレッドへ渡すため。
    original: std::sync::Arc<Project>,
}

impl std::fmt::Debug for ProjectFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectFile")
            .field("path", &self.path)
            .field("format", &self.original.info().format)
            .field("sets", &self.original.sets().len())
            .finish()
    }
}

impl ProjectFile {
    pub fn path(&self) -> &Path {
        &self.path
    }
    /// ファイルがあるか（復旧から開いたものは、保存先を利用者が選ぶまで無い。元の .pgt には書かない）。
    pub fn is_file(&self) -> bool {
        self.target.is_some()
    }
    /// ファイルの .pgt の形式（開いた古い形式は、保存するまでそのまま）。
    pub fn format(&self) -> i32 {
        self.original.info().format
    }
    /// 開いた時の pigmentra-io の知らせ（移行したこと・知らないエントリなど）。
    pub fn notes(&self) -> &[pigmentra_io::Note] {
        self.original.notes()
    }
    /// 開いた・保存した時の中身。
    pub fn project(&self) -> &Project {
        &self.original
    }
    /// 開いた・保存した時の中身の共有（複製しない）。
    pub fn project_shared(&self) -> std::sync::Arc<Project> {
        self.original.clone()
    }
}

/// .pgt の pgt.json に書く書き手（Unity の版の欄はスタンドアロンなので "standalone"）。名前は Unity 版と同じ "Pigmentra"
/// （読み手は名前を見ない。Unity 版は 1〜256 文字の文字列として読み、版の新しさを断るときの文に書き手として出すだけ。
/// Unity 版かスタンドアロン版かは Unity の版の欄で分かる）。以前の版は内部の名前 "Pigmentra-rs" を書いていたが、読み手はどちらも受ける。
pub fn writer() -> WriterInfo {
    WriterInfo {
        app: "Pigmentra".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        unity: "standalone".into(),
    }
}

/// 正本を core の文書へ。扱えない中身があれば、その理由（多ければ初めの 3 つと数）。`source_budget` は、この文書のレイヤーの画素に
/// 許すバイト数（超えれば、読むだけのセットにして理由を出す）。
pub(crate) fn to_core(
    native: &SetDocument,
    lang: Lang,
    source_budget: u64,
) -> Result<Document, String> {
    let issues = native.core_issues();
    if !issues.is_empty() {
        return Err(lang.unsupported_features(&issues));
    }
    // 効果の入力（焼いたメッシュマップ・モデルのルート・画像）は開いたあとに文書へ渡す（`fx::inputs`）。入力がそろわない効果を持つセットは、
    // そのとき読むだけにして足りない入力を言う（`AppState::lock_sets_missing_inputs`）。入力がそろえば編集できる
    // 理由だけを返す（呼ぶ側が「読むだけです」「編集できません」と何がを言う）
    native
        .to_core_within(Some(source_budget))
        .map_err(|e| lang.io_error(&e))
}

/// `to_core` の、途中の panic を受け止める形。止まったセットは理由の文にして続ける（ほかのセットは開く）。受け止めた panic は
/// 落ちた記録にせず、普段のログへ 1 行だけ書く。
pub(crate) fn to_core_caught(
    native: &SetDocument,
    lang: Lang,
    source_budget: u64,
) -> Result<Document, String> {
    caught_as_text(
        lang,
        std::panic::AssertUnwindSafe(|| to_core(native, lang, source_budget)),
    )
}

/// 仕事の途中の panic を、理由の文の失敗にする（受け止めた panic は落ちた記録にしない）。
pub(crate) fn caught_as_text<T>(
    lang: Lang,
    work: impl FnOnce() -> Result<T, String> + std::panic::UnwindSafe,
) -> Result<T, String> {
    crate::crash::handled(work).unwrap_or_else(|_| Err(reading_stopped(lang)))
}

fn reading_stopped(lang: Lang) -> String {
    lang.t("project-reading-the-project-stopped").into()
}

/// 保存した合成の PNG から、見せるだけの文書（1 枚のレイヤー）を作る。大きさが正本と違えば使わない。
pub(crate) fn preview_document(
    png: Option<&[u8]>,
    width: u32,
    height: u32,
    lang: Lang,
) -> (Document, Option<String>) {
    let blank = || {
        let mut doc = Document::new(width, height).expect("正本の大きさは検証済み");
        let _ = doc.add_layer(lang.t("project-saved-composite-read-only"));
        let _ = doc.clear_history();
        doc
    };
    let Some(png) = png else {
        return (blank(), Some(lang.t("project-no-saved-composite").into()));
    };
    let image = match image::load_from_memory_with_format(png, image::ImageFormat::Png) {
        Ok(i) => i.to_rgba8(),
        Err(e) => {
            return (
                blank(),
                Some(lang.f("project-invalid-saved-composite", &[("e", &e)])),
            )
        }
    };
    if image.width() != width || image.height() != height {
        return (
            blank(),
            Some(lang.f(
                "project-saved-composite-size-differs-from",
                &[
                    ("width", &image.width()),
                    ("height", &image.height()),
                    ("width_2", &width),
                    ("height_2", &height),
                ],
            )),
        );
    }
    let mut doc = Document::new(width, height).expect("正本の大きさは検証済み");
    let layer = doc
        .add_layer(lang.t("project-saved-composite-read-only"))
        .expect("空の文書にレイヤーを足せる");
    let ts = doc.tile_size();
    let mut tile = vec![0u8; (ts * ts * 4) as usize];
    let raw = image.as_raw();
    for ty in 0..height.div_ceil(ts) {
        for tx in 0..width.div_ceil(ts) {
            tile.fill(0);
            let mut any = false;
            for r in 0..ts {
                let y = ty * ts + r; // 文書の行（下から）
                if y >= height {
                    break;
                }
                let png_row = (height - 1 - y) as usize; // PNG は上の行から
                let x0 = tx * ts;
                let n = ts.min(width - x0) as usize;
                let src = &raw[(png_row * width as usize + x0 as usize) * 4..][..n * 4];
                tile[(r * ts) as usize * 4..][..n * 4].copy_from_slice(src);
                any |= src.iter().any(|&b| b != 0);
            }
            if any {
                let _ = doc.import_tile(layer, Channel::Color, TileCoord::new(tx, ty), &tile);
            }
        }
    }
    let _ = doc.clear_history();
    (doc, None)
}

/// .pgt を開いて今の状態を置き換える。開けなければ何も変えずに理由を出す。レイヤーの画素は、設定の予算（256 MiB を下回らない）まで読む。
pub fn open_into(state: &mut AppState, path: &Path) {
    let budget = state.load_source_bytes();
    open_within(state, path, budget);
}

/// `open_into` の、1 つのテクスチャセットのレイヤーの画素に許すバイト数を指定する形。超えるセットは読むだけにして、理由（予算）を出す。
pub(crate) fn open_within(state: &mut AppState, path: &Path, budget: u64) {
    // YoluPainter の .ylp は取り込みとして開く（元の .ylp には書かない）
    if is_ylp(path) {
        import_ylp_within(state, path, budget);
        return;
    }
    if state.is_saving() {
        let lang = state.lang;
        state.refuse(
            Source::Open,
            lang.with_reason(cannot_open(lang, path), crate::lang::refusals::saving(lang)),
        );
        return;
    }
    // ファイルは流して読む（全エントリを確かめ、正本の画素はメモリに読まない）。上限は「レイヤーのメモリ」の予算から（`Limits`）
    let limits = pigmentra_io::Limits::from_layer_pixels(budget);
    let (project, target) = match SaveTarget::open_within(path, &limits) {
        Ok(x) => x,
        Err(e) => {
            let lang = state.lang;
            state.fail(
                Source::Open,
                lang.with_reason(cannot_open(lang, path), lang.io_error(&e)),
            );
            return;
        }
    };
    // 退避（前の版。`<名前>.pgt-backups~` の中）は、保存先を持たない文書として開く（開いた退避を書き換えない。保存の頼みは名前を付けて保存になる）
    let opened = if pigmentra_io::backup_origin(path).is_some() {
        drop(target);
        Opened::Backup(path.to_path_buf())
    } else {
        Opened::File(path.to_path_buf(), target)
    };
    open_project(state, project, opened, budget);
}

/// YoluPainter のプロジェクト（`.ylp`）か。
pub(crate) fn is_ylp(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("ylp"))
}

/// YoluPainter の `.ylp` プロジェクトを取り込んで今の状態を置き換える。元の `.ylp` ファイルには書き込まず、
/// 未保存の Pigmentra プロジェクトとして開く（保存時は `.pgt` として保存先を選ぶ）。
pub fn import_ylp_into(state: &mut AppState, path: &Path) {
    let budget = state.load_source_bytes();
    import_ylp_within(state, path, budget);
}

pub(crate) fn import_ylp_within(state: &mut AppState, path: &Path, budget: u64) {
    let lang = state.lang;
    let cannot_import = || {
        let file = lang.quote(&path.display().to_string());
        lang.f("project-cannot-import", &[("file", &file)])
    };
    if state.is_saving() {
        state.refuse(
            Source::Open,
            lang.with_reason(cannot_import(), crate::lang::refusals::saving(lang)),
        );
        return;
    }
    let limits = pigmentra_io::Limits::from_layer_pixels(budget);
    let project = match Project::import_ylp(path, &limits) {
        Ok(p) => p,
        Err(e) => {
            state.fail(
                Source::Open,
                lang.with_reason(cannot_import(), lang.io_error(&e)),
            );
            return;
        }
    };
    open_project(
        state,
        project,
        Opened::ImportedYlp(path.to_path_buf()),
        budget,
    );
}

/// 開いた中身の出どころ。
enum Opened {
    /// .pgt のファイル（保存先と、開いた時の印つき）。
    File(PathBuf, SaveTarget),
    /// 退避のフォルダーの中の .pgt（前の版）。保存先を持たず、モデルのファイルの参照は元の .pgt のフォルダーから解く。
    Backup(PathBuf),
    /// 取り込んだ YoluPainter の `.ylp`。保存先を持たず（元の .ylp に書かない）、モデルのファイルの参照は .ylp のフォルダーから解く。
    ImportedYlp(PathBuf),
    /// 復旧の世代（まだファイルが無い）。
    Recovered,
}

/// 「「ファイル」を開けません」（理由は `Lang::with_reason` で添える）。
pub(crate) fn cannot_open(lang: Lang, path: &Path) -> String {
    let file = lang.quote(&path.display().to_string());
    lang.f("project-cannot-open", &[("file", &file)])
}

/// 復旧の世代から読んだプロジェクトで今の状態を置き換える。保存していない「名称未設定（復旧）」として開き、元の .pgt には
/// つながない（保存先は利用者が選ぶ）。どのセットも、次の保存で正本と合成の PNG を書き直す。
pub fn open_recovered(state: &mut AppState, project: Project) {
    if state.is_saving() {
        state.refuse(
            Source::Recovery,
            state.lang.with_reason(
                state.lang.t("project-cannot-open-the-recovery"),
                crate::lang::refusals::saving(state.lang),
            ),
        );
        return;
    }
    let budget = state.load_source_bytes();
    open_project(state, project, Opened::Recovered, budget);
}

/// 開いた中身（ファイルなら保存先と印つき）で今の状態を置き換える。
fn open_project(state: &mut AppState, project: Project, file: Opened, budget: u64) {
    let entries = project.migrated_entries();
    let mut parts = Vec::with_capacity(project.sets().len());
    let mut read_only = Vec::new();
    let mut selection_issues = Vec::new();
    // セットごとの正本を、別々のスレッドで流して core の文書にする（セットは互いに独立。持つのはスレッドごとにレイヤー 1 枚ぶん）
    let lang = state.lang;
    let converted: Vec<Result<Document, String>> = std::thread::scope(|scope| {
        let running: Vec<_> = project
            .sets()
            .iter()
            .map(|set| scope.spawn(move || to_core_caught(&set.document, lang, budget)))
            .collect();
        running
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| Err(reading_stopped(lang))))
            .collect()
    });
    for (set, converted) in project.sets().iter().zip(converted) {
        let native = &set.document;
        let (w, h) = (native.width() as u32, native.height() as u32);
        match converted {
            Ok(mut doc) => {
                // 選択範囲（selection.bin）は文書に戻す（読めなければ選択なしで開き、理由を出す）
                if let Err(e) =
                    crate::selection::io::restore_into(&mut doc, set.selection.as_ref(), state.lang)
                {
                    selection_issues.push(lang.in_set(&set.name, &e));
                }
                // 見た目の設定（look.json）。読めなければ標準で開いて理由を言う（ファイルには残る）
                if let Err(e) =
                    crate::look::io::restore_into(&mut doc, &project, &set.id, state.lang)
                {
                    selection_issues.push(lang.in_set(&set.name, &e));
                }
                // 名前を付けて残した選択範囲（selections.json）。読めない項目は飛ばして理由を言う（ファイルには残る）
                let saved = project
                    .saved_selections(&set.id)
                    .map_err(|e| state.lang.io_error(&e));
                if let Err(e) = saved.and_then(|read| {
                    crate::selection::io::restore_saved_into(&mut doc, read, state.lang)
                }) {
                    selection_issues.push(lang.in_set(&set.name, &e));
                }
                parts.push((
                    set.id.clone(),
                    set.name.clone(),
                    set.materials.clone(),
                    None,
                    doc,
                ))
            }
            Err(reason) => {
                read_only.push(set.name.clone());
                let png = entries
                    .get(&format!("sets/{}/composite/Color.png", set.id))
                    .and_then(|b| b.bytes().ok());
                let (mut doc, note) = preview_document(png.as_deref(), w, h, state.lang);
                // 読むだけのセットも、見た目の設定で 3D に見せる（読めなければ標準のまま、通常のセットと同じ理由を言う）
                let look =
                    crate::look::io::restore_into(&mut doc, &project, &set.id, state.lang).err();
                if let Some(e) = &look {
                    selection_issues.push(lang.in_set(&set.name, e));
                }
                let reason = match note {
                    Some(n) => format!("{reason}。{n}"),
                    None => reason,
                };
                let reason = match look {
                    Some(e) => format!("{reason}。{e}"),
                    None => reason,
                };
                parts.push((
                    set.id.clone(),
                    set.name.clone(),
                    set.materials.clone(),
                    Some(reason),
                    doc,
                ));
            }
        }
    }
    // 復旧の世代から開いたプロジェクトの大きなエントリ（読むだけのセットの正本を含む）は、読むときに世代の外へ置き直してある
    // （`recovery::pool::load`）。その世代が後で整理・破棄されても保存できる
    let current = project
        .sets()
        .iter()
        .position(|s| s.id == project.current_set())
        .unwrap_or(0);
    let count = parts.len();
    // 前のプロジェクトのモデル（FBX・試しの人形）は引きずらない（このプロジェクトのモデルは、参照があれば読み直す）
    state.np_project_replaced();
    state.drop_project_model();
    let (mut sets, doc) = TextureSets::from_parts(parts, current);
    // メッシュマップ（セットごとの派生物）。壊れていれば読まずに知らせる（ファイルのエントリはそのまま残る）
    let (mut map_count, mut map_problems) = (0usize, Vec::new());
    let mut adopted_before = false;
    for (i, set) in project.sets().iter().enumerate() {
        let mut loaded_kinds = Vec::new();
        for kind in MeshMapKind::ALL {
            match project.mesh_map(&set.id, kind, MESH_MAP_LIMIT_BYTES) {
                Ok(Some(map)) => {
                    if let Some(target) = sets.get_mut(i) {
                        // 焼く設定は 1 つなので、保存したマップの条件にそろえる（開いただけで古くならない）
                        crate::bake::adopt::adopt(&mut state.bake.settings, &map);
                        loaded_kinds.push(kind);
                        target.mesh_maps.load(map);
                        map_count += 1;
                    }
                }
                Ok(None) => {}
                Err(e) => map_problems.push(lang.with_reason(
                    lang.f(
                        "project-cannot-read-the-of",
                        &[("name", &lang.quote(&set.name)), ("name_2", &kind.name())],
                    ),
                    lang.io_error(&e),
                )),
            }
        }
        if !loaded_kinds.is_empty() {
            crate::bake::adopt::adopt_kinds(
                &mut state.bake.settings,
                &loaded_kinds,
                adopted_before,
            );
            adopted_before = true;
        }
    }
    state.replace_sets(sets, doc);
    let shelf = ShelfState::from_project(&project);
    // 次に名前を付けて保存を開くフォルダー（退避は元の .pgt のフォルダー。ほかは前の保存・OS の既定）
    let mut text = match &file {
        Opened::File(path, _) => {
            let name = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| state.lang.t("project-untitled").into());
            // ファイルのとおりに開いたので、変更は無い
            state.reset_to_opened_file(name, shelf, path);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            state.lang.f("project-opened", &[("name", &name)])
        }
        Opened::Backup(path) => {
            // 題名と保存の名前の候補は元の .pgt の名前（退避の名前の時刻の部分ではない）。始まりの場所も元の .pgt のフォルダー
            let origin = pigmentra_io::backup_origin(path);
            let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().into_owned());
            let name = origin
                .as_deref()
                .and_then(stem)
                .or_else(|| stem(path))
                .unwrap_or_else(|| state.lang.t("project-untitled").into());
            // ファイルのとおりに開いたので、変更は無い
            state.reset_project_identity(name, shelf);
            state.session.save_folder = origin
                .as_deref()
                .and_then(Path::parent)
                .map(Path::to_path_buf);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            state.lang.f("project-opened-backup", &[("name", &name)])
        }
        Opened::ImportedYlp(path) => {
            let name = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| state.lang.t("project-untitled").into());
            state.reset_project_identity(name, shelf);
            // 取り込んだ文書は保存した .pgt ではない（保存の頼みは名前を付けて保存になる。始まりの場所は .ylp のフォルダー）
            state.session.mark_modified();
            state.session.save_folder = path.parent().map(Path::to_path_buf);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            state.lang.f("project-imported-ylp", &[("name", &name)])
        }
        Opened::Recovered => {
            state.reset_project_identity(crate::recovery::recovered_name(state.lang).into(), shelf);
            // 書き置きの正本から開いた文書は、保存した .pgt とは別物（保存していない）。合成の PNG も無いので、全セットを書き直す
            state.session.mark_modified();
            for i in 0..state.session.sets.len() {
                if let Some(set) = state.session.sets.get_mut(i) {
                    set.saved = None;
                }
            }
            state
                .lang
                .f("project-recovered-texture-sets", &[("value", &count)])
        }
    };
    if !read_only.is_empty() {
        text += " ";
        text += &state.lang.with_reason(
            state.lang.t("project-some-texture-sets-opened-read"),
            read_only.join(state.lang.t("project-text")),
        );
    }
    if !selection_issues.is_empty() {
        text += &format!(" {}", selection_issues.join(" "));
    }
    if let Some(notice) = unreadable_shelf_notice(state) {
        text += &notice;
    }
    if map_count > 0 {
        text += &state
            .lang
            .f("project-mesh-map-s", &[("map_count", &map_count)]);
    }
    if !map_problems.is_empty() {
        let lang = state.lang;
        text += " ";
        text += &map_problems.join(lang.t("project-text-2"));
        text += lang.t("project-the-mesh-maps-are-kept");
    }
    // io の知らせのうち、セットごとの変換の理由は上で言ったので除く
    let notes: Vec<String> = project
        .notes()
        .iter()
        .filter(|n| !matches!(n, pigmentra_io::Note::SetNotConvertible { .. }))
        .map(|n| state.lang.project_note(n))
        .collect();
    if !notes.is_empty() {
        let notes = notes.join(state.lang.t("project-notes-separator"));
        text += &state
            .lang
            .f("project-notes-with-a-stop", &[("notes", &notes)]);
    }
    let view_model = project.view_model();
    let livelink = project.livelink();
    // 開けたが気をつけること（読むだけのセット・選択範囲・棚・メッシュマップ・io の知らせ）があれば注意
    let mut kind = if read_only.is_empty()
        && selection_issues.is_empty()
        && state.shelf.unavailable.is_none()
        && map_problems.is_empty()
        && notes.is_empty()
    {
        NoticeKind::Info
    } else {
        NoticeKind::Warning
    };
    // モデルのファイルの参照を解く .pgt の場所（退避はそのファイル。復旧は無い）と、保存先（ファイルだけが持つ）
    let (file_path, path, target) = match file {
        Opened::File(path, target) => (path.clone(), path, Some(target)),
        Opened::Backup(path) | Opened::ImportedYlp(path) => (path, PathBuf::new(), None),
        Opened::Recovered => (PathBuf::new(), PathBuf::new(), None),
    };
    state.session.project = Some(ProjectFile {
        path,
        target,
        original: std::sync::Arc::new(project),
    });
    // 効果の入力（焼いたマップ・モデル・棚の画像）を渡し、入力がそろわない効果を持つセットは読むだけにする
    let waiting = state.lock_sets_missing_inputs();
    if !waiting.is_empty() {
        kind = NoticeKind::Warning;
        text += " ";
        text += &state.lang.with_reason(
            state.lang.t("project-some-texture-sets-are-read"),
            waiting.join(state.lang.t("project-text")),
        );
    }
    // モデルのファイルの参照（view.json）があれば、別のスレッドで読み直す（読み終えたら結び付ける）。参照は .pgt からの相対の
    // パスなので、ファイルの無いプロジェクト（復旧した世代）では読み直さない（保存し直した後に開けば読む）
    // Live Link の相手の文書（livelink.json）なら、Unity なしで同じモデルとポーズに開き直す（モデルのファイルの参照は残すだけ）
    let link_note = match livelink.map(|b| b.map(|b| crate::livelink::store::restore(&b))) {
        Ok(Some(Ok(request))) => {
            state.services.link_reopen = Some(request);
            None
        }
        Ok(Some(Err(_))) | Err(_) => Some(state.lang.t("project-the-live-link-model-is")),
        Ok(None) => None,
    };
    if let Some(note) = link_note {
        text += &format!(" {note}");
        kind = NoticeKind::Warning;
    }
    let note = match view_model {
        Ok(Some(stored)) if state.services.link_reopen.is_some() => {
            state.np.model_file = Some(crate::newproject::reopen::resolve_model_path(
                &stored, &file_path,
            ));
            None
        }
        Ok(Some(_)) if file_path.as_os_str().is_empty() => None,
        Ok(Some(stored)) => {
            crate::newproject::reopen::start(state, &file_path, &stored, &text, kind)
        }
        Ok(None) => None,
        Err(e) => Some(state.lang.f(
            "project-cannot-read-the-model-reference",
            &[("e", &state.lang.io_error(&e))],
        )),
    };
    // モデルの参照の但し書き（読めない参照・ネットワーク上のモデル）は気をつけること
    if let Some(note) = note {
        text += &format!(" {note}");
        kind = NoticeKind::Warning;
    }
    state.notify(kind, Source::Open, text);
}

/// 開いたときの知らせのうち、棚を読めなかった分（読めた棚には None。先頭に空白を置いて、知らせの文へ続ける）。
pub fn unreadable_shelf_notice(state: &AppState) -> Option<String> {
    let reason = state.shelf.unavailable.as_ref()?.reason(state.lang);
    Some(state.lang.f(
        "project-the-project-s-assets-cannot",
        &[("reason", &reason)],
    ))
}

impl AppState {
    /// プロジェクトを入れ替えた直後の、プロジェクトの名乗りを初期化する（棚・ファイルとの結び付き・題名・保存先のフォルダー・変更の印）。
    /// 動いている棚の仕事は前の棚から引き継ぐ。ファイルとの結び付き（`project`）は空にする（開いたときは後で入れる）。
    pub(crate) fn reset_project_identity(&mut self, name: String, shelf: ShelfState) {
        self.shelf = shelf.inherit_running_from(&self.shelf);
        self.session.reset_identity(name);
    }

    /// `reset_project_identity` に加えて、開いた .pgt を最近開いたプロジェクトの先頭へ入れる。
    fn reset_to_opened_file(&mut self, name: String, shelf: ShelfState, path: &Path) {
        self.reset_project_identity(name, shelf);
        self.recent_projects.add(path);
    }
}

/// 新しいプロジェクト（空の 2048² のセット 1 つ）にする。Live Link のモデルがあれば、そのマテリアルにセットを付ける。前のプロジェクトの
/// モデル（FBX・試しの人形）は外す。テンプレート・モデル・解像度などを選ぶウィンドウは `newproject`。
pub fn new_into(state: &mut AppState) {
    if state.is_saving() {
        state.refuse(
            Source::Project,
            state.lang.with_reason(
                state.lang.t("project-cannot-create-a-new-project"),
                crate::lang::refusals::saving(state.lang),
            ),
        );
        return;
    }
    state.np_project_replaced();
    state.drop_project_model();
    let (doc, _) = starter_document_in(DEFAULT_DOCUMENT_SIZE, DEFAULT_DOCUMENT_SIZE, state.lang);
    let sets = TextureSets::first_in(&doc, state.lang);
    state.replace_sets(sets, doc);
    let name = state.lang.t("project-untitled").into();
    state.reset_project_identity(name, ShelfState::default());
    state.info(Source::Project, state.lang.t("project-new-project-created"));
}

/// 開いた・保存した時のプロジェクト（`base`）から、文書を別の物に替えたセットの ID（セットの今の文書の ID が、`base` の同じセットの正本の
/// 文書 ID と違うもの。PSD を「今のセットへ」取り込み直すと文書は新しい ID になる）。`sets` はセットの ID と今の文書の ID。保存と配布用の
/// 写しが、古い PSD の原本（`imported-original.psd`）を持ち越さないために使う。
pub(crate) fn replaced_sets<'a>(
    base: Option<&Project>,
    sets: impl Iterator<Item = (&'a str, u128)>,
) -> Vec<String> {
    let Some(base) = base else { return Vec::new() };
    sets.filter(|(id, doc)| {
        base.sets()
            .iter()
            .find(|s| s.id == *id)
            .is_some_and(|s| s.document.id() != crate::sets::guid_string(*doc))
    })
    .map(|(id, _)| id.to_owned())
    .collect()
}

/// 保存した .pgt が、`limits`（今の「レイヤーのメモリ」の予算から）を超えて開き直せないときの短い知らせ。上限は大きな形（`PGT-4`）だけに
/// かかる（今の形は今の上限に収まるときだけ書く）。
pub(crate) fn reopen_note(
    lang: Lang,
    project: &Project,
    limits: &pigmentra_io::Limits,
) -> Option<String> {
    let archive = project.original_archive();
    if archive.manifest_version() < 4 {
        return None;
    }
    limits
        .check(
            archive
                .entries()
                .iter()
                .map(|(name, blob)| (name.as_str(), blob.len())),
        )
        .err()?;
    Some(lang.t("project-too-large-to-reopen-within").into())
}

/// 保存の知らせのうち退避の文。前の版は、退避する設定で上書きしたときだけ残る（退避しない設定・新規の保存では作らない）。
/// 古い退避の整理で消せなかったものは、保存の成功と別に知らせる（保存は済んでいる）。
fn backup_text(lang: Lang, path: &Path, report: &pigmentra_io::SaveReport) -> String {
    let mut text = String::new();
    if report.backup.is_some() {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        text += &lang.f("project-previous-version-backups", &[("name", &name)]);
    }
    if let Some(first) = report.prune_failures.first() {
        let n = report.prune_failures.len();
        let reason = lang.file_error(&first.error);
        text += &lang.f(
            "project-could-not-delete-old-backups",
            &[("n", &Count(n)), ("reason", &reason)],
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 保存した大きな形（`PGT-4`）の .pgt を今の予算で開き直せないときは、保存の知らせで言う（一様なタイルのレイヤーは core の画素が小さい
    /// まま正本だけが大きくなる）。開き直せるもの・今の形のものには何も言わない。
    #[test]
    fn a_saved_file_the_budget_cannot_reopen_is_told_when_saving() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/project-reopen-tests")
            .join(std::process::id().to_string());
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = AppState::new(128, 128);
        let ts = s.session.doc.tile_size();
        let flat = [40u8, 80, 120, 255].repeat((ts * ts) as usize);
        for i in 0..8 {
            let id = s.session.doc.add_layer(&format!("平ら {i}")).unwrap();
            for ty in 0..128 / ts {
                for tx in 0..128 / ts {
                    s.session
                        .doc
                        .import_tile(id, Channel::Color, TileCoord::new(tx, ty), &flat)
                        .unwrap();
                }
            }
        }
        s.session.mark_modified();
        let small = pigmentra_io::Thresholds {
            classic_total_bytes: 1 << 10,
            ..pigmentra_io::Thresholds::REAL
        };
        let path = dir.join("平ら.pgt");
        small.scoped(|| s.apply(crate::state::Action::SaveProjectAs(path.clone())));
        assert!(s.message.starts_with("保存しました"), "{}", s.message);
        let saved = s.session.project.as_ref().unwrap().project();
        assert_eq!(saved.original_archive().manifest_version(), 4);
        let document: u64 = saved
            .original_archive()
            .entries()
            .iter()
            .filter(|(n, _)| n.contains("document.utpaint"))
            .map(|(_, b)| b.len())
            .sum();
        assert!(
            document > 4 * 1000 * s.session.doc.allocated_bytes(),
            "{document}"
        );
        let tight = pigmentra_io::Limits {
            document_bytes: document - 1,
            other_bytes: pigmentra_io::Limits::default().other_bytes,
        };
        let note = reopen_note(Lang::Ja, saved, &tight).expect("開き直せないと言う");
        assert!(
            note.contains("「レイヤーのメモリ」の予算") && !note.contains("MiB"),
            "{note}"
        );
        assert!(reopen_note(Lang::En, saved, &tight)
            .unwrap()
            .contains("Layer memory budget"));
        // 言ったとおり、その上限の読み手は断る
        assert!(matches!(
            pigmentra_io::Package::open(&path, &tight),
            Err(pigmentra_io::Error::Budget(_))
        ));
        let enough = pigmentra_io::Limits {
            document_bytes: document,
            ..tight
        };
        assert_eq!(reopen_note(Lang::Ja, saved, &enough), None);
        pigmentra_io::Package::open(&path, &enough).unwrap();
        // 今の形（今の上限に収まる）には上限の予算はかからない
        let classic = dir.join("今の形.pgt");
        s.apply(crate::state::Action::SaveProjectAs(classic));
        let saved = s.session.project.as_ref().unwrap().project();
        assert!(saved.original_archive().manifest_version() <= 3);
        assert_eq!(reopen_note(Lang::Ja, saved, &tight), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_backup_text_names_the_kept_version_and_the_old_ones_that_could_not_be_deleted() {
        use pigmentra_io::{FileStamp, PruneFailure, SaveReport};
        let report = |backup: bool, failures: usize| SaveReport {
            stamp: FileStamp {
                sha256: String::new(),
                length: 0,
                modified: std::time::UNIX_EPOCH,
            },
            project: None,
            backup: backup.then(|| PathBuf::from("a.pgt-backups~/a-20260101T000000000Z.pgt")),
            prune_failures: (0..failures)
                .map(|i| PruneFailure {
                    path: PathBuf::from(format!("old-{i}.pgt")),
                    error: std::io::Error::from(std::io::ErrorKind::PermissionDenied),
                })
                .collect(),
        };
        let path = Path::new("dir/a.pgt");
        // 退避しない設定・新規の保存は、何も言わない
        assert_eq!(backup_text(Lang::Ja, path, &report(false, 0)), "");
        assert_eq!(backup_text(Lang::En, path, &report(false, 0)), "");
        assert_eq!(
            backup_text(Lang::Ja, path, &report(true, 0)),
            " 前のバージョンは a.pgt-backups~ に残しました。"
        );
        assert_eq!(
            backup_text(Lang::En, path, &report(true, 0)),
            " Previous version: a.pgt-backups~."
        );
        // 整理で消せなかったものは件数と理由（OS のエラーの種類）。保存の成功の文は消さない
        let one = backup_text(Lang::En, path, &report(true, 1));
        assert_eq!(
            one,
            " Previous version: a.pgt-backups~. Could not delete 1 old backup (Access denied)."
        );
        let many = backup_text(Lang::En, path, &report(true, 3));
        assert!(
            many.ends_with("Could not delete 3 old backups (Access denied)."),
            "{many}"
        );
        let ja = backup_text(Lang::Ja, path, &report(true, 2));
        assert!(
            ja.contains("古い退避 2 件を消せませんでした（アクセスが拒否されました）"),
            "{ja}"
        );
        // 退避しない設定のとき整理は走らないが、理由だけがある報告でも文にする
        assert!(backup_text(Lang::En, path, &report(false, 1))
            .starts_with(" Could not delete 1 old backup"));
    }

    #[test]
    fn a_set_is_read_within_the_given_pixel_budget_and_a_refusal_names_the_budget() {
        use pigmentra_core::Rgba8;
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/project-budget-tests")
            .join(std::process::id().to_string());
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("budget.pgt");
        // 256 × 256 の 4 タイル（128 × 128 × 4 バイト = 64 KiB ずつ）を塗った文書を保存する
        let mut source = AppState::new(256, 256);
        let layer = source.session.selected_layer.unwrap();
        for (x, y) in [(0, 0), (128, 0), (0, 128), (128, 128)] {
            source
                .session
                .doc
                .set_pixel(layer, x, y, Rgba8::new(1, 2, 3, 255))
                .unwrap();
        }
        let bytes = source.session.doc.allocated_bytes();
        assert_eq!(bytes, 4 * 65536);
        source.apply(crate::state::Action::SaveProjectAs(path.clone()));
        assert!(!source.session.is_modified(), "{}", source.message);
        // ちょうどの予算なら読める
        let native = pigmentra_io::NativeDocument::from_core(&source.session.doc).unwrap();
        assert_eq!(
            to_core(
                &pigmentra_io::SetDocument::in_memory(native.clone()),
                Lang::Ja,
                bytes
            )
            .unwrap()
            .allocated_bytes(),
            bytes
        );
        // 1 バイト足りなければ、壊れたファイルではなく予算として断る（日英）
        let ja = to_core(
            &pigmentra_io::SetDocument::in_memory(native.clone()),
            Lang::Ja,
            bytes - 1,
        )
        .err()
        .expect("断る");
        assert!(ja.contains("予算"), "{ja}");
        let en = to_core(
            &pigmentra_io::SetDocument::in_memory(native.clone()),
            Lang::En,
            bytes - 1,
        )
        .err()
        .expect("断る");
        assert_eq!(en, "Size, count or memory limit exceeded");
        // 開く: 予算に収まれば編集できるセット、収まらなければ読むだけのセット（理由つき）。どちらも元のファイルは変えない
        let mut opened = AppState::new(64, 64);
        open_within(&mut opened, &path, bytes);
        assert!(opened.read_only_reason().is_none(), "{}", opened.message);
        assert_eq!(opened.session.doc.allocated_bytes(), bytes);
        let mut refused = AppState::new(64, 64);
        open_within(&mut refused, &path, bytes - 1);
        assert!(
            refused
                .read_only_reason()
                .is_some_and(|r| r.contains("予算")),
            "{:?}",
            refused.read_only_reason()
        );
        assert!(
            refused.message.contains("読むだけで開いたテクスチャセット"),
            "{}",
            refused.message
        );
        // 普通の開き方は設定の予算（既定は 256 MiB 以上）で読む
        let mut normal = AppState::new(64, 64);
        open_into(&mut normal, &path);
        assert!(normal.read_only_reason().is_none(), "{}", normal.message);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn preview_flips_the_png_rows_to_bottom_up() {
        // 3 × 2: 上の行が赤、下の行が透明（RGB は残す）
        let mut img = image::RgbaImage::new(3, 2);
        for x in 0..3 {
            img.put_pixel(x, 0, image::Rgba([255, 0, 0, 255]));
            img.put_pixel(x, 1, image::Rgba([10, 20, 30, 0]));
        }
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let (doc, note) = preview_document(Some(&png), 3, 2, Lang::Ja);
        assert!(note.is_none());
        let px = |x, y| crate::engine::layer_pixel(&doc.layers()[0], x, y);
        assert_eq!(
            px(1, 1),
            [255, 0, 0, 255],
            "PNG の上の行は文書の上（y = 1）"
        );
        assert_eq!(px(1, 0), [10, 20, 30, 0], "透明の画素の RGB も保つ");
        assert!(!doc.can_undo());
        let (_, note) = preview_document(Some(&png), 4, 2, Lang::Ja);
        assert!(note.unwrap().contains("大きさ"));
        let (doc, note) = preview_document(None, 8, 8, Lang::Ja);
        assert!(note.is_some());
        assert_eq!((doc.width(), doc.layers().len()), (8, 1));
    }

    #[test]
    fn importing_a_ylp_opens_unsaved_and_saves_as_pgt_without_touching_original() {
        use pigmentra_core::Rgba8;
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/project-import-ylp-tests")
            .join(std::process::id().to_string());
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Pigmentra で 1 点塗った .pgt を作り、YoluPainter の .ylp の入れ物（mimetype・目録の印・ylp.json）に包み直す
        let src_pgt = dir.join("source.pgt");
        let mut author = AppState::new(32, 32);
        let layer = author.session.selected_layer.unwrap();
        author
            .session
            .doc
            .set_pixel(layer, 5, 7, Rgba8::new(210, 60, 140, 255))
            .unwrap();
        author.apply(crate::state::Action::SaveProjectAs(src_pgt.clone()));
        assert!(!author.session.is_modified(), "{}", author.message);
        let pgt_bytes = std::fs::read(&src_pgt).unwrap();
        let pkg = pigmentra_io::Package::read_bytes(&pgt_bytes, &pigmentra_io::Limits::default())
            .unwrap();
        let mut ylp_entries = std::collections::BTreeMap::new();
        for (name, blob) in pkg.entries() {
            let name = if name == "pgt.json" {
                "ylp.json".to_owned()
            } else {
                name.clone()
            };
            ylp_entries.insert(name, blob.bytes().unwrap().to_vec());
        }
        let ylp_bytes = pigmentra_io::Archive::from_entries_profile(
            ylp_entries,
            3,
            "application/x-yolupainter",
            "YOLUPAINTER-YLP-",
        )
        .unwrap()
        .to_bytes()
        .unwrap();
        let ylp_path = dir.join("LegacyAvatar.ylp");
        std::fs::write(&ylp_path, &ylp_bytes).unwrap();
        let painted = |app: &AppState| {
            let id = app.session.selected_layer.unwrap();
            crate::engine::layer_pixel(app.session.doc.layer(id).unwrap(), 5, 7)
        };

        // 取り込み: 保存していない文書として開き、元の .ylp を保存先にしない
        let mut app = AppState::new(64, 64);
        app.apply(crate::state::Action::ImportYlp(ylp_path.clone()));
        assert_eq!(app.session.project_name, "LegacyAvatar", "{}", app.message);
        assert!(app.session.is_modified(), "保存していない文書として開く");
        assert!(
            !app.session.project.as_ref().unwrap().is_file(),
            "元の .ylp を保存先にしない"
        );
        assert_eq!(painted(&app), [210, 60, 140, 255]);
        // 保存の頼みは名前を付けて保存になり、元の .ylp は変わらない
        app.apply(crate::state::Action::SaveProject);
        assert_eq!(
            app.outbox.dialog_request,
            Some(crate::state::DialogRequest::SaveAs)
        );
        assert_eq!(
            std::fs::read(&ylp_path).unwrap(),
            ylp_bytes,
            "元の .ylp は変わらない"
        );

        // .pgt として保存し、開き直しても画素が残る
        let out_pgt = dir.join("LegacyAvatar.pgt");
        app.apply(crate::state::Action::SaveProjectAs(out_pgt.clone()));
        assert!(!app.session.is_modified(), "{}", app.message);
        let mut reopened = AppState::new(64, 64);
        reopened.apply(crate::state::Action::OpenProject(out_pgt));
        assert_eq!(painted(&reopened), [210, 60, 140, 255]);

        // 「開く」に .ylp を渡しても取り込みになる
        let mut via_open = AppState::new(64, 64);
        via_open.apply(crate::state::Action::OpenProject(ylp_path.clone()));
        assert_eq!(via_open.session.project_name, "LegacyAvatar");
        assert!(via_open.session.is_modified());
        assert!(!via_open.session.project.as_ref().unwrap().is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
