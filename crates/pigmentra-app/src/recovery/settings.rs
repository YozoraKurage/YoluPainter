//! 復旧の設定（書き置きの間隔・終わったストロークの数・残す世代の数・使うディスクの量・置き場）。言語の設定（`settings.conf`）とは別の
//! `recovery.conf`（同じフォルダ）に、`キー=値` を 1 行ずつ書く。範囲の外の値は、Unity 版の設定と同じく既定へ戻し、
//! 理由を返す（ファイルは、保存し直すまで触らない）。

use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// 書き置きの間隔（秒）の範囲。
pub const INTERVAL_RANGE: (u32, u32) = (5, 600);
/// 残す世代の数の範囲（今と 1 つ前を含むので 2 以上）。
pub const KEEP_RANGE: (u32, u32) = (2, 1000);
/// ストロークの数の上限（0 は数では書かない）。
pub const MAX_STROKES: u32 = 1000;
/// 詳しくで指定できる、復旧が使うディスクの量（GiB）の範囲。
pub const DISK_GIB_RANGE: (u32, u32) = (1, 256);

const GIB: u64 = 1 << 30;

/// 復旧が使ってよいディスクの量（上限）。超えたぶんは古い世代から消す（`quota`）。段を選ぶか、詳しくで GiB を指定する。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiskBudget {
    /// 2 GiB と、復旧が使えるディスク（空き + 今使っている量）の 10% の小さいほう（下限 256 MiB）。量が分からなければ 2 GiB。
    #[default]
    Auto,
    /// 1 GiB。
    Low,
    /// 2 GiB。
    Standard,
    /// 8 GiB。
    High,
    /// 詳しくで指定した量（GiB）。
    Gib(u32),
}

impl DiskBudget {
    /// ウィンドウの選択肢に並べる段（指定した量は並べない）。
    pub const LEVELS: [DiskBudget; 4] = [
        DiskBudget::Auto,
        DiskBudget::Low,
        DiskBudget::Standard,
        DiskBudget::High,
    ];
    /// 自動の上限（バイト）と、復旧が使えるディスクのうち自動が使う割合（分母）・下限。
    pub const AUTO_CAP: u64 = 2 * GIB;
    pub const AUTO_DIVISOR: u64 = 10;
    pub const AUTO_FLOOR: u64 = GIB / 4;

    /// 設定のファイルの値。
    pub fn key(self) -> String {
        match self {
            DiskBudget::Auto => "auto".into(),
            DiskBudget::Low => "low".into(),
            DiskBudget::Standard => "standard".into(),
            DiskBudget::High => "high".into(),
            DiskBudget::Gib(n) => n.clamp(DISK_GIB_RANGE.0, DISK_GIB_RANGE.1).to_string(),
        }
    }

    /// 設定のファイルの値から。範囲の外の数・知らない語は None。
    pub fn parse(value: &str) -> Option<DiskBudget> {
        match value {
            "auto" => Some(DiskBudget::Auto),
            "low" => Some(DiskBudget::Low),
            "standard" => Some(DiskBudget::Standard),
            "high" => Some(DiskBudget::High),
            _ => value
                .parse::<u32>()
                .ok()
                .filter(|n| (DISK_GIB_RANGE.0..=DISK_GIB_RANGE.1).contains(n))
                .map(DiskBudget::Gib),
        }
    }

    /// ウィンドウに出す名前（数は出さない。指定した量は「指定」とだけ）。
    pub fn name(self, lang: crate::lang::Lang) -> &'static str {
        match self {
            DiskBudget::Auto => lang.t("recovery-automatic"),
            DiskBudget::Low => lang.t("recovery-low"),
            DiskBudget::Standard => lang.t("recovery-standard"),
            DiskBudget::High => lang.t("recovery-high"),
            DiskBudget::Gib(_) => lang.t("recovery-custom"),
        }
    }

    /// 上限（バイト）。`available` は置き場のボリュームの空き、`used` は復旧が今使っている量（分からなければ None・0）。
    pub fn cap(self, available: Option<u64>, used: u64) -> u64 {
        match self {
            DiskBudget::Auto => match available {
                Some(free) => (free.saturating_add(used) / Self::AUTO_DIVISOR)
                    .clamp(Self::AUTO_FLOOR, Self::AUTO_CAP),
                None => Self::AUTO_CAP,
            },
            DiskBudget::Low => GIB,
            DiskBudget::Standard => 2 * GIB,
            DiskBudget::High => 8 * GIB,
            DiskBudget::Gib(n) => u64::from(n.clamp(DISK_GIB_RANGE.0, DISK_GIB_RANGE.1)) * GIB,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoverySettings {
    /// 変更があってから（連続して描いているときは前の書き置きから）、書くまでの時間。
    pub interval_seconds: u32,
    /// 前の書き置きから、終わったストロークがこの数に達したら、時間を待たずに書く。0 は数では書かない。
    pub strokes_between: u32,
    /// 閉じた置き場に残す世代の数、と、この実行の置き場で残す世代の数。
    pub generations_to_keep: u32,
    /// 復旧が使ってよいディスクの量。超えたぶんは古い世代から消す。
    pub disk: DiskBudget,
    /// 置き場。無ければ設定のフォルダの下の `recovery`。
    pub directory: Option<PathBuf>,
}

impl Default for RecoverySettings {
    fn default() -> Self {
        Self {
            interval_seconds: 15,
            strokes_between: 10,
            generations_to_keep: 3,
            disk: DiskBudget::default(),
            directory: None,
        }
    }
}

/// 読み書きの失敗の理由（種類と OS の番号。画面が言語に合わせた短い文にする）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IoReason {
    pub kind: io::ErrorKind,
    pub os: Option<i32>,
}
impl IoReason {
    pub fn of(error: &io::Error) -> Self {
        Self {
            kind: error.kind(),
            os: error.raw_os_error(),
        }
    }
    pub(crate) fn to_error(&self) -> io::Error {
        match self.os {
            Some(code) => io::Error::from_raw_os_error(code),
            None => io::Error::from(self.kind),
        }
    }
}

/// 起動で気づいたこと（設定のファイルの読み込み・前の実行の後片付け。画面は種類から短い文を作る）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// キーの値が範囲の外（キー、書いてあった値、範囲）。既定へ戻した。
    OutOfRange {
        key: &'static str,
        value: String,
        range: (u32, u32),
    },
    /// 置き場が絶対パスではない。既定へ戻した。
    RelativeDirectory(String),
    /// 設定のファイルを読めない（権限・大きすぎる・UTF-8 でないなど）。既定の間隔で動くが、利用者が選んだ世代の数・置き場は
    /// 分からないので、世代は整理せず、設定のファイルにも書かない。
    Unreadable(IoReason),
    /// 前の実行の印（`session.lock`）を片付けられなかった（権限・ディスクの空きなど）。その世代は落ちた実行のものとして一覧に残る。
    PreviousRun(IoReason),
}

