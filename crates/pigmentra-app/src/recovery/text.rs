//! 復旧の画面の言葉（日本語と英語）。名前・状態・短い理由だけで、説明はツールチップに置く。

use std::time::Duration;

use pigmentra_io::StoreError;

use super::{RecoveryError, Usage};
use crate::lang::{Count, Lang};

/// 復旧から開いたプロジェクトの名前（保存していない）。
pub fn recovered_name(lang: Lang) -> &'static str {
    lang.t("recovery-untitled-recovered")
}

impl Lang {
    /// 復旧の失敗の短い理由。日本語は診断をそのまま、英語は種類ごとの短い文にする。
    pub fn recovery_error(self, error: &RecoveryError) -> String {
        match error {
            RecoveryError::Store(e) => self.store_error(e),
            RecoveryError::Project(e) => self.io_error(e),
            RecoveryError::Io(e) => self.file_error(e),
            RecoveryError::Text(text) => text.clone(),
            RecoveryError::Panicked => self.t("recovery-internal-error-while-writing").into(),
            RecoveryError::NotPool => self.t("recovery-not-a-generation-in-the").into(),
        }
    }

    pub fn store_error(self, error: &StoreError) -> String {
        match error {
            StoreError::Io(e) => self.file_error(e),
            StoreError::LowSpace(_) => self.t("recovery-low-disk-space").into(),
            _ if self == Self::Ja => error.to_string(),
            StoreError::NoGeneration => "No generation".into(),
            StoreError::AlreadyExists => "The folder already has a generation".into(),
            StoreError::Changed(_) => "The recovery folder was changed outside".into(),
            StoreError::Busy => "Another writer is using the recovery folder".into(),
            StoreError::Corrupt(_) => "Damaged generation".into(),
            StoreError::Budget(why) => self
                .budget_reason(why)
                .unwrap_or_else(|| "Size limit exceeded".into()),
            StoreError::InvalidArgument(_) => "Invalid setting".into(),
        }
    }

    /// 書き置きに失敗したときの状態の帯の文。空きが少なくて書かなかったときは、失敗ではなく見送り。
    pub fn recovery_failed(self, error: &RecoveryError) -> String {
        if matches!(error, RecoveryError::Store(StoreError::LowSpace(_))) {
            return self.with_reason(
                self.t("recovery-recovery-checkpoint-skipped"),
                self.recovery_error(error),
            );
        }
        self.with_reason(
            self.t("recovery-recovery-checkpoint-failed"),
            self.recovery_error(error),
        )
    }

