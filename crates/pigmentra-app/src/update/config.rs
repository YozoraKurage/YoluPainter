//! 更新の設定の保存。設定のフォルダの `update.conf`（1 行 1 項目）:
//!
//! ```text
//! check_on_startup=on|off   起動時に更新を確かめるか（まだ聞いていなければ、この行は無い）
//! use_beta=on               試験版も更新の候補にするか（入のときだけ書く。切は行が無いのと同じ）
//! ```
//!
//! 旧い版の `check_on_startup` 1 行だけのファイルは、そのまま読める（試験版は切）。旧い版が試験版の行つきのファイルを読むと、
//! 設定が読めない扱いになり、初回の問いがもう一度出る（通信はしない）。
//! 言語の設定（`settings.conf`）とは別のファイルにする: 旧い版が `settings.conf` の知らない行を「言語の設定が読めない」と
//! 扱うので、同じファイルに足すと、旧い版へ戻したときに言語の知らせが出てしまう。
//! 無い・読めない選択は「まだ聞いていない」（試験版は切）として扱い、聞くまで通信しない。
//! 試験版の行を別のファイルにしなかったのは、アンインストーラーが消すファイルを名前で挙げている（`installer/pigmentra.nsi`・
//! `docs/INSTALL.md` の表）ため。増やすと、その 3 か所と試験を揃える必要がある。

use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// 起動時に更新を確かめるか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preference {
    /// まだ聞いていない（聞くまで、通信しない）。
    #[default]
    Unset,
    On,
    Off,
}

/// 設定ファイル（`settings.conf`）と同じフォルダの `update.conf`。
pub fn path_for(settings: &Path) -> Option<PathBuf> {
    Some(settings.parent()?.join("update.conf"))
}

/// `update.conf` に保存する値の全部。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stored {
    pub check: Preference,
    /// 試験版も更新の候補にする（設定「試験版を使う」）。
    pub beta: bool,
}

fn invalid(what: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

/// 無ければ既定（まだ聞いていない・試験版は切）。読めなければ `InvalidData`（呼び出し側は既定として扱う）。
pub fn load(path: &Path) -> io::Result<Stored> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Stored::default()),
        Err(e) => return Err(e),
    };
    let mut text = String::new();
    file.take(1025).read_to_string(&mut text)?;
    if text.len() > 1024 {
        return Err(invalid("update.conf too large"));
    }
    let (mut check, mut beta) = (None, None);
    let mut lines = 0;
    for line in text.trim().lines() {
        lines += 1;
        match line.trim() {
            "check_on_startup=on" if check.is_none() => check = Some(Preference::On),
            "check_on_startup=off" if check.is_none() => check = Some(Preference::Off),
            "use_beta=on" if beta.is_none() => beta = Some(true),
            "use_beta=off" if beta.is_none() => beta = Some(false),
            _ => return Err(invalid("invalid update setting")),
        }
    }
    if lines == 0 {
        return Err(invalid("invalid update setting"));
    }
    Ok(Stored {
        check: check.unwrap_or(Preference::Unset),
        beta: beta.unwrap_or(false),
    })
}

/// 一時ファイルに書いてから 1 回の rename で置く（書きかけの設定を残さない）。
/// 何も設定していない（まだ聞いていない・試験版は切）ときは、ファイルを置かない（あれば消す）。
pub fn save(path: &Path, stored: &Stored) -> io::Result<()> {
    let mut text = String::new();
    match stored.check {
        Preference::On => text.push_str("check_on_startup=on\n"),
        Preference::Off => text.push_str("check_on_startup=off\n"),
        Preference::Unset => {}
    }
    if stored.beta {
        text.push_str("use_beta=on\n");
    }
    if text.is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "settings directory missing"))?;
    std::fs::create_dir_all(parent)?;
    pigmentra_io::atomic::replace_bytes(path, text.as_bytes())
}

