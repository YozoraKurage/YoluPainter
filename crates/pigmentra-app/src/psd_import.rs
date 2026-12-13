//! PSD の取り込みの確認のウィンドウ（無視・落とす・変わるものを、レイヤーの名前と機能の名前で並べる）と、取り込めない理由の文。
//! 何を取り込み、何を持たないかの判断は `pigmentra_io::psd::import_copy`（ここは文にするだけ）。ウィンドウには名前・状態・短い理由だけを書き、
//! 説明はツールチップに置く。

use pigmentra_io::psd::{ImportAction, ImportDetail, ImportFeature, ImportNote, Unchecked};

use crate::lang::Lang;
use crate::psd::PsdAction;
use crate::state::{Action, AppState};
use crate::windows::{show_list_with, Button, ListSpec, Reply, Row};

/// ウィンドウの名前（`windows::window_rect` で矩形を引く名前）。
pub const CHECK: &str = "psd-import";

/// 取り込みの確かめの待ち（読んだ文書と、その知らせ）。
pub struct ImportCheck {
    pub(crate) doc: Box<pigmentra_core::Document>,
    pub(crate) notes: Vec<ImportNote>,
    pub(crate) file: String,
    pub(crate) target: crate::psd::PsdTarget,
    pub(crate) guard: Option<(u32, u128, u64)>,
}

impl ImportCheck {
    /// 読んだ PSD のファイル名。
    pub fn file(&self) -> &str {
        &self.file
    }
    /// 知らせの並び（落とす・変わる・無視の順）。
    pub fn notes(&self) -> &[ImportNote] {
        &self.notes
    }
}

fn rank(action: ImportAction) -> u8 {
    match action {
        ImportAction::Dropped => 0,
        ImportAction::Changed => 1,
        ImportAction::Ignored => 2,
    }
}

/// ウィンドウに並べる順（落とす・変わる・無視。同じ扱いの中は取り込みの順）。
pub fn sorted(notes: &[ImportNote]) -> Vec<&ImportNote> {
    let mut out: Vec<&ImportNote> = notes.iter().collect();
    out.sort_by_key(|n| rank(n.action));
    out
}

/// 1 行目の状態（扱いごとの件数）。
#[doc(hidden)]
pub fn summary(lang: Lang, notes: &[ImportNote]) -> String {
    let count = |a: ImportAction| notes.iter().filter(|n| n.action == a).count();
    let mut parts = Vec::new();
    for (action, name) in [
        (ImportAction::Dropped, lang.t("psd_import-drop")),
        (ImportAction::Changed, lang.t("psd_import-change")),
        (ImportAction::Ignored, lang.t("psd_import-ignore")),
    ] {
        let n = count(action);
        if n > 0 {
            parts.push(format!("{name} {n}"));
        }
    }
    parts.join(" · ")
}

/// 毎フレーム、取り込みの確認のウィンドウを描き、押された操作を当てる。
pub fn show_check(ctx: &egui::Context, app: &mut AppState) {
    let Some(check) = app.psd.import_check.as_ref() else {
        return;
    };
    let lang = app.lang;
    let notes = sorted(check.notes());
    let rows: Vec<Row> = notes
        .iter()
        .map(|n| Row {
            left: layers_text(lang, n),
            middle: feature_text(lang, n),
            right: action_text(lang, n.action).into(),
            warning: n.action != ImportAction::Ignored,
        })
        .collect();
    let tips: Vec<Option<String>> = notes
        .iter()
        .map(|n| feature_tooltip(lang, n).map(str::to_owned))
        .collect();
    let spec = ListSpec {
        id: CHECK,
        title: lang.t("psd_import-import-psd-check").into(),
        icon: "warning",
        modal: true,
        width: 700.0,
        summary: Some((
            format!("{} · {}", check.file(), summary(lang, check.notes())),
            true,
        )),
        rows,
        buttons: vec![
            Button {
                label: lang.t("psd_import-cancel").into(),
                primary: false,
                tooltip: None,
            },
            Button {
                label: lang.t("psd_import-import").into(),
                primary: true,
                tooltip: Some(lang.t("psd_import-imports-as-listed-the-psd-tip").into()),
            },
        ],
        close_label: lang.t("psd_import-close-window").into(),
    };
    let mut offset = app.ui.psd_import_window_offset;
    let mut scroll = 0.0;
    let reply = show_list_with(ctx, &spec, &tips, &mut offset, &mut scroll);
    app.ui.psd_import_window_offset = offset;
    match reply {
        Some(Reply::Button(1)) => app.apply(Action::Psd(PsdAction::ConfirmImport)),
        Some(_) => app.apply(Action::Psd(PsdAction::CancelImport)),
        None => {}
    }
}