    pub fn recovery_working_again(self) -> &'static str {
        self.t("recovery-recovery-checkpoints-are-working-again")
    }

    pub fn recovery_cannot_open(self, error: &RecoveryError) -> String {
        self.with_reason(
            self.t("recovery-cannot-open-the-recovery"),
            self.recovery_error(error),
        )
    }

    /// 設定のファイルの読み込みで気づいたこと（初めの 1 つだけを短く）。
    pub fn recovery_settings_problem(self, problem: &super::settings::Problem) -> String {
        use super::settings::Problem;
        match problem {
            Problem::OutOfRange { key, value, range } => self.f(
                "recovery-recovery-setting-is-out-of",
                &[
                    ("key", &key),
                    ("value", &value),
                    ("range", &range.0),
                    ("range_2", &range.1),
                ],
            ),
            Problem::RelativeDirectory(dir) => {
                self.f("recovery-recovery-folder-is-not-absolute", &[("dir", &dir)])
            }
            Problem::Unreadable(reason) => {
                let reason = self.file_error(&reason.to_error());
                self.f(
                    "recovery-generations-are-not-trimmed-because",
                    &[("reason", &reason)],
                )
            }
            Problem::PreviousRun(reason) => {
                let reason = self.file_error(&reason.to_error());
                self.with_reason(
                    self.t("recovery-cannot-settle-the-previous-recovery"),
                    reason,
                )
            }
        }
    }

    pub fn recovery_unavailable(self, error: &RecoveryError) -> String {
        self.with_reason(
            self.t("recovery-recovery-is-unavailable"),
            self.recovery_error(error),
        )
    }

    /// ウィンドウの下の帯に出す、復旧が使っている量（短く。内訳はツールチップ）。
    pub fn recovery_usage_text(self, usage: &Usage) -> String {
        let used = bytes_text(usage.total());
        self.f("recovery-in-use", &[("used", &used)])
    }

    /// 使っている量の内訳（ツールチップ）。`cap` は上限、`free` はディスクの空き（分からなければ None）。
    pub fn recovery_usage_tip(self, usage: &Usage, cap: u64, free: Option<u64>) -> String {
        let mut lines = vec![
            self.t("recovery-disk-space-used-by-recovery-tip")
                .to_owned(),
            format!(
                "{}  {}",
                self.t("recovery-this-session-tip"),
                bytes_text(usage.own)
            ),
            format!(
                "{}  {}",
                self.t("recovery-crashed-sessions-tip"),
                bytes_text(usage.crashed)
            ),
            format!(
                "{}  {}",
                self.t("recovery-closed-sessions-tip"),
                bytes_text(usage.closed)
            ),
        ];
        if usage.others > 0 {
            lines.push(format!(
                "{}  {}",
                self.t("recovery-other-windows-tip"),
                bytes_text(usage.others)
            ));
        }
        lines.push(format!(
            "{}  {}",
            self.t("recovery-limit-tip"),
            bytes_text(cap)
        ));
        if let Some(free) = free {
            lines.push(format!(
                "{}  {}",
                self.t("recovery-free-on-disk-tip"),
                bytes_text(free)
            ));
        }
        lines.join("\n")
    }

    /// 世代の経過時間（一覧の右の列）。
    pub fn age_text(self, age: Duration) -> String {
        let s = age.as_secs();
        match s {
            0..=9 => self.t("recovery-just-now").into(),
            10..=59 => self.f("recovery-s-ago", &[("s", &s)]),
            60..=3599 => self.f("recovery-min-ago", &[("s", &(s / 60))]),
            3600..=86399 => self.f("recovery-h-ago", &[("s", &(s / 3600))]),
            _ => self.f("recovery-d-ago", &[("s", &(s / 86400))]),
        }
    }

    pub fn sets_text(self, count: usize) -> String {
        self.f("recovery-sets-count", &[("count", &Count(count))])
    }
}

/// バイト数を短く（GB は 10 未満で小数 1 桁。1 GB = 1024 MB）。
pub fn bytes_text(bytes: u64) -> String {
    const KIB: u64 = 1 << 10;
    const MIB: u64 = 1 << 20;
    const GIB: u64 = 1 << 30;
    if bytes >= GIB {
        let gb = bytes as f64 / GIB as f64;
        if gb < 10.0 {
            format!("{gb:.1} GB")
        } else {
            format!("{gb:.0} GB")
        }
    } else if bytes >= MIB {
        format!("{} MB", (bytes + MIB / 2) / MIB)
    } else {
        format!("{} KB", bytes / KIB)
    }
}

/// 設定の名前のツールチップ（`key` は "interval"・"keep"・"disk"）。いま選んでいる値は帯に出ているので、繰り返さない。
pub fn settings_tip(lang: Lang, key: &str) -> &'static str {
    match key {
        "interval" => lang.t("recovery-time-from-a-change-to-tip"),
        "disk" => lang.t("recovery-how-much-disk-space-the-tip"),
        _ => lang.t("recovery-number-of-generations-to-keep-tip"),
    }
}

/// UTC の時刻の文字列（ツールチップ）。世代の名前の時刻（UTC の Unix ミリ秒）から。
pub fn utc_text(ms: u64) -> String {
    let stamp = pigmentra_io::utc_stamp(ms);
    format!(
        "{}-{}-{} {}:{}:{} UTC",
        &stamp[0..4],
        &stamp[4..6],
        &stamp[6..8],
        &stamp[9..11],
        &stamp[11..13],
        &stamp[13..15]
    )
}

