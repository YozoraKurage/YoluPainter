//! 画面の言葉（日本語・英語・正體中文）。文は `locales/<言語>/<モジュール>.ftl` に置き、呼ぶ場所はキーで引く（`lang.t("キー")`・引数のある文は
//! `lang.f("キー", &[("名前", &値)])`）。名前・状態・短い理由だけ。説明はツールチップ（キーの終わりが `-tip`）。
//! 状態は `AppState::lang`。試験は同じ画面で言語を替えて文言を確かめる。

/// 画面の言語。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    #[default]
    Ja,
    En,
    /// 正體中文。`.ftl` の無い文（`pick` の日英の対）は英語で出す。
    ZhTw,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::Ja, Lang::En, Lang::ZhTw];

    /// 言語ごとの値から今の言語のものを選ぶ（日英の対しか無い文。繁體中文は英語を出す）。
    pub fn pick<T>(self, ja: T, en: T) -> T {
        match self {
            Lang::Ja => ja,
            Lang::En | Lang::ZhTw => en,
        }
    }

    /// 設定のファイル（`language=`）とロケールの名前（`ja`・`en`・`zh-TW`）。
    pub fn code(self) -> &'static str {
        match self {
            Lang::Ja => "ja",
            Lang::En => "en",
            Lang::ZhTw => "zh-TW",
        }
    }

    /// `code` の逆（設定のファイルの値）。
    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|lang| lang.code() == code)
    }

    /// CLI・MCP と同じ文を使う所の言語（`pigmentra_ops` は日英だけなので、繁體中文は英語）。
    pub fn ops(self) -> pigmentra_ops::Lang {
        match self {
            Lang::Ja => pigmentra_ops::Lang::Ja,
            Lang::En | Lang::ZhTw => pigmentra_ops::Lang::En,
        }
    }

    /// 画面の文（`locales/<言語>/<モジュール>.ftl` のキー）。引数の無い文。
    pub fn t(self, key: &'static str) -> &'static str {
        catalog::text(self, key)
    }

    /// 引数のある文。引数は Rust で書式を済ませた値（`Display`）で渡し、英語の複数形を選ぶ数だけは [`Count`] で渡す。
    pub fn f(self, key: &'static str, args: &[(&'static str, &dyn Arg)]) -> String {
        catalog::format_with(self, key, args)
    }

    /// core の断りの理由の文（キーは [`reason_key`]）。
    pub fn reason(self, reason: pigmentra_core::Reason) -> &'static str {
        catalog::reason(self, reason)
    }

    /// 言語の自分の言葉での名前（言語の選択肢に出す）。
    pub fn name(self) -> &'static str {
        match self {
            Lang::Ja => "日本語",
            Lang::En => "English",
            Lang::ZhTw => "正體中文",
        }
    }

    /// 断り・失敗の文: 「何が」の文に理由を括弧で添えた 1 つの文（「アセットに保存できません（アセットがいっぱいです）。」・
    /// "Cannot save to the project's assets (assets are full)."）。「できません: 理由」のように、文と文をコロンでつながない。
    /// 理由の終わりの句点は外す（英語の理由の頭の大文字は残す。"Krita …" のような名前を小文字にしないため）。理由が空なら「何が」だけの文。
    pub fn with_reason(self, what: impl AsRef<str>, reason: impl AsRef<str>) -> String {
        let what = what.as_ref().trim_end_matches(['。', '.']);
        let reason = reason.as_ref().trim().trim_end_matches(['。', '.']);
        match (self, reason.is_empty()) {
            (Lang::Ja | Lang::ZhTw, true) => format!("{what}。"),
            (Lang::En, true) => format!("{what}."),
            (Lang::Ja | Lang::ZhTw, false) => format!("{what}（{reason}）。"),
            (Lang::En, false) => format!("{what} ({reason})."),
        }
    }

    /// テクスチャセットの中で起きたことの文（「テクスチャセット「A」で、選択範囲を読めません（…）。」・
    /// `In texture set "A", cannot read the selection (…).`）。
    pub fn in_set(self, set: &str, sentence: &str) -> String {
        let set = self.quote(set);
        match self {
            Lang::Ja => format!("テクスチャセット{set}で、{sentence}"),
            Lang::En => format!("In texture set {set}, {}", lower_first(sentence)),
            Lang::ZhTw => format!("在紋理集{set}中，{sentence}"),
        }
    }

    /// 読めなかったがファイルには残っていることを添えた文（「〜を読めません（理由）。ファイルには残っています。」）。
    pub fn kept_in_file(self, sentence: String) -> String {
        sentence + self.t("lang-it-is-kept-in-the")
    }

    /// 文の中に置く名前（「名前」・"name"。英語の文は ASCII の引用符で、日本語が混じらない限り ASCII のまま）。
    pub fn quote(self, name: &str) -> String {
        match self {
            Lang::Ja | Lang::ZhTw => format!("「{name}」"),
            Lang::En => format!("\"{name}\""),
        }
    }
}

