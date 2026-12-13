//! 利用者ごとのアプリ設定。文書・試験の AppState とは独立して読み書きする。
//!
//! 設定のファイルは `キー=値` を 1 行ずつ。**既定の値は書かない**（言語は常に書く）ので、何も変えていない間は今までと同じ中身で、
//! 知らないキーは読み飛ばす（新しい版が足した項目で壊れない）。正しくない値は、その項目だけを既定へ戻して理由（`Problem`）を返し、
//! ほかの項目は生かす。読んだだけではファイルに触らず、設定を変えて書き直すときに置き換える。
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use pigmentra_io::{BackupKeep, MAX_BACKUPS_TO_KEEP};

use crate::engine::DEFAULT_SOURCE_BUDGET_BYTES;
use crate::gpu_memory::GpuMemory;
use crate::lang::Lang;
use crate::pen::adjust::{PressureAdjust, MIN_SPAN};

/// 設定のファイルの場所（設定のフォルダが分からなければ None）。
pub fn path() -> Option<PathBuf> {
    config_path(std::env::consts::OS, |key| {
        std::env::var_os(key).map(PathBuf::from)
    })
}

/// 最近開いたプロジェクトの一覧（`recent`）を残す、設定のフォルダの `recent.conf`（設定のフォルダが分からなければ None）。
pub fn recent_path() -> Option<PathBuf> {
    path().map(|p| p.with_file_name("recent.conf"))
}

fn config_base(os: &str, env: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    let absolute = |key| env(key).filter(|p| p.is_absolute());
    match os {
        "windows" => absolute("APPDATA"),
        "macos" => absolute("HOME").map(|p| p.join("Library/Application Support")),
        _ => absolute("XDG_CONFIG_HOME").or_else(|| absolute("HOME").map(|p| p.join(".config"))),
    }
}

#[doc(hidden)]
pub fn config_path(os: &str, env: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    Some(
        config_base(os, env)?
            .join("Pigmentra")
            .join("settings.conf"),
    )
}

/// 棚の場所の既定（設定のフォルダの下の Library）。設定のフォルダが分からなければ None。
pub fn default_library_folder() -> Option<PathBuf> {
    config_base(std::env::consts::OS, |key| {
        std::env::var_os(key).map(PathBuf::from)
    })
    .map(|base| base.join("Pigmentra").join("Library"))
}

// ───────── 値の種類 ─────────

/// メモリの予算の指定: 自動（このマシンのメモリから決める）か MiB。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Budget {
    Auto,
    Mib(u32),
}

/// 予算の種類（文書ごと）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BudgetKind {
    /// 取り消し履歴。
    Undo,
    /// 全レイヤーの画素が使うメモリの合計（画面の名前は「レイヤーのメモリ」）。
    Source,
    /// 1 回の操作（ストローク・塗りつぶし）の巻き戻し用。
    Stroke,
}

impl BudgetKind {
    pub const ALL: [BudgetKind; 3] = [BudgetKind::Undo, BudgetKind::Source, BudgetKind::Stroke];

    /// 設定のファイルのキー。
    pub fn key(self) -> &'static str {
        match self {
            BudgetKind::Undo => "undo_budget_mib",
            BudgetKind::Source => "source_budget_mib",
            BudgetKind::Stroke => "stroke_budget_mib",
        }
    }

    /// 指定できる MiB の範囲。取り消し履歴の 0 は、最小の段数だけを残す。上限は自動の最大（`automatic_mib` の上限）以上。
    /// 古い版（上限 32768）が書いた値はすべてこの範囲に入るので、そのまま読める。
    pub fn range(self) -> (u32, u32) {
        match self {
            BudgetKind::Undo => (0, 16384),
            BudgetKind::Source => (16, 65536),
            BudgetKind::Stroke => (8, 8192),
        }
    }

    /// 自動のときの MiB: 物理メモリの一定の割合（レイヤーのメモリ 1/2・取り消し 1/8・1 回の操作 1/16）を、小さい機械でも作業できる
    /// 下限と、メモリを積んだ機械でも頭打ちにする上限で挟む（16 GB で 取り消し 2048・レイヤーのメモリ 8192・1 回の操作 1024。
    /// 64 GB で 8192・32768・4096。上限は 16384・65536・4096）。
    ///
    /// 予算は使えるメモリの天井で、予約ではない: 文書が実際に使うときに取り、使っていない分は先に確保しない（予算の値で配列を作る所は
    /// 無い）。大きな値を既定にしても、小さな文書を開いているアプリが使うメモリは変わらない。3 つの割合の合計（11/16）は 3 つが同時に天井まで
    /// 使われる前提ではなく、超える操作を断る・古い履歴を捨てる境目の位置を決める。
    pub fn automatic_mib(self, ram_mib: u64) -> u32 {
        let (div, lo, hi) = match self {
            BudgetKind::Undo => (8, 256, 16384),
            BudgetKind::Source => (2, 256, 65536),
            BudgetKind::Stroke => (16, 64, 4096),
        };
        (ram_mib / div).clamp(lo, hi) as u32
    }

    /// 予算の選択肢（自動のほかに並べる MiB）。
    pub fn choices(self) -> &'static [u32] {
        match self {
            BudgetKind::Undo => &[0, 256, 512, 1024, 2048, 4096, 8192, 16384],
            BudgetKind::Source => &[512, 1024, 2048, 4096, 8192, 16384, 32768, 65536],
            BudgetKind::Stroke => &[64, 128, 256, 512, 1024, 2048, 4096],
        }
    }
}

/// 表示の合成をどこで行うか（保存・書き出しの合成は、どれでも CPU が正本）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Compositing {
    /// 使えるなら GPU、ソフトウェアの描画では CPU。
    #[default]
    Auto,
    Gpu,
    Cpu,
}

impl Compositing {
    pub const ALL: [Compositing; 3] = [Compositing::Auto, Compositing::Gpu, Compositing::Cpu];

