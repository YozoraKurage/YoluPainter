//! 画面のフォント。BIZ UDPGothic（Regular と Bold。SIL OFL 1.1。全文は `assets/fonts/OFL.txt`）を実行ファイルに同梱し、全 OS で同じフォントを使う。
//! OS のフォントを読む方式は、Windows の游ゴシックが縦の寸法の癖で文字を上に寄せ、かなを広げて見せたのでやめた。
//!
//! 英数字も同じフォントで揃える（egui の既定の Ubuntu Light と組まない）: 同じフォントなら、かなと英字の高さと太さが揃い、行の中で字の
//! 大きさがばらつかない。egui の既定のフォントは、このフォントに無い記号（絵文字など）を補う後ろ盾として末尾に残す。
//! 縦の位置はフォントの寸法（ascent 1802・descent 246・1 em = 2048）のとおりで、行の高さの真ん中が漢字の字面の真ん中に合うので、
//! 位置の補正（`y_offset`・`scale`）は入れない（`tests/gui_shell/fonts.rs` が字面の真ん中を測って確かめる）。
//! 一方、BIZ UDPGothic は TrueType のヒンティング命令を持ち、egui の既定（`symmetric_rendering: true`）では ClearType 向けの分岐に入って
//! 12 px（100%）の「8」などで腰や右側の線が細く欠けるため、本体（普通・太字）だけ `symmetric_rendering: false` にする（`skrifa` の `Target::Smooth`）。
//!
//! 下線（_）・ダッシュ（– — ―）・マイナス（−）・上線（‾ ¯）などは、原本のヒンティングの命令が、細い棒（0.3〜0.6 画素）の上下の縁を別々に
//! 画素の格子へ丸め、両方が同じ線に落ちて厚み 0 になる大きさ（12 pt の `_` など）があり、egui は箱の高さが 0 の字を描かない。
//! `FontTweak` の `hinting_target` はこのフォント（命令を持つ）には効かず、`hinting` を切ると全部の字がぼやけるので、消えるグリフだけを
//! 命令なしで抜き出した小さなフォント（`*-Lines.ttf`。作り方は `tools/make-ui-font-lines.py`）を、普通・太字のそれぞれの先頭に置く。
//! 抜粋は縦の寸法が原本と同じで、egui が先頭のフォントの寸法で決める行の高さは変わらない。
//!
//! 正體中文の字のうち BIZ UDPGothic に無いもの（「值」「內」「說」など。Big5 の常用字と `locales/zh-TW` の字）は、Noto Sans TC から
//! 抜き出した `PigmentraUITC-*.ttf`（作り方は `tools/make-ui-font-tc.py`）で補う。BIZ UDPGothic の後ろに置くので、BIZ UDPGothic が持つ字は
//! 今までどおりの字形で出る。漢字の字面は BIZ UDPGothic と同じ所に来るよう、縦の寸法をそろえてある。

use egui::epaint::text::{FontTweak, HintingTarget, SmoothHinting};
use egui::{FontData, FontDefinitions, FontFamily};

use super::theme::BOLD;

/// 普通の太さ。
pub(crate) const REGULAR: &[u8] = include_bytes!("../../assets/fonts/BIZUDPGothic-Regular.ttf");
/// 太字。
pub(crate) const BOLD_FACE: &[u8] = include_bytes!("../../assets/fonts/BIZUDPGothic-Bold.ttf");
/// 普通の太さの、細い字だけの抜粋（命令なし）。
pub(crate) const REGULAR_LINES: &[u8] =
    include_bytes!("../../assets/fonts/BIZUDPGothic-Regular-Lines.ttf");
/// 太字の、細い字だけの抜粋（命令なし）。
pub(crate) const BOLD_LINES: &[u8] =
    include_bytes!("../../assets/fonts/BIZUDPGothic-Bold-Lines.ttf");

/// 繁體中文の補い（普通の太さ）。
pub(crate) const TC_REGULAR: &[u8] = include_bytes!("../../assets/fonts/PigmentraUITC-Regular.ttf");
/// 繁體中文の補い（太字）。
pub(crate) const TC_BOLD: &[u8] = include_bytes!("../../assets/fonts/PigmentraUITC-Bold.ttf");

/// 同梱したフォントの名前（`FontDefinitions::font_data` の鍵）。
pub const REGULAR_NAME: &str = "biz-udpgothic-regular";
pub const BOLD_NAME: &str = "biz-udpgothic-bold";
pub const REGULAR_LINES_NAME: &str = "biz-udpgothic-regular-lines";
pub const BOLD_LINES_NAME: &str = "biz-udpgothic-bold-lines";
pub const TC_REGULAR_NAME: &str = "pigmentra-ui-tc-regular";
pub const TC_BOLD_NAME: &str = "pigmentra-ui-tc-bold";

/// TrueType の命令を持つ BIZ UDPGothic 本体向けの設定。egui は解析的な面積アンチエイリアスで描くため、
/// ClearType 向けの `symmetric_rendering: true` を切ると、小サイズ（10〜12 px）の「8」などの欠けが防げる。
fn biz_tweak() -> FontTweak {
    FontTweak {
        hinting_target: HintingTarget::Smooth(SmoothHinting {
            light: false,
            symmetric_rendering: false,
            preserve_linear_metrics: true,
        }),
        ..Default::default()
    }
}

/// フォントの定義（細い字の抜粋・普通・太字を先頭に置き、egui の既定のフォントを後ろに残す）。
pub fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        REGULAR_NAME.into(),
        FontData::from_static(REGULAR).tweak(biz_tweak()).into(),
    );
    fonts.font_data.insert(
        BOLD_NAME.into(),
        FontData::from_static(BOLD_FACE).tweak(biz_tweak()).into(),
    );
    fonts.font_data.insert(
        REGULAR_LINES_NAME.into(),
        FontData::from_static(REGULAR_LINES).into(),
    );
    fonts.font_data.insert(
        BOLD_LINES_NAME.into(),
        FontData::from_static(BOLD_LINES).into(),
    );
    fonts.font_data.insert(
        TC_REGULAR_NAME.into(),
        FontData::from_static(TC_REGULAR).into(),
    );
    fonts
        .font_data
        .insert(TC_BOLD_NAME.into(), FontData::from_static(TC_BOLD).into());
    // 抜粋が先頭: 同じ字を持つフォントのうち先のものが使われる。繁體中文の補いは本体のすぐ後ろ
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .splice(
            0..0,
            [
                REGULAR_LINES_NAME.to_owned(),
                REGULAR_NAME.to_owned(),
                TC_REGULAR_NAME.to_owned(),
            ],
        );
    // 均等幅は既定のフォント（Hack）のまま、日本語・繁體中文だけ同梱のフォントで補う
    let mono = fonts.families.entry(FontFamily::Monospace).or_default();
    mono.push(REGULAR_NAME.into());
    mono.push(TC_REGULAR_NAME.into());
    // 太字: 太字の抜粋 → 太字 → 繁體中文の太字 → 普通の抜粋 → 普通 → 繁體中文 → 既定（記号の補い）
    let mut bold = vec![
        BOLD_LINES_NAME.to_owned(),
        BOLD_NAME.to_owned(),
        TC_BOLD_NAME.to_owned(),
    ];
    bold.extend(
        fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default(),
    );
    fonts.families.insert(FontFamily::Name(BOLD.into()), bold);
    fonts
}

/// フォントを入れる。
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(definitions());
}
