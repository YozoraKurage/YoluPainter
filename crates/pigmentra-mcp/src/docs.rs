//! 使う人向けの文書（リポジトリの `docs/`）を実行ファイルに埋め込み、MCP の資料 `pigmentra://docs/<名前>` として返す。
//!
//! 埋め込むので、入れてある版の文書がそのまま返る（ネットを読まず、`.mcpb` の中の実行ファイル 1 つでも同じ）。開発の手順（`DEVELOPMENT.md`・
//! `RELEASING.md`）は入れない。`docs/` に文書を足したら、ここへ足す（試験が、足し忘れを断る）。

use pigmentra_ops::Lang;

/// 資料の URI の前半。
pub const URI_PREFIX: &str = "pigmentra://docs/";

/// 文書 1 つ（日本語と英語。無い言語は None）。
pub struct Doc {
    /// 資料の名前（`pigmentra://docs/<name>`）。
    pub name: &'static str,
    pub ja: Option<&'static str>,
    pub en: Option<&'static str>,
}

impl Doc {
    /// 既定の言語の本文（英語があれば英語、無ければ日本語）。
    pub fn default_text(&self) -> (&'static str, Lang) {
        match (self.en, self.ja) {
            (Some(en), _) => (en, Lang::En),
            (None, Some(ja)) => (ja, Lang::Ja),
            (None, None) => unreachable!("文書には少なくとも 1 つの言語がある"),
        }
    }
    pub fn text(&self, lang: Lang) -> Option<&'static str> {
        lang.pick(self.ja, self.en)
    }
}

/// 埋め込む文書（`docs/` の `.md` から開発用を除いた全部）。
pub fn all() -> &'static [Doc] {
    macro_rules! ja {
        ($file:literal) => {
            Some(include_str!(concat!("../../../docs/", $file)))
        };
    }
    macro_rules! en {
        ($file:literal) => {
            Some(include_str!(concat!("../../../docs/en/", $file)))
        };
    }
    static DOCS: &[Doc] = &[
        Doc {
            name: "guide",
            ja: ja!("GUIDE.md"),
            en: en!("GUIDE.md"),
        },
        Doc {
            name: "guide-start",
            ja: ja!("GUIDE_START.md"),
            en: en!("GUIDE_START.md"),
        },
        Doc {
            name: "guide-paint",
            ja: ja!("GUIDE_PAINT.md"),
            en: en!("GUIDE_PAINT.md"),
        },
        Doc {
            name: "guide-select",
            ja: ja!("GUIDE_SELECT.md"),
            en: en!("GUIDE_SELECT.md"),
        },
        Doc {
            name: "guide-layers",
            ja: ja!("GUIDE_LAYERS.md"),
            en: en!("GUIDE_LAYERS.md"),
        },
        Doc {
            name: "guide-settings",
            ja: ja!("GUIDE_SETTINGS.md"),
            en: en!("GUIDE_SETTINGS.md"),
        },
        Doc {
            name: "guide-keys",
            ja: ja!("GUIDE_KEYS.md"),
            en: en!("GUIDE_KEYS.md"),
        },
        Doc {
            name: "cli",
            ja: ja!("CLI.md"),
            en: en!("CLI.md"),
        },
        Doc {
            name: "mcp",
            ja: ja!("MCP.md"),
            en: en!("MCP.md"),
        },
        Doc {
            name: "unity",
            ja: ja!("UNITY.md"),
            en: en!("UNITY.md"),
        },
        Doc {
            name: "install",
            ja: ja!("INSTALL.md"),
            en: en!("INSTALL.md"),
        },
        Doc {
            name: "building",
            ja: ja!("BUILDING.md"),
            en: en!("BUILDING.md"),
        },
        Doc {
            name: "psd",
            ja: ja!("PSD.md"),
            en: None,
        },
        Doc {
            name: "brush",
            ja: ja!("BRUSH.md"),
            en: None,
        },
        Doc {
            name: "brush-import",
            ja: ja!("BRUSH_IMPORT.md"),
            en: None,
        },
        Doc {
            name: "subtools",
            ja: ja!("SUBTOOLS.md"),
            en: None,
        },
        Doc {
            name: "gradient-map",
            ja: ja!("GRADIENT_MAP.md"),
            en: None,
        },
        Doc {
            name: "preview",
            ja: ja!("PREVIEW.md"),
            en: None,
        },
        Doc {
            name: "recovery",
            ja: ja!("RECOVERY.md"),
            en: None,
        },
        Doc {
            name: "save-for-distribution",
            ja: ja!("SAVE_FOR_DISTRIBUTION.md"),
            en: None,
        },
        Doc {
            name: "pgt-format",
            ja: ja!("PGT_FORMAT.md"),
            en: None,
        },
        Doc {
            name: "pgt-decisions",
            ja: ja!("PGT_DECISIONS.md"),
            en: None,
        },
        Doc {
            name: "livelink",
            ja: ja!("LIVELINK.md"),
            en: en!("LIVELINK.md"),
        },
        Doc {
            name: "guide-fill",
            ja: ja!("GUIDE_FILL.md"),
            en: en!("GUIDE_FILL.md"),
        },
        Doc {
            name: "guide-paths",
            ja: ja!("GUIDE_PATHS.md"),
            en: en!("GUIDE_PATHS.md"),
        },
        Doc {
            name: "guide-3d",
            ja: ja!("GUIDE_3D.md"),
            en: en!("GUIDE_3D.md"),
        },
        Doc {
            name: "guide-files",
            ja: ja!("GUIDE_FILES.md"),
            en: en!("GUIDE_FILES.md"),
        },
    ];
    DOCS
}

/// 資料の名前（`guide`・`guide.ja`・`guide.en`）から、文書と言語を引く。名前だけなら既定の言語。
pub fn find(name: &str) -> Option<(&'static Doc, Lang, &'static str)> {
    let (stem, lang) = match name.rsplit_once('.') {
        Some((stem, "ja")) => (stem, Some(Lang::Ja)),
        Some((stem, "en")) => (stem, Some(Lang::En)),
        _ => (name, None),
    };
    let doc = all().iter().find(|d| d.name == stem)?;
    match lang {
        Some(lang) => Some((doc, lang, doc.text(lang)?)),
        None => {
            let (text, lang) = doc.default_text();
            Some((doc, lang, text))
        }
    }
}

/// 本文の最初の見出し（`# ` の行）。
pub fn title_of(text: &str) -> &str {
    text.lines()
        .find_map(|l| l.strip_prefix("# "))
        .map_or("Pigmentra", str::trim)
}