    fn key(self) -> &'static str {
        match self {
            Compositing::Auto => "auto",
            Compositing::Gpu => "gpu",
            Compositing::Cpu => "cpu",
        }
    }
}

/// Windows でペンの筆圧・傾きなどを読む方式（設定「ペンの入力」。Windows だけで効くが、設定のファイルには同じ書き方で残す）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PenApi {
    /// Windows Ink（WM_POINTER）。
    #[default]
    Ink,
    /// WinTab（`Wintab32.dll`。Wacom などのドライバーが出す）。使えない機械では Windows Ink に戻る。
    WinTab,
}

impl PenApi {
    pub const ALL: [PenApi; 2] = [PenApi::Ink, PenApi::WinTab];

    pub fn key(self) -> &'static str {
        match self {
            PenApi::Ink => "ink",
            PenApi::WinTab => "wintab",
        }
    }
}

/// ディスクキャッシュに使う量の上限の指定: 自動（64 GiB と、置き場所の起動したときの空きの半分の小さい方）か GiB。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskLimit {
    Auto,
    Gib(u32),
}

impl DiskLimit {
    /// 選択肢（自動のほかに並べる GiB）。
    pub const CHOICES: [u32; 8] = [4, 8, 16, 32, 64, 128, 256, 512];
    /// 指定できる GiB の範囲。
    pub const RANGE: (u32, u32) = (1, 4096);
    /// 自動の上限（GiB）。
    pub const AUTO_MAX_GIB: u32 = 64;

    /// バイト。自動は 64 GiB と、空き（分かれば）の半分の小さい方。
    pub fn bytes(self, free: Option<u64>) -> u64 {
        const GIB: u64 = 1 << 30;
        match self {
            DiskLimit::Auto => {
                let most = DiskLimit::AUTO_MAX_GIB as u64 * GIB;
                free.map_or(most, |f| (f / 2).min(most))
            }
            DiskLimit::Gib(n) => n as u64 * GIB,
        }
    }
}

/// 書き出しのパディングに選べる値（テクセル。-1 は無限に広げる、0 は塗り広げない）。
pub const EXPORT_PADDINGS: [i32; 8] = [0, 2, 4, 8, 16, 32, 64, -1];
/// 書き出しのパディングの既定。
pub const DEFAULT_EXPORT_PADDING: i32 = -1;
/// CPU のスレッドの数の上限（論理プロセッサの数より多くてもよい。多すぎると遅くなるだけ）。
pub const MAX_CPU_THREADS: u32 = 1024;
/// 取り消し履歴の予算を超えても残す直近の段数の上限と既定。
pub const MAX_MIN_UNDO_STEPS: u32 = 100;
pub const DEFAULT_MIN_UNDO_STEPS: u32 = 5;