impl RecoverySettings {
    /// 設定のファイル（言語の設定と同じフォルダの `recovery.conf`）。
    pub(crate) fn path() -> Option<PathBuf> {
        crate::settings::path().map(|p| p.with_file_name("recovery.conf"))
    }

    /// 置き場の根。設定の `directory` か、設定のファイル（`conf`）と同じフォルダの下の `recovery`。どちらも決まらなければ None
    /// （復旧を使わない）。
    pub(crate) fn root_beside(&self, conf: Option<&Path>) -> Option<PathBuf> {
        self.directory
            .clone()
            .or_else(|| conf.and_then(|p| p.parent().map(|d| d.join("recovery"))))
    }

    /// ファイルを読む。無ければ既定。読めなければ Err（呼ぶ側は `Problem::Unreadable` で知らせ、世代を整理せず、ファイルを
    /// 上書きしない）。範囲の外は既定へ戻して `Problem` を返す。
    pub fn load(path: &Path) -> io::Result<(Self, Vec<Problem>)> {
        let file = match std::fs::File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((Self::default(), vec![])),
            Err(e) => return Err(e),
        };
        let mut text = String::new();
        file.take(4097).read_to_string(&mut text)?;
        if text.len() > 4096 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "settings too large",
            ));
        }
        Ok(Self::parse(&text))
    }

    #[doc(hidden)]
    pub fn parse(text: &str) -> (Self, Vec<Problem>) {
        let mut settings = Self::default();
        let mut problems = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            let mut number = |name: &'static str, range: (u32, u32), slot: &mut u32| match value
                .parse::<u32>()
            {
                Ok(n) if (range.0..=range.1).contains(&n) => *slot = n,
                _ => problems.push(Problem::OutOfRange {
                    key: name,
                    value: value.to_owned(),
                    range,
                }),
            };
            match key {
                "interval" => number("interval", INTERVAL_RANGE, &mut settings.interval_seconds),
                "generations" => {
                    number("generations", KEEP_RANGE, &mut settings.generations_to_keep)
                }
                "strokes" => number("strokes", (0, MAX_STROKES), &mut settings.strokes_between),
                "disk" => match DiskBudget::parse(value) {
                    Some(budget) => settings.disk = budget,
                    None => problems.push(Problem::OutOfRange {
                        key: "disk",
                        value: value.to_owned(),
                        range: DISK_GIB_RANGE,
                    }),
                },
                "directory" if !value.is_empty() => {
                    if Path::new(value).is_absolute() {
                        settings.directory = Some(PathBuf::from(value));
                    } else {
                        problems.push(Problem::RelativeDirectory(value.to_owned()));
                    }
                }
                _ => {}
            }
        }
        (settings, problems)
    }

    /// 書く（検証した一時ファイルから 1 回の置き換え。書けなければ元のまま）。
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let parent = path.parent().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "settings directory missing")
        })?;
        std::fs::create_dir_all(parent)?;
        let mut text = format!(
            "interval={}\nstrokes={}\ngenerations={}\ndisk={}\n",
            self.interval_seconds,
            self.strokes_between,
            self.generations_to_keep,
            self.disk.key()
        );
        if let Some(dir) = &self.directory {
            text.push_str(&format!("directory={}\n", dir.display()));
        }
        pigmentra_io::atomic::replace_bytes(path, text.as_bytes())
    }
}