// ───────── 文 ─────────

/// 扱いの名前（右の列）。
pub fn action_text(lang: Lang, action: ImportAction) -> &'static str {
    match action {
        ImportAction::Ignored => lang.t("psd_import-ignored"),
        ImportAction::Dropped => lang.t("psd_import-dropped"),
        ImportAction::Changed => lang.t("psd_import-changed"),
    }
}

/// 当たったレイヤーの名前（初めの 3 枚と残りの数）。文書の機能は空。
#[doc(hidden)]
pub fn layers_text(lang: Lang, note: &ImportNote) -> String {
    const SHOWN: usize = 3;
    if note.layers.is_empty() {
        return String::new();
    }
    let sep = lang.t("psd_import-text");
    let mut text = note
        .layers
        .iter()
        .take(SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join(sep);
    let rest = note.count.saturating_sub(SHOWN.min(note.layers.len()));
    if rest > 0 {
        text += &lang.f("psd_import-and-more", &[("rest", &rest)]);
    }
    text
}

fn keys(note: &ImportNote) -> Vec<String> {
    note.details
        .iter()
        .map(|d| match d {
            ImportDetail::Key(k) => String::from_utf8_lossy(k).to_string(),
        })
        .collect()
}

/// 4 文字のキーを名前にして、同じ名前は 1 つにまとめて並べる（PSD の内部のキーは画面に出さない）。
fn named(lang: Lang, keys: &[String], name: fn(Lang, &str) -> String) -> String {
    let mut names: Vec<String> = Vec::new();
    for key in keys {
        let n = name(lang, key);
        if !names.contains(&n) {
            names.push(n)
        }
    }
    names.join(lang.t("psd_import-text-2"))
}

/// 未対応の調整の名前。落とした調整のキーは全部、機能の名前にする（知らないキーは「その他の調整」）。
fn adjustment_name(lang: Lang, key: &str) -> String {
    use crate::m2::AdjustmentKind as K;
    match key {
        "nvrt" => K::Invert.name(lang).into(),
        "levl" => K::Levels.name(lang).into(),
        "hue2" => K::HueSaturation.name(lang).into(),
        "grdm" => K::GradientMap.name(lang).into(),
        "curv" => K::ToneCurve.name(lang).into(),
        "blnc" => K::ColorBalance.name(lang).into(),
        "brit" | "CgEd" => K::BrightnessContrast.name(lang).into(),
        "thrs" => K::Threshold.name(lang).into(),
        "post" => K::Posterize.name(lang).into(),
        "hue " => lang.t("psd_import-hue-saturation-legacy").into(),
        "selc" => lang.t("psd_import-selective-color").into(),
        "mixr" => lang.t("psd_import-channel-mixer").into(),
        "phfl" => lang.t("psd_import-photo-filter").into(),
        "vibA" => lang.t("psd_import-vibrance").into(),
        "blwh" => lang.t("psd_import-black-and-white").into(),
        "clrL" => lang.t("psd_import-color-lookup").into(),
        "expA" => lang.t("psd_import-exposure").into(),
        _ => lang.t("psd_import-other-adjustments").into(),
    }
}

/// 取り込めなかった合成モードの名前（知らないキーは「その他」）。
fn blend_name(lang: Lang, key: &str) -> String {
    match key {
        "diss" => lang.t("psd_import-dissolve").into(),
        "pass" => lang.t("psd_import-pass-through-non-group").into(),
        _ => lang.t("psd_import-other").into(),
    }
}

/// 機能の名前（真ん中の列。文は名詞句）。
pub fn feature_text(lang: Lang, note: &ImportNote) -> String {
    use ImportFeature as F;
    let keys = keys(note);
    match note.feature {
        F::GlobalMask => lang.t("psd_import-global-mask").into(),
        F::ImageResources => lang.f("psd_import-image-resources", &[("note", &note.count)]),
        F::ColorProfile => lang.t("psd_import-non-srgb-color-profile").into(),
        F::PixelAspect => lang.t("psd_import-pixel-aspect-ratio").into(),
        F::ColorModeData => lang.t("psd_import-color-mode-data").into(),
        F::DocumentTags => lang.f("psd_import-document-tags", &[("note", &note.count)]),
        F::ExtraChannel => lang.t("psd_import-extra-channel-in-the-merged").into(),
        F::LayerInfoTail => lang.t("psd_import-trailing-layer-data").into(),
        F::CompositeDiffers {
            max_diff,
            differing,
            total,
        } => {
            let percent = if total == 0 {
                0.0
            } else {
                differing as f64 * 100.0 / total as f64
            };
            let shown = if percent > 0.0 && percent < 0.1 {
                "<0.1".to_owned()
            } else {
                format!("{percent:.1}")
            };
            lang.f(
                "psd_import-differs-from-the-merged-image",
                &[("shown", &shown), ("max_diff", &max_diff)],
            )
        }
        F::CompositeUnchecked(why) => {
            let why = match why {
                Unchecked::NoComposite => lang.t("psd_import-no-merged-image"),
                Unchecked::Unreadable => lang.t("psd_import-merged-image-unreadable"),
                Unchecked::Budget => lang.t("psd_import-canvas-too-large"),
            };
            lang.f("psd_import-merged-image-not-compared", &[("why", &why)])
        }
        F::LayerIds => lang.t("psd_import-missing-or-duplicate-layer-ids").into(),
        F::LayerName => lang.t("psd_import-layer-name-characters").into(),
        F::LayerNameTruncated => lang.t("psd_import-layer-name-too-long").into(),
        F::LayerEffects => lang.t("psd_import-layer-effects").into(),
        F::BlendIf => lang.t("psd_import-blend-if").into(),
        F::FillOpacity => lang.t("psd_import-fill-opacity").into(),
        F::ClippedBlend => lang.t("psd_import-blend-clipped-layers-as-group").into(),
        F::InteriorBlend => lang.t("psd_import-blend-interior-effects-as-group").into(),
        F::Knockout => lang.t("psd_import-knockout").into(),
        F::TransparencyShapes => lang.t("psd_import-transparency-shapes-layer").into(),
        F::ChannelRestrictions => lang.t("psd_import-channel-restrictions").into(),
        F::SmartObject => lang.t("psd_import-smart-object-source").into(),
        F::TextLayer => lang.t("psd_import-text-data").into(),
        F::VectorMask => lang.t("psd_import-vector-mask").into(),
        F::FillSettings => lang.t("psd_import-fill-settings").into(),
        F::UnsupportedAdjustment => {
            let names = named(lang, &keys, adjustment_name);
            lang.f("psd_import-adjustment-layer", &[("names", &names)])
        }
        F::BlendMode => {
            let names = named(lang, &keys, blend_name);
            lang.f("psd_import-blend-mode", &[("names", &names)])
        }
        F::MaskFlags => lang.t("psd_import-mask-flags").into(),
        F::MaskFeather => lang.t("psd_import-mask-feather").into(),
        F::MaskDefault => lang.t("psd_import-mask-default-value").into(),
        F::MaskWithoutPixels => lang.t("psd_import-mask-without-pixels").into(),
        F::UserAndVectorMask => lang.t("psd_import-user-and-vector-mask").into(),
        F::OutsideCanvas => lang.t("psd_import-pixels-outside-the-canvas").into(),
        F::MaskOutsideCanvas => lang.t("psd_import-mask-outside-the-canvas").into(),
        F::GroupPixels => lang.t("psd_import-group-pixels").into(),
        F::MissingChannels => lang.t("psd_import-missing-rgb-channels").into(),
        F::LayerChannels => lang.t("psd_import-extra-layer-channels").into(),
        F::LayerMetadata => lang.t("psd_import-layer-metadata").into(),
        F::LayerColorLabel => lang.t("psd_import-color-label").into(),
        F::CollapsedGroup => lang.t("psd_import-group-open-state").into(),
        F::LayerLockBits => lang.t("psd_import-lock-bits").into(),
        F::LayerFlags => lang.t("psd_import-layer-flags").into(),
    }
}

/// 機能のツールチップ（説明はここに置く。無視する機能は名前だけ）。
pub fn feature_tooltip(lang: Lang, note: &ImportNote) -> Option<&'static str> {
    use ImportFeature as F;
    Some(match note.feature {
        F::LayerEffects => lang.t("psd_import-layer-effects-drop-shadow-and-tip"),
        F::SmartObject => lang.t("psd_import-the-smart-object-s-source-tip"),
        F::TextLayer => lang.t("psd_import-the-text-data-is-not-tip"),
        F::VectorMask => lang.t("psd_import-vector-masks-are-not-evaluated-tip"),
        F::FillSettings => lang.t("psd_import-gradient-and-pattern-fill-settings-tip"),
        F::UnsupportedAdjustment => lang.t("psd_import-this-adjustment-layer-cannot-be-tip"),
        F::BlendMode => lang.t("psd_import-unsupported-blend-modes-become-normal-tip"),
        F::BlendIf => lang.t("psd_import-blend-if-is-not-evaluated-tip"),
        F::FillOpacity => lang.t("psd_import-fill-opacity-is-multiplied-into-tip"),
        F::ClippedBlend | F::InteriorBlend | F::Knockout | F::ChannelRestrictions => {
            lang.t("psd_import-this-setting-is-not-evaluated-tip")
        }
        F::MaskFlags | F::MaskFeather | F::UserAndVectorMask => {
            lang.t("psd_import-this-mask-setting-is-not-tip")
        }
        F::MaskDefault => lang.t("psd_import-a-mask-default-other-than-tip"),
        F::MaskWithoutPixels => lang.t("psd_import-the-mask-has-a-rectangle-tip"),
        F::OutsideCanvas | F::MaskOutsideCanvas => {
            lang.t("psd_import-pixels-outside-the-canvas-cannot-tip")
        }
        F::LayerIds => lang.t("psd_import-layers-with-a-missing-or-tip"),
        F::ColorProfile => lang.t("psd_import-colors-are-not-converted-pixel-tip"),
        F::PixelAspect => lang.t("psd_import-the-aspect-ratio-is-not-tip"),
        F::CompositeDiffers { .. } => lang.t("psd_import-the-imported-project-s-composite-tip"),
        F::CompositeUnchecked(_) => lang.t("psd_import-the-composite-was-not-compared-tip"),
        F::MissingChannels => lang.t("psd_import-a-layer-without-all-rgb-tip"),
        _ => return None,
    })
}

// ───────── 取り込めない理由 ─────────

pub(crate) fn color_mode_name(lang: Lang, mode: u16) -> String {
    match mode {
        0 => lang.t("psd_import-bitmap").into(),
        1 => lang.t("psd_import-grayscale").into(),
        2 => lang.t("psd_import-indexed-color").into(),
        3 => "RGB".into(),
        4 => "CMYK".into(),
        7 => lang.t("psd_import-multichannel").into(),
        8 => lang.t("psd_import-duotone").into(),
        9 => "Lab".into(),
        n => lang.f("psd_import-color-mode", &[("n", &n)]),
    }
}