/// 利用者ごとの設定。
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub lang: Lang,
    /// 書き出しで UV の外へ色を塗り広げるテクセルの数（-1 は無限に広げる）。
    pub export_padding: i32,
    /// 書き出しのウィンドウで最後に選んだ出力テンプレート（次に開いたときの選び。文書ごとではなく設定に覚える）。設定のウィンドウの区分には出さない（書き出しのウィンドウが持つ）。
    pub export_form: crate::export::ExportForm,
    pub undo_budget: Budget,
    pub source_budget: Budget,
    pub stroke_budget: Budget,
    /// 取り消し履歴の予算を超えても残す直近の段数。
    pub min_undo_steps: u32,
    /// CPU の処理に使うスレッドの数（None は自動 = 論理プロセッサの数。起動のときに決まる）。
    pub cpu_threads: Option<u32>,
    pub compositing: Compositing,
    /// 画面の更新を、モニターの垂直同期まで待たせるか（既定は待たない。待たないと画面の上下のずれ〔テアリング〕が出うる代わりに、
    /// ペンの入力から線が画面に出るまでの遅れが短い）。ウィンドウの面を作るときに決まるので、変えた値は次の起動から効く
    /// （`view3d::render::wgpu_configuration`）。
    pub vsync: bool,
    /// 棚の場所（None は既定。`default_library_folder`）。
    pub library_folder: Option<PathBuf>,
    /// 上書き保存で置き換えた前の版（退避）をいくつ残すか。
    pub backups: BackupKeep,
    /// 選択範囲の下のボタンの帯を出すか（「選択範囲」メニューで切り替える。設定のウィンドウには無い）。
    pub selection_bar: bool,
    /// 選択のツールのツールプロパティで、作成方法を 4 つ（新規・追加・削除・共通）出すか（切は共通を畳む。設定のウィンドウには無い。
    /// 「共通」を選んでいるあいだは、この設定によらず 4 つ出す）。
    pub selection_all_modes: bool,
    /// 全体の筆圧の調整（端末ごと。ペンの筆圧を、ブラシへ渡す前に下限・上限と曲線で直す。設定の「ペン」の筆圧の調整）。
    pub pressure: PressureAdjust,
    /// macOS のタブレット（Wacom・XP-Pen などのドライバー）の筆圧・傾き・消しゴムの端を NSEvent から読むか（試し。既定は入。`pen::mac_tablet`）。切ると、ペンはマウスと同じに描く。
    /// macOS 以外では使わないが、設定のファイルには同じ書き方で残す（OS をまたいで設定のフォルダを共有しても消さない）。
    pub tablet_pressure: bool,
    /// Windows でペンを Windows Ink と WinTab のどちらで読むか（`pen::win_tab`。既定は Windows Ink）。Windows 以外では使わないが、
    /// 設定のファイルには同じ書き方で残す（OS をまたいで設定のフォルダを共有しても消さない）。
    pub pen_input: PenApi,
    pub navigation: crate::view3d::navigation::Preferences,
    /// 3D の絵の仕上げ（アンチエイリアス・ブルーム。「3D ビューの設定 → 画質」）。
    pub view3d_post: crate::view3d::display::PostFx,
    /// 3D の塗りの切り替え（隠れた所・裏の面・面の向きの弱め・継ぎ目のにじみ。ブラシの詳細の「ストローク」の 3D の組）。
    pub view3d_paint: pigmentra_core::geometry::ProjectionSettings,
    pub uv_wireframe: bool,
    pub uv_wireframe_color: [u8; 4],
    /// 重なった UV のテクセルとアイランドの縁を 2D のキャンバスに出すか（表示のメニュー）と、その色。
    pub uv_overlap: bool,
    pub uv_overlap_color: [u8; 4],
    /// Unity からの Live Link の頼みを受けるか（設定のファイルのキーは前の版と同じ `livelink_on_startup`。--livelink で起動すると、
    /// この設定によらず受ける）。
    pub livelink_on_startup: bool,
    /// Live Link で Unity から受けたマテリアルの値を .pgt に保存するか（`look.json` の `received`。既定は保存する）。
    pub livelink_keep_values: bool,
    /// 外からの操作（MCP のクライアント・コマンドラインなど、同じ PC のプログラムからの命令）を受けるか。既定は切。入っている間だけ
    /// `http://127.0.0.1:<external_ops_port>/mcp` で待つ（`mcp_server`）。
    pub external_ops: bool,
    /// 外からの操作を待つ番号（1024〜65535。既定は `pigmentra_mcp::DEFAULT_PORT`）。
    pub external_ops_port: u16,
    /// カラーの欄を色相の円と中の四角で出すか（切ると四角と色相の帯）。
    pub color_wheel: bool,
    /// GPU のメモリ（3D の絵・キャンバスの GPU の合成・棚のサムネイルへ配る合計。配り方は `gpu_memory`）。
    pub gpu_memory: GpuMemory,
    /// ベイクで GPU の RT コア（ray query）を使うか（既定は入。使えない GPU や、自己照合に通らないときは compute に戻る。切ると常に compute。
    /// ドライバーが固まる PC で切る。環境変数 `PIGMENTRA_BAKE_RAY_QUERY=0` でも既定が切になる）。画面の描画の方式は変えない。
    pub bake_ray_query: bool,
    /// メモリの予算（レイヤーのメモリ＋取り消し履歴）を超えた分のタイルの中身を、ディスクへ逃がすか（`pigmentra_core::tile_cache`）。既定は入。
    pub disk_cache: bool,
    /// ディスクキャッシュのファイルを置くフォルダ（None は OS の一時フォルダ）。
    pub disk_cache_folder: Option<PathBuf>,
    /// ディスクキャッシュに使う量の上限。
    pub disk_cache_limit: DiskLimit,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: Lang::default(),
            export_padding: DEFAULT_EXPORT_PADDING,
            export_form: crate::export::ExportForm::default(),
            undo_budget: Budget::Auto,
            source_budget: Budget::Auto,
            stroke_budget: Budget::Auto,
            min_undo_steps: DEFAULT_MIN_UNDO_STEPS,
            cpu_threads: None,
            compositing: Compositing::Auto,
            vsync: false,
            library_folder: None,
            backups: BackupKeep::All,
            selection_bar: true,
            selection_all_modes: false,
            pressure: PressureAdjust::default(),
            tablet_pressure: true,
            pen_input: PenApi::default(),
            navigation: crate::view3d::navigation::Preferences::default(),
            view3d_post: crate::view3d::display::PostFx::default(),
            view3d_paint: pigmentra_core::geometry::ProjectionSettings::default(),
            uv_wireframe: true,
            uv_wireframe_color: crate::uv_wireframe::DEFAULT_COLOR,
            uv_overlap: false,
            uv_overlap_color: crate::uv_wireframe::DEFAULT_OVERLAP_COLOR,
            livelink_on_startup: true,
            livelink_keep_values: true,
            external_ops: false,
            external_ops_port: pigmentra_mcp::DEFAULT_PORT,
            color_wheel: true,
            gpu_memory: GpuMemory::Auto,
            bake_ray_query: true,
            disk_cache: true,
            disk_cache_folder: None,
            disk_cache_limit: DiskLimit::Auto,
        }
    }
}

impl Settings {
    pub fn budget(&self, kind: BudgetKind) -> Budget {
        match kind {
            BudgetKind::Undo => self.undo_budget,
            BudgetKind::Source => self.source_budget,
            BudgetKind::Stroke => self.stroke_budget,
        }
    }

    pub fn set_budget(&mut self, kind: BudgetKind, budget: Budget) {
        match kind {
            BudgetKind::Undo => self.undo_budget = budget,
            BudgetKind::Source => self.source_budget = budget,
            BudgetKind::Stroke => self.stroke_budget = budget,
        }
    }

    /// 文書に入れる予算（バイト）。自動は `ram_mib` から。
    pub fn budgets(&self, ram_mib: u64) -> Budgets {
        let bytes = |kind: BudgetKind| {
            let mib = match self.budget(kind) {
                Budget::Auto => kind.automatic_mib(ram_mib),
                Budget::Mib(n) => n,
            };
            mib as u64 * 1024 * 1024
        };
        Budgets {
            undo: bytes(BudgetKind::Undo),
            source: bytes(BudgetKind::Source),
            stroke: bytes(BudgetKind::Stroke),
            min_undo_steps: self.min_undo_steps as usize,
        }
    }

    /// 読み込み（.pgt を開く・書き出しが写した文書を戻す）で 1 つの文書に許すレイヤーの画素のバイト数: 設定の予算と core の既定の大きい方。
    /// 設定を上げれば大きな文書も読める。設定を下げても、読めていた文書は読める（今の画素が予算を超えるときは `sync_budgets` が
    /// 予算をその量まで広げて知らせる）。
    pub fn load_source_bytes(&self, ram_mib: u64) -> u64 {
        self.budgets(ram_mib)
            .source
            .max(DEFAULT_SOURCE_BUDGET_BYTES)
    }

    /// 棚の場所（設定になければ既定。設定のフォルダも分からなければ None）。
    pub fn library_folder(&self) -> Option<PathBuf> {
        self.library_folder.clone().or_else(default_library_folder)
    }

