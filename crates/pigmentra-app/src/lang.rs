//! 画面の言葉（日本語・英語・繁體中文（台灣））。文は `locales/<言語>/<モジュール>.ftl` に置き、呼ぶ場所はキーで引く（`lang.t("キー")`・引数のある文は
//! `lang.f("キー", &[("名前", &値)])`）。名前・状態・短い理由だけ。説明はツールチップ（キーの終わりが `-tip`）。
//! 状態は `AppState::lang`。試験は同じ画面で言語を替えて文言を確かめる。

/// 画面の言語。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    #[default]
    Ja,
    En,
    /// 繁體中文（台灣）。`.ftl` の無い文（`pick` の日英の対）は英語で出す。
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
            Lang::ZhTw => "繁體中文（台灣）",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_by_language() {
        assert_eq!(Lang::Ja.pick("あ", "a"), "あ");
        assert_eq!(Lang::En.pick("あ".to_string(), "a".to_string()), "a");
        assert_eq!(Lang::default(), Lang::Ja);
    }

    /// `Lang::reason` が、本物の `Reason` から `.ftl` のキーを引いて、日英の文を返す。
    #[test]
    fn reason_comes_from_the_ftl() {
        use pigmentra_core::Reason;
        assert_eq!(
            Lang::En.reason(Reason::ColorBalanceRange),
            "Color balance (−100–100)"
        );
        assert_eq!(
            Lang::Ja.reason(Reason::ColorBalanceRange),
            "カラーバランス（−100〜100）"
        );
    }

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    /// 初めての起動の言語（Windows 以外）: 上書きが先、`LC_ALL` が `LANG` より先、`ja` で始まれば日本語。
    /// `C`・空・知らない言語・手がかりが無いときは英語。
    #[test]
    fn the_first_language_follows_the_environment() {
        let lang = |pairs| system_lang_from(env(pairs), None);
        assert_eq!(lang(&[("LANG", "ja_JP.UTF-8")]), Lang::Ja);
        assert_eq!(lang(&[("LANG", "ja")]), Lang::Ja);
        assert_eq!(lang(&[("LANG", "en_US.UTF-8")]), Lang::En);
        assert_eq!(
            lang(&[("LC_ALL", "en_US.UTF-8"), ("LANG", "ja_JP.UTF-8")]),
            Lang::En
        );
        assert_eq!(
            lang(&[("LC_ALL", "ja_JP.UTF-8"), ("LANG", "en_US.UTF-8")]),
            Lang::Ja
        );
        assert_eq!(
            lang(&[("LC_MESSAGES", "ja_JP.UTF-8"), ("LANG", "en_US")]),
            Lang::Ja
        );
        assert_eq!(
            lang(&[("PIGMENTRA_LANG", "en"), ("LC_ALL", "ja_JP.UTF-8")]),
            Lang::En
        );
        assert_eq!(
            lang(&[("PIGMENTRA_LANG", "ja"), ("LANG", "en_US.UTF-8")]),
            Lang::Ja
        );
        for unknown in ["C", "C.UTF-8", "POSIX", "", "zh_CN.UTF-8", "fr_FR"] {
            let value = unknown.to_owned();
            let get = move |name: &str| (name == "LANG").then(|| value.clone());
            assert_eq!(system_lang_from(get, None), Lang::En, "{unknown:?}");
        }
        assert_eq!(lang(&[]), Lang::En, "手がかりが無ければ英語");
        // 上書きが読めない値のときは、その先を見る
        assert_eq!(
            lang(&[("PIGMENTRA_LANG", "xx"), ("LANG", "ja_JP.UTF-8")]),
            Lang::Ja
        );
    }

    /// Windows は、OS の表示言語の主言語が日本語なら日本語、それ以外（英語・中国語・0）は英語。ロケールの環境変数は見ない。
    /// 明示の上書きだけが OS の言語より先。
    #[test]
    fn on_windows_the_display_language_decides() {
        let lang = |pairs, id| system_lang_from(env(pairs), Some(id));
        assert_eq!(lang(&[], 0x0411), Lang::Ja, "ja-JP");
        assert_eq!(lang(&[], 0x0409), Lang::En, "en-US");
        assert_eq!(lang(&[], 0x0809), Lang::En, "en-GB");
        assert_eq!(lang(&[], 0x0804), Lang::En, "zh-CN");
        assert_eq!(lang(&[], 0x0404), Lang::ZhTw, "zh-TW");
        assert_eq!(lang(&[], 0x0C04), Lang::ZhTw, "zh-HK");
        assert_eq!(lang(&[], 0x1404), Lang::ZhTw, "zh-MO");
        assert_eq!(lang(&[], 0x7C04), Lang::ZhTw, "zh-Hant");
        assert_eq!(lang(&[], 0x1004), Lang::En, "zh-SG");
        assert_eq!(lang(&[], 0x0000), Lang::En, "中立");
        // 主言語は下位 10 ビット（上位は副言語）
        assert_eq!(lang(&[], 0x0011), Lang::Ja);
        assert_eq!(lang(&[], 0x0009), Lang::En);
        // ロケールの環境変数は見ない
        assert_eq!(lang(&[("LANG", "ja_JP.UTF-8")], 0x0409), Lang::En);
        assert_eq!(lang(&[("LC_ALL", "en_US")], 0x0411), Lang::Ja);
        // 上書きは OS の言語より先（読めない値は飛ばす）
        assert_eq!(lang(&[("PIGMENTRA_LANG", "en")], 0x0411), Lang::En);
        assert_eq!(lang(&[("PIGMENTRA_LANG", "ja")], 0x0409), Lang::Ja);
        assert_eq!(lang(&[("PIGMENTRA_LANG", "xx")], 0x0411), Lang::Ja);
        assert_eq!(lang(&[("PIGMENTRA_LANG", "zh-TW")], 0x0409), Lang::ZhTw);
    }

    /// 繁體中文のロケール（台灣・香港・澳門・zh-Hant）は繁體中文、簡体字（zh_CN・zh_SG・zh-Hans）は英語。
    #[test]
    fn traditional_chinese_locales_choose_traditional_chinese() {
        for (locale, expected) in [
            ("zh_TW.UTF-8", Lang::ZhTw),
            ("zh_HK", Lang::ZhTw),
            ("zh-MO", Lang::ZhTw),
            ("zh-Hant", Lang::ZhTw),
            ("zh_Hant_TW.UTF-8", Lang::ZhTw),
            ("zh_CN.UTF-8", Lang::En),
            ("zh_SG", Lang::En),
            ("zh-Hans", Lang::En),
        ] {
            let value = locale.to_owned();
            let get = move |name: &str| (name == "LANG").then(|| value.clone());
            assert_eq!(system_lang_from(get, None), expected, "{locale}");
        }
        assert_eq!(
            system_lang_from(
                env(&[("LC_ALL", "zh_TW.UTF-8"), ("LANG", "ja_JP.UTF-8")]),
                None
            ),
            Lang::ZhTw
        );
    }

    /// 設定のファイルの言語の名前は行き来する。日英の対しか無い文は、繁體中文では英語。
    #[test]
    fn codes_round_trip_and_traditional_chinese_falls_back_to_english() {
        for lang in Lang::ALL {
            assert_eq!(Lang::from_code(lang.code()), Some(lang));
        }
        assert_eq!(Lang::from_code("zh-TW"), Some(Lang::ZhTw));
        assert_eq!(Lang::from_code("zh"), None);
        assert_eq!(Lang::ZhTw.pick("あ", "a"), "a");
        assert_eq!(Lang::ZhTw.ops(), pigmentra_ops::Lang::En);
        assert_eq!(Lang::ZhTw.quote("A"), "「A」");
        assert_eq!(
            Lang::ZhTw.with_reason("無法儲存", "空間不足。"),
            "無法儲存（空間不足）。"
        );
    }

    /// 断り・失敗の文は「何が（なぜ）」の 1 つの文。理由の句点は重ねない。
    #[test]
    fn a_reason_joins_what_failed_in_one_sentence() {
        assert_eq!(
            Lang::Ja.with_reason("アセットに保存できません", "アセットがいっぱいです。"),
            "アセットに保存できません（アセットがいっぱいです）。"
        );
        assert_eq!(
            Lang::En.with_reason("Cannot save to the project's assets.", "Assets are full."),
            "Cannot save to the project's assets (Assets are full)."
        );
        assert_eq!(
            Lang::En.in_set("A", "Cannot read the selection (Invalid data)."),
            "In texture set \"A\", cannot read the selection (Invalid data)."
        );
        assert_eq!(
            Lang::Ja.in_set("A", "選択範囲を読めません。"),
            "テクスチャセット「A」で、選択範囲を読めません。"
        );
        assert_eq!(
            Lang::Ja.kept_in_file("ポーズを読めません（壊れています）。".into()),
            "ポーズを読めません（壊れています）。ファイルには残っています。"
        );
        assert_eq!(Lang::Ja.with_reason("開けません", " "), "開けません。");
        assert_eq!(Lang::Ja.quote("a"), "「a」");
        assert_eq!(Lang::En.quote("a"), "\"a\"");
    }
}

mod catalog;
mod errors;
pub mod refusals;
pub use catalog::{reason_key, Arg, Count};
pub use errors::{
    brush_import_error, library_io_error, library_known_error, path_error, psd_copy_refusal,
    psd_copy_refusal_tooltip, rebind_error, shelf_io_error,
};
pub(crate) use errors::{
    hide_preset_save_error, inactive_effect_reason, pose_preset_save_error, update_failure,
    update_start_failure,
};