impl From<pigmentra_ops::Lang> for Lang {
    fn from(lang: pigmentra_ops::Lang) -> Self {
        match lang {
            pigmentra_ops::Lang::Ja => Lang::Ja,
            pigmentra_ops::Lang::En => Lang::En,
        }
    }
}

/// 初めて起動したときの言語（設定のファイルに言語がまだ無いときだけ使う）。OS の言語が日本語なら日本語、繁體中文（台灣・香港・澳門・
/// zh-Hant）なら繁體中文、それ以外と分からないときは英語。
pub fn system_lang() -> Lang {
    system_lang_from(|name| std::env::var(name).ok(), os_ui_language())
}

/// `system_lang` の中身。順に見る: 環境変数 `PIGMENTRA_LANG`（明示の上書き）→ OS の表示言語（`os_ui_language`。Windows だけ）→
/// ない OS は `LC_ALL`・`LC_MESSAGES`・`LANG`（`ja` で始まれば日本語、`zh_TW` などは繁體中文）。どれでも分からなければ英語。
/// Windows は、表示言語が日本語・繁體中文以外ならロケールの環境変数（Git Bash などが持ち込む）を見ずに英語にする。
pub fn system_lang_from(get: impl Fn(&str) -> Option<String>, os_ui: Option<u16>) -> Lang {
    let found = from_names(&get, &["PIGMENTRA_LANG"]).or_else(|| match os_ui {
        Some(id) => Some(os_ui_lang(id)),
        None => from_names(&get, &["LC_ALL", "LC_MESSAGES", "LANG"]),
    });
    found.unwrap_or(Lang::En)
}

/// 環境変数を順に見て、初めに分かった言語（`C`・空・知らない言語は飛ばして次を見る）。
fn from_names(get: &impl Fn(&str) -> Option<String>, names: &[&str]) -> Option<Lang> {
    names.iter().find_map(|name| {
        let value = get(name)?;
        if is_traditional_chinese(&value) {
            return Some(Lang::ZhTw);
        }
        pigmentra_ops::Lang::parse(&value).map(Lang::from)
    })
}

/// ロケールの名前が繁體中文か（`zh_TW.UTF-8`・`zh-HK`・`zh_MO`・`zh-Hant`・`zh-Hant-TW`。`zh_CN` などの簡体字は違う）。
fn is_traditional_chinese(locale: &str) -> bool {
    let tag = locale
        .split(['.', '@'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .replace('_', "-");
    matches!(tag.as_str(), "zh-tw" | "zh-hk" | "zh-mo")
        || tag == "zh-hant"
        || tag.starts_with("zh-hant-")
}

/// Windows の言語 ID（`LANGID`）から: 主言語（下位 10 ビット）が日本語なら日本語、中国語の台灣・香港・澳門・繁體なら繁體中文、ほかは英語。
fn os_ui_lang(id: u16) -> Lang {
    const LANG_JAPANESE: u16 = 0x11;
    const TRADITIONAL_CHINESE: [u16; 4] = [0x0404, 0x0C04, 0x1404, 0x7C04];
    if id & 0x3ff == LANG_JAPANESE {
        Lang::Ja
    } else if TRADITIONAL_CHINESE.contains(&id) {
        Lang::ZhTw
    } else {
        Lang::En
    }
}

/// OS の表示言語の言語 ID（Windows の `GetUserDefaultUILanguage`）。Windows 以外は None。
#[cfg(windows)]
fn os_ui_language() -> Option<u16> {
    // SAFETY: 引数なしで値を返すだけの関数
    Some(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() })
}

#[cfg(not(windows))]
fn os_ui_language() -> Option<u16> {
    None
}

/// 英語の文の頭の大文字を小文字にする（文の途中に続けるとき。続く字が小文字のときだけ: "Cannot read …" → "cannot read …"、"PNG …" はそのまま）。
fn lower_first(text: &str) -> std::borrow::Cow<'_, str> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(first), Some(second))
            if first.is_ascii_uppercase() && second.is_ascii_lowercase() =>
        {
            std::borrow::Cow::Owned(format!("{}{}", first.to_ascii_lowercase(), &text[1..]))
        }
        _ => std::borrow::Cow::Borrowed(text),
    }
}

mod catalog;
#[doc(hidden)]
pub mod errors;
pub mod refusals;
pub use catalog::{reason_key, Arg, Count};
pub use errors::{
    brush_import_error, library_io_error, library_known_error, path_error, psd_copy_refusal,
    psd_copy_refusal_tooltip, rebind_error, shelf_io_error,
};
#[doc(hidden)]
pub use errors::{
    hide_preset_save_error, inactive_effect_reason, pose_preset_save_error, update_failure,
    update_start_failure,
};