    /// ディスクキャッシュの置き場所（設定になければ OS の一時フォルダ）。
    pub fn disk_cache_folder(&self) -> PathBuf {
        self.disk_cache_folder
            .clone()
            .unwrap_or_else(std::env::temp_dir)
    }

    /// タイルの中身を逃がす係に入れる設定。メモリの上限は、レイヤーのメモリと取り消し履歴の予算の和。`free` は置き場所の、起動した
    /// ときの空き（自動のディスクの上限の元。分からなければ None）。
    pub fn cache_settings(
        &self,
        ram_mib: u64,
        free: Option<u64>,
    ) -> pigmentra_core::tile_cache::CacheSettings {
        let budgets = self.budgets(ram_mib);
        pigmentra_core::tile_cache::CacheSettings {
            enabled: self.disk_cache,
            folder: Some(self.disk_cache_folder()),
            memory_limit: budgets.source.saturating_add(budgets.undo),
            disk_limit: self.disk_cache_limit.bytes(free),
        }
    }
}

/// 文書に入れる予算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budgets {
    pub undo: u64,
    pub source: u64,
    pub stroke: u64,
    pub min_undo_steps: usize,
}

/// このマシンの物理メモリ（MiB。分からなければ 8 GiB と仮定。最低 1 GiB）。
pub fn system_memory_mib() -> u64 {
    static RAM: OnceLock<u64> = OnceLock::new();
    *RAM.get_or_init(|| detect_memory_mib().unwrap_or(8192).max(1024))
}

#[cfg(target_os = "linux")]
fn detect_memory_mib() -> Option<u64> {
    parse_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

/// `/proc/meminfo` の MemTotal（kB）を MiB に。
#[cfg_attr(
    not(any(target_os = "linux", feature = "test-hooks")),
    allow(dead_code)
)]
#[doc(hidden)]
pub fn parse_meminfo(text: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib / 1024)
}

#[cfg(windows)]
fn detect_memory_mib() -> Option<u64> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: dwLength を設定した MEMORYSTATUSEX を渡す（Win32 の呼び方どおり）。
    unsafe { GlobalMemoryStatusEx(&mut status).ok()? };
    Some(status.ullTotalPhys / (1024 * 1024))
}

#[cfg(target_os = "macos")]
fn detect_memory_mib() -> Option<u64> {
    let out = std::process::Command::new("sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()?;
    let bytes: u64 = String::from_utf8(out.stdout).ok()?.trim().parse().ok()?;
    Some(bytes / (1024 * 1024))
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn detect_memory_mib() -> Option<u64> {
    None
}

// ───────── 読み込みで見つけた問題 ─────────

/// 読んだときに既定へ戻したもの（画面は種類から短い理由を作る）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// ファイルを読めない（読み込みの失敗・大きすぎる・`キー=値` の形ではない行）。設定は全部既定。
    Unreadable,
    /// 知らない言語（書いてあった値）。
    Language(String),
    /// 値が正しくない項目（設定のファイルのキーと、書いてあった値）。その項目だけ既定。
    Invalid { key: &'static str, value: String },
    /// 退避を残す数が `all` でも 0〜上限の数でもない（書いてあった値）。すべて残す。
    Backups(String),
}

impl Problem {
    /// 状態の帯の短い文。
    pub fn text(&self, lang: Lang) -> String {
        match self {
            Self::Unreadable => lang.t("settings-cannot-read-the-settings").into(),
            Self::Language(_) => lang.t("settings-cannot-read-the-language-setting").into(),
            Self::Invalid { key, value } => {
                let shown: String = value.chars().take(12).collect();
                let name = setting_name(lang, key);
                lang.f(
                    "settings-invalid-setting-using-the-default",
                    &[("name", &name), ("shown", &shown)],
                )
            }
            Self::Backups(value) => {
                let shown: String = value.chars().take(12).collect();
                lang.f(
                    "settings-invalid-backups-to-keep-setting",
                    &[("shown", &shown)],
                )
            }
        }
    }
}

/// 設定のキーの、画面での名前。
pub fn setting_name(lang: Lang, key: &str) -> &'static str {
    match key {
        "language" => lang.t("settings-language"),
        "view3d_orbit" => lang.t("settings-orbit-center"),
        "view3d_zoom" => lang.t("settings-zoom-center"),
        "view3d_axis_ortho" => lang.t("settings-orthographic-on-axis-views"),
        "view3d_antialias" => lang.t("settings-anti-aliasing"),
        "view3d_bloom" => lang.t("settings-bloom"),
        "view3d_bloom_strength" => lang.t("settings-bloom-strength"),
        "view3d_bloom_threshold" => lang.t("settings-bloom-threshold"),
        "view3d_paint_hidden" => lang.t("settings-paint-hidden-areas"),
        "view3d_paint_backfaces" => lang.t("settings-paint-back-faces"),
        "view3d_paint_falloff" => lang.t("settings-fade-by-angle"),
        "view3d_paint_falloff_start" => lang.t("settings-fade-start"),
        "view3d_paint_falloff_end" => lang.t("settings-fade-end"),
        "view3d_paint_seam_bleed" => lang.t("settings-seam-bleed"),
        "view3d_paint_alignment" => lang.t("settings-alignment"),
        "export_padding" => lang.t("settings-export-padding"),
        "export_form" => lang.t("settings-output-template"),
        "undo_budget_mib" => lang.t("settings-undo-history"),
        "source_budget_mib" => lang.t("settings-layer-memory"),
        "stroke_budget_mib" => lang.t("settings-one-operation"),
        "min_undo_steps" => lang.t("settings-minimum-undo-steps"),
        "cpu_threads" => lang.t("settings-cpu-threads"),
        "compositing" => lang.t("settings-display-compositing"),
        "vsync" => lang.t("settings-vsync"),
        "library_folder" => lang.t("settings-library-folder"),
        "backups" => lang.t("settings-backups-to-keep"),
        "gpu_memory" => lang.t("settings-gpu-memory"),
        "bake_ray_query" => lang.t("settings-use-rt-cores-for-baking"),
        "external_ops" => lang.t("settings-accept-external-commands"),
        "external_ops_port" => lang.t("settings-port"),
        "uv_wireframe_color" => lang.t("settings-uv-wireframe-color"),
        "uv_overlap_color" => lang.t("settings-overlapping-uv-color"),
        "pressure_low" => lang.t("settings-pen-pressure-low"),
        "pressure_high" => lang.t("settings-pen-pressure-high"),
        "pressure_curve" => lang.t("settings-pen-pressure-curve"),
        "tablet_pressure" => lang.t("settings-tablet-pressure-experimental"),
        "pen_input" => lang.t("settings-pen-input"),
        "disk_cache" => lang.t("settings-disk-cache"),
        "disk_cache_folder" => lang.t("settings-cache-folder"),
        "disk_cache_limit_gib" => lang.t("settings-cache-limit"),
        _ => lang.t("settings-setting"),
    }
}

// ───────── 読む・書く ─────────

/// 設定のファイルを読む。無ければ既定。値が正しくない項目は既定へ戻して `Problem` を返す（ファイルは、設定を変えて書き直すまで触らない）。
pub fn load(path: &Path) -> (Settings, Vec<Problem>) {
    let (settings, problems, _) = load_marked(path);
    (settings, problems)
}

/// アプリの起動で設定を読む。`load` と同じで、設定に言語が読めなかったとき（ファイルが無い・読めない・`language` の行が無い・値が正しくない）だけ、
/// 言語を `system`（OS の言語。`lang::system_lang`）にする。`language=ja|en|zh-TW` が読めたなら、いつもそれが先。
pub fn load_for_startup(path: &Path, system: Lang) -> (Settings, Vec<Problem>) {
    let (mut settings, problems, has_language) = load_marked(path);
    if !has_language {
        settings.lang = system;
    }
    (settings, problems)
}

/// `load` に、言語をファイルから読めたかを添えたもの。
fn load_marked(path: &Path) -> (Settings, Vec<Problem>, bool) {
    match read(path) {
        Ok(text) => parse_marked(&text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (Settings::default(), Vec::new(), false),
        Err(_) => (Settings::default(), vec![Problem::Unreadable], false),
    }
}

fn read(path: &Path) -> io::Result<String> {
    let file = std::fs::File::open(path)?;
    let mut text = String::new();
    file.take(MAX_FILE_BYTES + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "settings too large",
        ));
    }
    Ok(text)
}

const MAX_FILE_BYTES: u64 = 4096;

#[cfg(feature = "test-hooks")]
#[doc(hidden)]
pub fn parse(text: &str) -> (Settings, Vec<Problem>) {
    let (settings, problems, _) = parse_marked(text);
    (settings, problems)
}

/// 3D の塗りの設定の鍵（`parse_paint` が読む）。
const PAINT_KEYS: [&str; 7] = [
    "view3d_paint_hidden",
    "view3d_paint_backfaces",
    "view3d_paint_falloff",
    "view3d_paint_falloff_start",
    "view3d_paint_falloff_end",
    "view3d_paint_seam_bleed",
    "view3d_paint_alignment",
];

/// `parse` に、言語（`language=ja|en|zh-TW`）を読めたかを添えたもの。読めなかった設定の言語は既定のまま（呼ぶ側が決める）。
fn parse_marked(text: &str) -> (Settings, Vec<Problem>, bool) {
    let mut settings = Settings::default();
    let mut problems = Vec::new();
    let mut has_language = false;
    // 筆圧の調整は 3 つの項目が組で意味を持つので、読み終えてからまとめて作る
    let (mut low, mut high, mut curve) = (None, None, None);
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Some((key, value)) = line.split_once('=') else {
            return (Settings::default(), vec![Problem::Unreadable], false);
        };
        let value = value.trim();
        let mut invalid = |key: &'static str| {
            problems.push(Problem::Invalid {
                key,
                value: value.to_owned(),
            })
        };
        match key.trim() {
            "language" => match Lang::from_code(value) {
                Some(lang) => {
                    settings.lang = lang;
                    has_language = true;
                }
                None => problems.push(Problem::Language(value.to_owned())),
            },
            "export_padding" => match parse_padding(value) {
                Some(v) => settings.export_padding = v,
                None => invalid("export_padding"),
            },
            "export_form" => match crate::export::ExportForm::from_key(value) {
                Some(form) => settings.export_form = form,
                None => invalid("export_form"),
            },
            "min_undo_steps" => match value
                .parse::<u32>()
                .ok()
                .filter(|n| *n <= MAX_MIN_UNDO_STEPS)
            {
                Some(v) => settings.min_undo_steps = v,
                None => invalid("min_undo_steps"),
            },
            "cpu_threads" => match parse_threads(value) {
                Some(v) => settings.cpu_threads = v,
                None => invalid("cpu_threads"),
            },
            "compositing" => match Compositing::ALL.into_iter().find(|c| c.key() == value) {
                Some(c) => settings.compositing = c,
                None => invalid("compositing"),
            },
            // 入れたときだけ書く行（既定は待たない）。読めない値は待たないまま
            "vsync" => settings.vsync = value == "on",
            "library_folder" => match parse_folder(value) {
                Some(v) => settings.library_folder = v,
                None => invalid("library_folder"),
            },
            "backups" => match parse_backups(value) {
                Some(keep) => settings.backups = keep,
                None => problems.push(Problem::Backups(value.to_owned())),
            },
            // 切ったときだけ書く行。読めない値は出す（既定）のまま、理由は出さない
            "selection_bar" => settings.selection_bar = value != "off",
            // 入れたときだけ書く行（既定は切）。読めない値は切のまま
            "selection_all_modes" => settings.selection_all_modes = value == "on",
            "pressure_low" => match value
                .parse::<f32>()
                .ok()
                .filter(|v| (0.0..=1.0 - MIN_SPAN).contains(v))
            {
                Some(v) => low = Some(v),
                None => invalid("pressure_low"),
            },
            "pressure_high" => match value
                .parse::<f32>()
                .ok()
                .filter(|v| (MIN_SPAN..=1.0).contains(v))
            {
                Some(v) => high = Some(v),
                None => invalid("pressure_high"),
            },
            "pressure_curve" => match crate::brushes::store::parse_curve(value)
                .filter(|points| PressureAdjust::new(0.0, 1.0, points.clone()).is_ok())
            {
                Some(points) => curve = Some(points),
                None => invalid("pressure_curve"),
            },
            "view3d_orbit" | "view3d_zoom" | "view3d_axis_ortho" => {
                settings.navigation.parse(key.trim(), value, &mut problems)
            }
            "view3d_antialias" => match value
                .parse::<u32>()
                .ok()
                .filter(|n| crate::view3d::display::SAMPLE_CHOICES.contains(n))
            {
                Some(n) => settings.view3d_post.antialias = n,
                None => invalid("view3d_antialias"),
            },
            "view3d_bloom" => match value {
                "on" => settings.view3d_post.bloom = true,
                "off" => settings.view3d_post.bloom = false,
                _ => invalid("view3d_bloom"),
            },
            "view3d_bloom_strength" => match value
                .parse::<f32>()
                .ok()
                .filter(|v| (0.0..=crate::view3d::display::BLOOM_STRENGTH_MAX).contains(v))
            {
                Some(v) => settings.view3d_post.bloom_strength = v,
                None => invalid("view3d_bloom_strength"),
            },
            "view3d_bloom_threshold" => match value
                .parse::<f32>()
                .ok()
                .filter(|v| (0.0..=crate::view3d::display::BLOOM_THRESHOLD_MAX).contains(v))
            {
                Some(v) => settings.view3d_post.bloom_threshold = v,
                None => invalid("view3d_bloom_threshold"),
            },
            k if PAINT_KEYS.contains(&k) => {
                if let Some(key) = parse_paint(&mut settings.view3d_paint, key.trim(), value) {
                    invalid(key);
                }
            }
            "uv_wireframe" => settings.uv_wireframe = value != "off",
            "uv_wireframe_color" => match crate::uv_wireframe::parse_color(value) {
                Some(c) => settings.uv_wireframe_color = c,
                None => invalid("uv_wireframe_color"),
            },
            "uv_overlap" => settings.uv_overlap = value == "on",
            "uv_overlap_color" => match crate::uv_wireframe::parse_color(value) {
                Some(c) => settings.uv_overlap_color = c,
                None => invalid("uv_overlap_color"),
            },
            "livelink_on_startup" => settings.livelink_on_startup = value != "off",
            "livelink_keep_values" => settings.livelink_keep_values = value != "off",
            // 入れたときだけ書く行（既定は切）。読めない値は切のまま
            "external_ops" => settings.external_ops = value == "on",
            "external_ops_port" => match value.parse::<u16>() {
                Ok(port) if pigmentra_mcp::valid_port(port) => settings.external_ops_port = port,
                _ => invalid("external_ops_port"),
            },
            "color_wheel" => settings.color_wheel = value != "off",
            // 切ったときだけ書く行（既定は入）。読めない値は入のまま
            "tablet_pressure" => settings.tablet_pressure = value != "off",
            "pen_input" => match PenApi::ALL.into_iter().find(|a| a.key() == value) {
                Some(a) => settings.pen_input = a,
                None => invalid("pen_input"),
            },
            "gpu_memory" => match GpuMemory::parse(value) {
                Some(v) => settings.gpu_memory = v,
                None => invalid("gpu_memory"),
            },
            // 切ったときだけ書く行（既定は入）。環境変数と同じく 0・false・off・no が切で、ほかの値は入のまま
            "bake_ray_query" => settings.bake_ray_query = !pigmentra_gpu::is_off_value(value),
            // 切ったときだけ書く行（既定は入）。読めない値は入のまま
            "disk_cache" => settings.disk_cache = value != "off",
            "disk_cache_folder" => match parse_folder(value) {
                Some(v) => settings.disk_cache_folder = v,
                None => invalid("disk_cache_folder"),
            },
            "disk_cache_limit_gib" => match parse_disk_limit(value) {
                Some(v) => settings.disk_cache_limit = v,
                None => invalid("disk_cache_limit_gib"),
            },
            other => {
                if let Some(kind) = BudgetKind::ALL.into_iter().find(|k| k.key() == other) {
                    match parse_budget(kind, value) {
                        Some(b) => settings.set_budget(kind, b),
                        None => invalid(kind.key()),
                    }
                }
                // 知らないキーは読み飛ばす
            }
        }
    }
    // 弱め始めと塗らない角度は組で意味を持つ（塗らない角度は弱め始め以上）
    settings.view3d_paint = settings.view3d_paint.sanitized();
    let (low, high) = (low.unwrap_or(0.0), high.unwrap_or(1.0));
    match PressureAdjust::new(low, high, curve.unwrap_or_default()) {
        Ok(adjust) => settings.pressure = adjust,
        // 下限と上限が近すぎる: 組として使えないので、筆圧の調整は全部既定に戻す
        Err(_) => problems.push(Problem::Invalid {
            key: "pressure_high",
            value: format!("{high}"),
        }),
    }
    (settings, problems, has_language)
}

/// 3D の塗りの切り替えの 1 項目を読む（読めなければ、その項目は既定のまま、正しくない項目のキーを返す）。
fn parse_paint(
    paint: &mut pigmentra_core::geometry::ProjectionSettings,
    key: &str,
    value: &str,
) -> Option<&'static str> {
    let switch = |value: &str| match value {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    };
    let angle = |value: &str| {
        value
            .parse::<f32>()
            .ok()
            .filter(|v| (0.0..=90.0).contains(v))
    };
    match key {
        "view3d_paint_hidden" => match switch(value) {
            Some(v) => paint.paint_hidden = v,
            None => return Some("view3d_paint_hidden"),
        },
        "view3d_paint_backfaces" => match switch(value) {
            Some(v) => paint.paint_backfaces = v,
            None => return Some("view3d_paint_backfaces"),
        },
        "view3d_paint_falloff" => match switch(value) {
            Some(v) => paint.angle_falloff = v,
            None => return Some("view3d_paint_falloff"),
        },
        "view3d_paint_falloff_start" => match angle(value) {
            Some(v) => paint.angle_start = v,
            None => return Some("view3d_paint_falloff_start"),
        },
        "view3d_paint_falloff_end" => match angle(value) {
            Some(v) => paint.angle_end = v,
            None => return Some("view3d_paint_falloff_end"),
        },
        "view3d_paint_alignment" => match pigmentra_core::geometry::SurfaceAlignment::ALL
            .into_iter()
            .find(|a| alignment_key(*a) == value)
        {
            Some(a) => paint.alignment = a,
            None => return Some("view3d_paint_alignment"),
        },
        _ => match value
            .parse::<u32>()
            .ok()
            .filter(|n| *n <= pigmentra_core::geometry::MAX_SEAM_BLEED)
        {
            Some(n) => paint.seam_bleed = n,
            None => return Some("view3d_paint_seam_bleed"),
        },
    }
    None
}

fn parse_padding(value: &str) -> Option<i32> {
    if value == "fill" {
        return Some(-1);
    }
    let n: i32 = value.parse().ok()?;
    (n >= 0 && EXPORT_PADDINGS.contains(&n)).then_some(n)
}

fn parse_budget(kind: BudgetKind, value: &str) -> Option<Budget> {
    if value == "auto" {
        return Some(Budget::Auto);
    }
    let n: u32 = value.parse().ok()?;
    let (lo, hi) = kind.range();
    (lo..=hi).contains(&n).then_some(Budget::Mib(n))
}

/// `auto` か、範囲の中の GiB。
fn parse_disk_limit(value: &str) -> Option<DiskLimit> {
    if value == "auto" {
        return Some(DiskLimit::Auto);
    }
    let n: u32 = value.parse().ok()?;
    let (lo, hi) = DiskLimit::RANGE;
    (lo..=hi).contains(&n).then_some(DiskLimit::Gib(n))
}

/// `auto` か 1〜上限の数（Some(None) が自動）。
fn parse_threads(value: &str) -> Option<Option<u32>> {
    if value == "auto" {
        return Some(None);
    }
    let n: u32 = value.parse().ok()?;
    (1..=MAX_CPU_THREADS).contains(&n).then_some(Some(n))
}

/// `all`（すべて残す）か、0〜上限の数。
fn parse_backups(value: &str) -> Option<BackupKeep> {
    if value == "all" {
        return Some(BackupKeep::All);
    }
    let n: u32 = value.parse().ok()?;
    (n <= MAX_BACKUPS_TO_KEEP).then_some(BackupKeep::Count(n))
}

/// 空は既定（Some(None)）、絶対パスはそのまま。相対パスは、どこからの相対か決まらないので断る。
fn parse_folder(value: &str) -> Option<Option<PathBuf>> {
    if value.is_empty() {
        return Some(None);
    }
    let path = PathBuf::from(value);
    path.is_absolute().then_some(Some(path))
}

/// 書く内容。言語は常に、ほかは既定でないものだけ（何も変えていない間は今までと同じ中身）。
#[doc(hidden)]
pub fn render(settings: &Settings) -> String {
    let mut text = format!("language={}\n", settings.lang.t("settings-en"));
    let default = Settings::default();
    if settings.export_padding != default.export_padding {
        let value = if settings.export_padding < 0 {
            "fill".to_owned()
        } else {
            settings.export_padding.to_string()
        };
        text += &format!("export_padding={value}\n");
    }
    if settings.export_form != default.export_form {
        text += &format!("export_form={}\n", settings.export_form.key());
    }
    for kind in BudgetKind::ALL {
        if let Budget::Mib(n) = settings.budget(kind) {
            let (lo, hi) = kind.range();
            text += &format!("{}={}\n", kind.key(), n.clamp(lo, hi));
        }
    }
    if settings.min_undo_steps != default.min_undo_steps {
        text += &format!(
            "min_undo_steps={}\n",
            settings.min_undo_steps.min(MAX_MIN_UNDO_STEPS)
        );
    }
    if let Some(n) = settings.cpu_threads {
        text += &format!("cpu_threads={}\n", n.clamp(1, MAX_CPU_THREADS));
    }
    if settings.compositing != default.compositing {
        text += &format!("compositing={}\n", settings.compositing.key());
    }
    if settings.vsync {
        text += "vsync=on\n";
    }
    if let BackupKeep::Count(n) = settings.backups {
        text += &format!("backups={}\n", n.min(MAX_BACKUPS_TO_KEEP));
    }
    if !settings.selection_bar {
        text += "selection_bar=off\n";
    }
    if settings.selection_all_modes {
        text += "selection_all_modes=on\n";
    }
    let pressure = &settings.pressure;
    if pressure.low() != 0.0 {
        text += &format!("pressure_low={}\n", pressure.low());
    }
    if pressure.high() != 1.0 {
        text += &format!("pressure_high={}\n", pressure.high());
    }
    if !pressure.curve().is_empty() {
        text += &format!(
            "pressure_curve={}\n",
            crate::brushes::store::curve_text(pressure.curve())
        );
    }
    if !settings.tablet_pressure {
        text += "tablet_pressure=off\n";
    }
    if settings.pen_input != default.pen_input {
        text += &format!("pen_input={}\n", settings.pen_input.key());
    }
    if !settings.bake_ray_query {
        text += "bake_ray_query=off\n";
    }
    settings.navigation.write(&mut text);
    write_post(&mut text, &settings.view3d_post);
    write_paint(&mut text, &settings.view3d_paint);
    crate::uv_wireframe::save_settings(&mut text, settings);
    if !settings.livelink_on_startup {
        text += "livelink_on_startup=off\n";
    }
    if !settings.livelink_keep_values {
        text += "livelink_keep_values=off\n";
    }
    if settings.external_ops {
        text += "external_ops=on\n";
    }
    if settings.external_ops_port != default.external_ops_port {
        text += &format!("external_ops_port={}\n", settings.external_ops_port);
    }
    if !settings.color_wheel {
        text += "color_wheel=off\n";
    }
    if settings.gpu_memory != default.gpu_memory {
        text += &format!("gpu_memory={}\n", settings.gpu_memory.key());
    }
    // 改行を含むパスは書かない（読めなくなる）
    if let Some(folder) = settings.library_folder.as_ref().filter(|p| p.is_absolute()) {
        let shown = folder.to_string_lossy();
        if !shown.contains('\n') {
            text += &format!("library_folder={shown}\n");
        }
    }
    if !settings.disk_cache {
        text += "disk_cache=off\n";
    }
    if let DiskLimit::Gib(n) = settings.disk_cache_limit {
        let (lo, hi) = DiskLimit::RANGE;
        text += &format!("disk_cache_limit_gib={}\n", n.clamp(lo, hi));
    }
    if let Some(folder) = settings
        .disk_cache_folder
        .as_ref()
        .filter(|p| p.is_absolute())
    {
        let shown = folder.to_string_lossy();
        if !shown.contains('\n') {
            text += &format!("disk_cache_folder={shown}\n");
        }
    }
    text
}

/// 3D の絵の仕上げ。既定のものは書かない。範囲の外の値は、書くときに範囲へ収める。
fn write_post(text: &mut String, post: &crate::view3d::display::PostFx) {
    use crate::view3d::display::{PostFx, BLOOM_STRENGTH_MAX, BLOOM_THRESHOLD_MAX, SAMPLE_CHOICES};
    let default = PostFx::default();
    if post.antialias != default.antialias && SAMPLE_CHOICES.contains(&post.antialias) {
        *text += &format!("view3d_antialias={}\n", post.antialias);
    }
    if post.bloom != default.bloom {
        *text += if post.bloom {
            "view3d_bloom=on\n"
        } else {
            "view3d_bloom=off\n"
        };
    }
    let value = |v: f32, max: f32| v.is_finite().then(|| v.clamp(0.0, max));
    if let Some(v) =
        value(post.bloom_strength, BLOOM_STRENGTH_MAX).filter(|v| *v != default.bloom_strength)
    {
        *text += &format!("view3d_bloom_strength={v}\n");
    }
    if let Some(v) =
        value(post.bloom_threshold, BLOOM_THRESHOLD_MAX).filter(|v| *v != default.bloom_threshold)
    {
        *text += &format!("view3d_bloom_threshold={v}\n");
    }
}

/// 3D の塗りの切り替え。既定のものは書かない。範囲の外の値は、書くときに範囲へ収める。
fn write_paint(text: &mut String, paint: &pigmentra_core::geometry::ProjectionSettings) {
    let default = pigmentra_core::geometry::ProjectionSettings::default();
    let paint = paint.sanitized();
    let switch = |v: bool| if v { "on" } else { "off" };
    if paint.paint_hidden != default.paint_hidden {
        *text += &format!("view3d_paint_hidden={}\n", switch(paint.paint_hidden));
    }
    if paint.paint_backfaces != default.paint_backfaces {
        *text += &format!("view3d_paint_backfaces={}\n", switch(paint.paint_backfaces));
    }
    if paint.angle_falloff != default.angle_falloff {
        *text += &format!("view3d_paint_falloff={}\n", switch(paint.angle_falloff));
    }
    if paint.angle_start != default.angle_start {
        *text += &format!("view3d_paint_falloff_start={}\n", paint.angle_start);
    }
    if paint.angle_end != default.angle_end {
        *text += &format!("view3d_paint_falloff_end={}\n", paint.angle_end);
    }
    if paint.seam_bleed != default.seam_bleed {
        *text += &format!("view3d_paint_seam_bleed={}\n", paint.seam_bleed);
    }
    if paint.alignment != default.alignment {
        *text += &format!(
            "view3d_paint_alignment={}\n",
            alignment_key(paint.alignment)
        );
    }
}

/// 3D の塗りのアライメントの、設定のファイルの値。
fn alignment_key(alignment: pigmentra_core::geometry::SurfaceAlignment) -> &'static str {
    match alignment {
        pigmentra_core::geometry::SurfaceAlignment::Camera => "camera",
        pigmentra_core::geometry::SurfaceAlignment::TangentWrap => "tangent_wrap",
    }
}

pub fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "settings directory missing"))?;
    std::fs::create_dir_all(parent)?;
    let text = render(settings);
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "settings too large",
        ));
    }
    pigmentra_io::atomic::replace_bytes(path, text.as_bytes())
}

/// 起動のときに、設定のファイルの CPU のスレッドの数を rayon の全体のスレッドプールに入れる（最初の rayon の利用より前に 1 回。
/// 読めない設定・既に使われた後は何もしない）。自動なら rayon の既定（論理プロセッサの数）のまま。
pub fn apply_thread_setting() {
    let Some(path) = path() else { return };
    let (settings, _) = load(&path);
    if let Some(n) = settings.cpu_threads {
        let _ = rayon::ThreadPoolBuilder::new()
            .num_threads(n as usize)
            .build_global();
    }
}

/// 起動のときに、設定のファイルの「垂直同期」を返す（ウィンドウの面を作る前に 1 回。読めない設定・項目が無いときは待たない）。
/// `apply_thread_setting` と同じく、アプリが後で読む設定と同じファイルを見る。
pub fn startup_vsync() -> bool {
    path().is_some_and(|path| load(&path).0.vsync)
}
