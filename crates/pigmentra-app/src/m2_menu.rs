//! M2 のポップアップ（自前のメニュー）の中身: 調整レイヤーの種類・一覧の空白の右クリック・ブラシの選択肢・チャンネルの種類。
//! 開いている種類は `PopupKind::M2(Popup)`、選ばれた項目は `Action` で返る（閉じてから当てるのは `PigmentraApp`）。

use crate::engine::{
    AntiAlias, Channel, ChannelInfo, ChannelKind, DualBrushMode, HeightEdgeMode, LayerId,
    LayerSetId, MixMode, NormalYDirection, TextureMode,
};
use crate::lang::Lang;
use crate::m2::layersets::{self, LayerSetEdit};
use crate::m2::{
    self, anti_alias_label, channel_format, dual_mode_label, kind_name, new_channel_info,
    texture_mode_label, tip_label, BrushOp, Edit, EffectKind, UiOp,
};
use crate::state::{Action, AppState};
use crate::subtool::SubToolAction;
use crate::ui::menu::Entry;

/// 開いている M2 のポップアップの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Popup {
    /// レイヤーのパネルの調整ボタン。
    NewAdjustment,
    /// レイヤーのパネルの塗りつぶしボタン（単色・グラデーション・画像 ▸・デカール ▸）。
    NewFill,
    /// レイヤーの一覧の空白の右クリック。
    LayerBlank,
    /// ブラシの一覧の行の右クリック（対象は `brushes.ui.context`）。
    BrushContext,
    /// サブツール（バケツ・グラデーションなどのプリセット）の右クリック。
    SubToolContext,
    Effect,
    Tip,
    Texture,
    TextureMode,
    DualTip,
    DualMode,
    /// チャンネルのパネルの足すボタン（種類を選ぶ）。
    NewChannel,
    /// ユーザーチャンネルの種類。
    ChannelKind(Channel),
    ChannelContext(Channel),
    /// ステンシルの画像（読む・読んだ画像・外す）。
    StencilImage,
    StencilMode,
    StencilTiling,
    /// 「フィルターを追加」のボタン（画素かマスクへ、フィルターを足す）。
    AddFilter(pigmentra_core::FilterTarget),
    /// 「ジェネレーターを追加」のボタン（画素かマスクへ、ジェネレーターを足す）。
    AddGenerator(pigmentra_core::FilterTarget),
    /// 選んでいる効果の欄のドロップダウン（合成・軸・向き・置き場・形・アンカーなど）。
    Fx(crate::fx::menu::FxChoice),
    /// 効果の行の右クリック（選んでいる段・アンカーの操作）。
    EffectContext,
    /// 移動・変形の補間。
    Resampling,
    /// Normal の設定の端（Clamp・Wrap）。
    NormalEdges,
    /// Normal の設定のファイルの Y の向き（OpenGL・DirectX）。
    NormalDirection,
    /// 設定のウィンドウの選択肢。
    Pref(crate::prefs::PrefChoice),
    /// 書き出しのウィンドウの形。
    ExportForm,
    /// 塗りつぶしレイヤーのチャンネルの画像（棚の画像の一覧・ファイルから取り込む・外す）。
    FillImage(crate::engine::LayerId, Channel),
    /// 棚の画像の読み方（色空間）。
    ImageSpace(pigmentra_core::ImageId),
    /// 塗りつぶしレイヤーの投影の種類・外側。
    ProjectionMode(crate::engine::LayerId),
    ProjectionWrap(crate::engine::LayerId),
    /// 形のグラデーションの形・階調のプリセット・値のカーブのプリセット。階調と値のカーブのプリセットは、欄では `ramp_rows` のグラデーションセットの
    /// 一覧と値のカーブの欄へ移ったので、今は欄から開かない（項目の出し方と当て方を試験が確かめている）。
    GradientShape(crate::engine::LayerId, Channel),
    RampPresets(crate::engine::LayerId, Channel),
    CurvePresets(crate::engine::LayerId, Channel),
    /// 見た目の設定の欄のドロップダウン（種類・描画モード・選ぶ値・テクスチャのスロット）。
    Look(crate::look::panel::LookChoice),
    /// レイヤーの一覧のマスクのサムネイルの右クリック（そのレイヤーのマスク）。
    MaskContext(crate::engine::LayerId),
    /// パスの一覧の行の右クリック（パスの ID）。
    PathContext(u128),
    /// パスの種類・リボンの画像・リボンの並べ方。
    PathKind,
    PathRibbonImage,
    PathRibbonMode,
    /// パスの筆先。
    PathTip,
    /// パスのプリセット。
    PathPresets,
    /// ツールの列の右クリック（対象は `toolset.ui.context_slot`。空いた所なら None）。
    ToolStripContext,
    /// ブラシのグループのタブの右クリック（対象は `toolset.ui.context_group`）。
    GroupContext,
    /// 「＋」のウィンドウの行の右クリック（対象は `toolset.catalog.context`）。
    CatalogContext,
    /// ポーズの欄のテイク（FBX の中のアニメ）。
    Take,
    /// テキストのフォント（同梱・インストール済み・選んだフォントのファイル・ファイルから選ぶ）。
    TextFont,
    /// ブラシの縁のアンチエイリアス（なし・弱・中・強）。
    AntiAlias,
    /// 色の混ぜの混ぜ方（なし・混ぜる・伸ばす）。
    MixMode,
    /// 筆先の繰り返し方法（6 種）。
    TipRepeat,
    /// 筆先の左右・上下の反転のしかた（4 種）。
    FlipX,
    FlipY,
    /// 色の変化を当てる描画色（3 種）。
    ColorTarget,
    /// 2 つ目の紙の質感の画像と合わせ方。
    DualTexture,
    DualTextureMode,
    /// パスのブラシの縁のアンチエイリアス。
    PathAntiAlias,
    /// レイヤーのパネルの頭のドロップダウン（今のレイヤーセットを選ぶ）。
    LayerSet,
    /// チャンネルの行のドロップダウン（そのチャンネルの出力元のレイヤーセット）。
    LayerSetOutput(Channel),
    /// テクスチャセットのパネルのレイヤーセットの行の右クリック。
    LayerSetContext(crate::engine::LayerSetId),
    /// 手ぶれ補正の速度による調整の補正タイプ（2 種）。
    StabilizerSpeedType,
    /// 色の混ぜの混色モード（標準・知覚的）と輝度の補正（なし〜最高）。
    MixSpace,
    MixCorrection,
    /// はみ出し防止の領域拡縮の方法（3 種）。
    ReferMode,
    /// 3D の塗りのアライメント（カメラ・Tangent | Wrap）。
    ProjectionAlignment,
}

fn tips(
    app: &AppState,
    current: Option<&pigmentra_core::BrushTip>,
    none: &str,
    op: fn(Option<&'static str>) -> BrushOp,
) -> Vec<Entry<Action>> {
    let mut v =
        vec![Entry::item(none, Action::M2Ui(UiOp::Brush(op(None)))).radio(current.is_none())];
    for id in pigmentra_core::brush::BUILTIN_TIPS {
        // 名前だけ同じで中身が違う（取り込んだ）画像は、組み込みとして印を付けない
        let on = current.is_some_and(|t| pigmentra_core::builtin_tip(id).is_some_and(|b| *b == *t));
        v.push(
            Entry::item(
                tip_label(app.lang, id),
                Action::M2Ui(UiOp::Brush(op(Some(id)))),
            )
            .radio(on),
        );
    }
    v
}

/// 紙の質感の画像の一覧: なし・組み込みの質感・取り込んだ模様（組み込みの後ろ）。主の質感も 2 つ目の質感も同じ並び。
fn texture_entries(
    app: &AppState,
    texture: Option<&pigmentra_core::PaperTexture>,
    op: fn(Option<&'static str>) -> BrushOp,
    pattern_op: fn(crate::brushes::BrushKey) -> BrushOp,
) -> Vec<Entry<Action>> {
    let current = texture.map(|t| &*t.image);
    let mut v = tips(app, current, app.lang.t("m2_menu-none"), op);
    let patterns = patterns(app);
    if !patterns.is_empty() {
        v.push(Entry::Separator);
        for (key, name, image) in patterns {
            v.push(
                Entry::item(name, Action::M2Ui(UiOp::Brush(pattern_op(key))))
                    .radio(current.is_some_and(|t| *t == *image)),
            );
        }
    }
    v
}

/// 取り込んだ模様（模様から作ったブラシの質感の画像）: 一覧の並びで、ブラシの名前と質感の画像。
pub fn patterns(
    app: &AppState,
) -> Vec<(
    crate::brushes::BrushKey,
    String,
    std::sync::Arc<pigmentra_core::BrushTip>,
)> {
    app.brushes
        .lib
        .entries()
        .iter()
        .filter(|e| e.import.as_ref().is_some_and(|m| m.pattern))
        .filter_map(|e| {
            let image = e.baseline.texture.as_ref()?.image.clone();
            Some((e.key, e.name.clone(), image))
        })
        .collect()
}

/// Normal の設定の端の名前（Height の微分がキャンバスの外で読むもの）。
pub fn edges_name(lang: Lang, mode: HeightEdgeMode) -> &'static str {
    match mode {
        HeightEdgeMode::Clamp => lang.t("m2_menu-clamp"),
        HeightEdgeMode::Wrap => lang.t("m2_menu-wrap-tiling"),
    }
}

/// 新しいユーザーチャンネルの名前（種類の名前に番号。文書の中で重ならない）。
pub fn new_channel_name(app: &AppState, kind: ChannelKind) -> String {
    let base = kind_name(app.lang, kind);
    (1..)
        .map(|n| format!("{base} {n}"))
        .find(|name| {
            !app.session
                .doc
                .channels()
                .iter()
                .any(|c| m2::channel_name(app.lang, &app.session.doc, *c) == *name)
        })
        .expect("名前は尽きない")
}

/// ユーザーチャンネルの種類のメニュー。項目は種類ごとの形式（その種類で新しく作る情報の色空間）で、印は項目の文字が欄の文字
/// （[`channel_format`]）と同じ項目に付く。ファイルから読んだリニアのカラー（欄は RGB8）はノーマルの項目に、sRGB のノーマル（欄は sRGB8）は
/// カラーの項目に印が付く。sRGB のスカラー（欄は sL8）は同じ文字の項目が無く、印は付かない。印の付いた項目は今の形式なので、押しても
/// 何もしない（今と同じ情報への `SetChannel` は何も変えず、Undo の段も作らない）。ほかの項目は、その種類で新しく作る情報への 1 回の `SetChannel`。
#[doc(hidden)]
pub fn channel_kind_entries(
    channel: Channel,
    info: &ChannelInfo,
    free: bool,
) -> Vec<Entry<Action>> {
    let shown = channel_format(info);
    [ChannelKind::Color, ChannelKind::Scalar, ChannelKind::Normal]
        .into_iter()
        .map(|kind| {
            let next = new_channel_info(info.name.clone(), kind);
            let label = channel_format(&next);
            let marked = label == shown;
            let target = if marked { info.clone() } else { next };
            Entry::item(
                label,
                Action::M2(Edit::SetChannel {
                    channel,
                    info: target,
                }),
            )
            .radio(marked)
            .enabled(free)
        })
        .collect()
}

/// 選びの並び（値と名前）を、今の値に印を付けた項目にする。
fn choices<T: Copy + PartialEq>(
    options: impl IntoIterator<Item = (T, &'static str)>,
    current: Option<T>,
    action: impl Fn(T) -> Action,
) -> Vec<Entry<Action>> {
    options
        .into_iter()
        .map(|(value, name)| Entry::item(name, action(value)).radio(current == Some(value)))
        .collect()
}

/// ブラシの選びの並び。
fn brush_choices<T: Copy + PartialEq>(
    options: impl IntoIterator<Item = (T, &'static str)>,
    current: Option<T>,
    op: impl Fn(T) -> BrushOp,
) -> Vec<Entry<Action>> {
    choices(options, current, |value| {
        Action::M2Ui(UiOp::Brush(op(value)))
    })
}

/// 色の混ぜ（混ぜ方・混色モード・輝度の補正）とはみ出し防止の領域拡縮の方法の選び。
fn mix_choice_entries(app: &AppState, popup: Popup) -> Vec<Entry<Action>> {
    let lang = app.lang;
    match popup {
        Popup::MixMode => brush_choices(
            [
                (MixMode::Off, lang.t("m2_menu-none")),
                (MixMode::Mix, lang.t("panels-mix")),
                (MixMode::Layer, lang.t("panels-mix-layer")),
                (MixMode::Smear, lang.t("panels-smear")),
            ],
            Some(app.m2.brush.mix.mode),
            BrushOp::MixMode,
        ),
        Popup::MixSpace => brush_choices(
            m2::mix_spaces(lang),
            Some(app.m2.brush.mix.space),
            BrushOp::MixSpace,
        ),
        Popup::MixCorrection => brush_choices(
            m2::mix_corrections(lang),
            Some(app.m2.brush.mix.correction),
            BrushOp::MixCorrection,
        ),
        Popup::ReferMode => brush_choices(
            m2::expand_modes(lang),
            Some(app.m2.brush.reference_lines.mode),
            BrushOp::ReferMode,
        ),
        _ => Vec::new(),
    }
}

/// サブツールの行の右クリックのメニュー（名前の変更・複製・設定の登録・元に戻す・削除）。
fn sub_tool_context_entries(app: &AppState) -> Vec<Entry<Action>> {
    let lang = app.lang;
    let free = !app.is_stroking();
    let Some((tool, key)) = app.subtools.ui.context else {
        return Vec::new();
    };
    let user = key.is_user();
    let modified = app.subtool_is_modified(tool, key);
    vec![
        Entry::item(
            lang.t("m2_menu-rename"),
            Action::SubTool(SubToolAction::StartRename(tool, key)),
        )
        .enabled(free && user),
        Entry::item(
            lang.t("m2_menu-duplicate"),
            Action::SubTool(SubToolAction::Duplicate(tool, key)),
        )
        .enabled(free),
        Entry::item(
            lang.t("m2_menu-register-these-settings"),
            Action::SubTool(SubToolAction::Register(tool, key)),
        )
        .enabled(free && user && modified),
        Entry::item(
            lang.t("m2_menu-revert"),
            Action::SubTool(SubToolAction::Revert(tool, key)),
        )
        .enabled(free && modified),
        Entry::Separator,
        Entry::item(
            lang.t("m2_menu-delete"),
            Action::SubTool(SubToolAction::Delete(tool, key)),
        )
        .enabled(free && user),
    ]
}

/// 項目の並び。
pub fn entries(app: &AppState, popup: Popup) -> Vec<Entry<Action>> {
    let lang = app.lang;
    let free = !app.is_stroking();
    match popup {
        Popup::Resampling => choices(
            [
                pigmentra_core::Resampling::Bilinear,
                pigmentra_core::Resampling::Nearest,
            ]
            .map(|mode| (mode, crate::transform::resampling_name(lang, mode))),
            Some(app.transform.resampling),
            |mode| Action::M2Ui(UiOp::Resampling(mode)),
        ),
        Popup::Pref(choice) => crate::prefs::entries(app, choice),
        Popup::ExportForm => crate::export::window::form_entries(app),
        Popup::Look(choice) => crate::look::panel::entries(app, choice),
        Popup::Take => crate::panels::pose::take_entries(app),
        Popup::TextFont => crate::textlayer::props::font_entries(app),
        Popup::NormalEdges => {
            let current = app.session.doc.normal_settings();
            [HeightEdgeMode::Clamp, HeightEdgeMode::Wrap]
                .into_iter()
                .map(|mode| {
                    Entry::item(
                        edges_name(lang, mode),
                        Action::M2(Edit::NormalSettings {
                            settings: current.with_edges(mode),
                            coalesce: false,
                        }),
                    )
                    .radio(current.edges() == mode)
                    .enabled(free)
                })
                .collect()
        }
        Popup::NormalDirection => {
            let current = app.session.doc.normal_settings();
            [NormalYDirection::OpenGL, NormalYDirection::DirectX]
                .into_iter()
                .map(|direction| {
                    Entry::item(
                        m2::direction_name(direction),
                        Action::M2(Edit::NormalSettings {
                            settings: current.with_file_direction(direction),
                            coalesce: false,
                        }),
                    )
                    .radio(current.file_direction() == direction)
                    .enabled(free)
                })
                .collect()
        }
        Popup::NewAdjustment => crate::layermenu::adjustment_entries(app),
        Popup::NewFill => crate::layermenu::fill_entries(app),
        // 選んだレイヤーが無いときのメニューバーの「レイヤー」と同じ並び
        Popup::LayerBlank => crate::shell::layer_menu(app, None),
        Popup::BrushContext => crate::toolset::ui::brush_menu(app),
        Popup::ToolStripContext => crate::toolset::ui::strip_menu(app),
        Popup::GroupContext => crate::toolset::ui::group_menu(app),
        Popup::CatalogContext => crate::panels::brush_catalog::context_menu(app),
        Popup::SubToolContext => sub_tool_context_entries(app),
        Popup::Effect => brush_choices(
            EffectKind::ALL.map(|k| (k, k.name(lang))),
            Some(EffectKind::of(&app.m2.brush.effect)),
            BrushOp::Effect,
        ),
        Popup::Tip => tips(
            app,
            app.m2.brush.tip.image.as_deref(),
            lang.t("m2_menu-round-hardness"),
            BrushOp::Tip,
        ),
        Popup::Texture => texture_entries(
            app,
            app.m2.brush.texture.as_ref(),
            BrushOp::Texture,
            BrushOp::PatternTexture,
        ),
        Popup::DualTexture => texture_entries(
            app,
            app.m2.brush.dual.as_ref().and_then(|d| d.texture.as_ref()),
            BrushOp::DualTexture,
            BrushOp::DualPatternTexture,
        ),
        Popup::DualTip => tips(
            app,
            app.m2.brush.dual.as_ref().and_then(|d| d.tip.as_deref()),
            lang.t("m2_menu-round-hardness"),
            BrushOp::DualTip,
        ),
        Popup::TextureMode => brush_choices(
            TextureMode::ALL.map(|m| (m, texture_mode_label(lang, m))),
            app.m2.brush.texture.as_ref().map(|t| t.mode),
            BrushOp::TextureMode,
        ),
        Popup::DualTextureMode => brush_choices(
            TextureMode::ALL.map(|m| (m, texture_mode_label(lang, m))),
            app.m2
                .brush
                .dual
                .as_ref()
                .and_then(|d| d.texture.as_ref())
                .map(|t| t.mode),
            BrushOp::DualTextureMode,
        ),
        Popup::AntiAlias => brush_choices(
            AntiAlias::ALL.map(|a| (a, anti_alias_label(lang, a))),
            Some(app.brush.anti_alias),
            BrushOp::AntiAlias,
        ),
        Popup::MixMode | Popup::MixSpace | Popup::MixCorrection | Popup::ReferMode => {
            mix_choice_entries(app, popup)
        }
        Popup::TipRepeat => brush_choices(
            m2::tip_repeats(lang),
            Some(app.m2.brush.tip.selection),
            BrushOp::TipRepeat,
        ),
        Popup::FlipX => brush_choices(
            m2::flip_rules(lang),
            Some(app.m2.brush.tip.flip_x),
            BrushOp::FlipX,
        ),
        Popup::FlipY => brush_choices(
            m2::flip_rules(lang),
            Some(app.m2.brush.tip.flip_y),
            BrushOp::FlipY,
        ),
        Popup::ColorTarget => brush_choices(
            m2::color_targets(lang),
            Some(app.m2.brush.color.target),
            BrushOp::ColorTarget,
        ),
        Popup::StabilizerSpeedType | Popup::ProjectionAlignment => setting_entries(app, popup),
        Popup::DualMode => brush_choices(
            DualBrushMode::ALL.map(|m| (m, dual_mode_label(lang, m))),
            app.m2.brush.dual.as_ref().map(|d| d.mode),
            BrushOp::DualMode,
        ),
        Popup::NewChannel => [ChannelKind::Color, ChannelKind::Scalar, ChannelKind::Normal]
            .iter()
            .map(|k| {
                let info = new_channel_info(new_channel_name(app, *k), *k);
                Entry::item(channel_format(&info), Action::M2(Edit::AddChannel(info))).enabled(free)
            })
            .collect(),
        Popup::ChannelKind(channel) => match app.session.doc.channel_info(channel) {
            Some(info) => channel_kind_entries(channel, info, free),
            None => Vec::new(),
        },
        Popup::FillImage(..)
        | Popup::ImageSpace(_)
        | Popup::ProjectionMode(_)
        | Popup::ProjectionWrap(_)
        | Popup::GradientShape(..)
        | Popup::RampPresets(..)
        | Popup::CurvePresets(..) => crate::panels::fill_props::entries(app, popup),
        Popup::AddFilter(target) => crate::fx::menu::add_filter_entries(app, target),
        Popup::AddGenerator(target) => crate::fx::menu::add_generator_entries(app, target),
        Popup::MaskContext(layer) => crate::fx::menu::mask_entries(app, layer),
        Popup::Fx(choice) => crate::fx::menu::choice_entries(app, choice),
        Popup::EffectContext => crate::fx::menu::context_entries(app),
        Popup::StencilImage => crate::panels::stencil_props::image_entries(app),
        Popup::StencilMode => crate::panels::stencil_props::mode_entries(app),
        Popup::StencilTiling => crate::panels::stencil_props::tiling_entries(app),
        Popup::PathContext(id) => crate::panels::path_props::context_entries(app, id),
        Popup::PathKind => crate::panels::path_props::kind_entries(app),
        Popup::PathRibbonImage => crate::panels::path_props::ribbon_image_entries(app),
        Popup::PathRibbonMode => crate::panels::path_props::ribbon_mode_entries(app),
        Popup::PathTip => crate::panels::path_props::tip_entries(app),
        Popup::PathPresets => crate::panels::path_props::preset_entries(app),
        Popup::PathAntiAlias => crate::panels::path_props::anti_alias_entries(app),
        Popup::LayerSet => layer_set_pick_entries(app, free),
        Popup::LayerSetOutput(channel) => layer_set_output_entries(app, channel),
        Popup::LayerSetContext(set) => layer_set_context_entries(app, set),
        Popup::ChannelContext(channel) => channel_context_entries(app, channel, free),
    }
}

/// 手ぶれ補正の補正タイプと 3D の塗りのアライメントの選び肢（`entries` の続き）。
fn setting_entries(app: &AppState, popup: Popup) -> Vec<Entry<Action>> {
    let lang = app.lang;
    match popup {
        Popup::ProjectionAlignment => brush_choices(
            pigmentra_core::geometry::SurfaceAlignment::ALL
                .map(|a| (a, m2::alignment_label(lang, a))),
            Some(app.view3d.projection.alignment),
            BrushOp::ProjectionAlignment,
        ),
        _ => brush_choices(
            m2::stabilizer_speed_types(lang),
            Some(m2::stabilizer_speed_type(&app.m2.brush.assist)),
            BrushOp::StabilizerSpeedType,
        ),
    }
}

/// チャンネルの行の右クリック: 描く・キャンバスに見せる・名前の変更・削除（標準のチャンネルは名前の変更と削除ができない）。
fn channel_context_entries(app: &AppState, channel: Channel, free: bool) -> Vec<Entry<Action>> {
    let lang = app.lang;
    let user = !channel.is_standard();
    vec![
        Entry::item(
            lang.t("m2_menu-paint-this-channel"),
            Action::M2Ui(UiOp::PaintChannel(channel)),
        )
        .radio(app.m2.paint_channel == channel)
        .enabled(free),
        Entry::item(
            lang.t("m2_menu-show-in-canvas"),
            Action::M2Ui(UiOp::DisplayChannel(channel)),
        )
        .radio(app.m2.display_channel == channel),
        Entry::Separator,
        Entry::item(
            lang.t("m2_menu-rename"),
            Action::M2Ui(UiOp::RenameChannel(channel)),
        )
        .enabled(free && user),
        Entry::item(
            lang.t("m2_menu-delete-channel"),
            Action::M2(Edit::RemoveChannel(channel)),
        )
        .enabled(free && user),
    ]
}

// ───────── レイヤーセットのメニュー ─────────

fn layer_set_edit(e: LayerSetEdit) -> Action {
    Action::M2(Edit::LayerSets(e))
}

/// レイヤーのパネルの頭のドロップダウン: レイヤーセットを選ぶ（今のレイヤーセットに印）。
fn layer_set_pick_entries(app: &AppState, free: bool) -> Vec<Entry<Action>> {
    let doc = &app.session.doc;
    let current = app.layer_set();
    (0..doc.layer_sets().len())
        .map(|i| {
            let id = doc.layer_sets()[i].id;
            Entry::item(
                layersets::display_name(app.lang, doc, i),
                Action::M2Ui(UiOp::SelectLayerSet(id)),
            )
            .radio(id == current)
            .enabled(free)
        })
        .collect()
}

/// チャンネルの行のドロップダウン: そのチャンネルの出力元のレイヤーセット（区切りの後に「なし」）。
fn layer_set_output_entries(app: &AppState, channel: Channel) -> Vec<Entry<Action>> {
    let doc = &app.session.doc;
    let current = doc.channel_output(channel).ok().flatten();
    let free = app.can_edit();
    let mut entries: Vec<Entry<Action>> = (0..doc.layer_sets().len())
        .map(|i| {
            let id = doc.layer_sets()[i].id;
            Entry::item(
                layersets::display_name(app.lang, doc, i),
                layer_set_edit(LayerSetEdit::Output {
                    channel,
                    set: Some(id),
                }),
            )
            .radio(current == Some(id))
            .enabled(free)
        })
        .collect();
    entries.push(Entry::Separator);
    entries.push(
        Entry::item(
            app.lang.t("m2_menu-none"),
            layer_set_edit(LayerSetEdit::Output { channel, set: None }),
        )
        .radio(current.is_none())
        .enabled(free),
    );
    entries
}

/// テクスチャセットのパネルのレイヤーセットの行の右クリック: 新しいレイヤーセット・複製・名前の変更・削除（最後の 1 つは消せない）。
fn layer_set_context_entries(app: &AppState, set: LayerSetId) -> Vec<Entry<Action>> {
    let lang = app.lang;
    let free = app.can_edit();
    let several = app.session.doc.layer_sets().len() > 1;
    vec![
        Entry::item(
            lang.t("layersets-new-layer-set"),
            layer_set_edit(LayerSetEdit::New),
        )
        .enabled(free && app.session.doc.layer_sets().len() < pigmentra_core::MAX_LAYER_SETS),
        Entry::item(
            lang.t("m2_menu-duplicate"),
            layer_set_edit(LayerSetEdit::Duplicate(set)),
        )
        .enabled(free && app.session.doc.layer_sets().len() < pigmentra_core::MAX_LAYER_SETS),
        Entry::item(
            lang.t("m2_menu-rename"),
            Action::M2Ui(UiOp::RenameLayerSet(set)),
        )
        .enabled(free),
        Entry::Separator,
        Entry::item(
            lang.t("m2_menu-delete"),
            layer_set_edit(LayerSetEdit::Remove(set)),
        )
        .enabled(free && several),
    ]
}

/// レイヤーの右クリックの「レイヤーセットへ移す ▸」（レイヤーセットが 2 つ以上あるときだけ。移し先は、今のレイヤーのレイヤーセット以外）。
pub fn layer_set_move_submenu(app: &AppState, ids: Vec<LayerId>) -> Option<Entry<Action>> {
    let doc = &app.session.doc;
    if doc.layer_sets().len() < 2 {
        return None;
    }
    let from = ids
        .first()
        .and_then(|id| doc.layer(*id))
        .map(|l| l.layer_set());
    let free = app.can_edit();
    let entries: Vec<Entry<Action>> = (0..doc.layer_sets().len())
        .filter(|&i| Some(doc.layer_sets()[i].id) != from)
        .map(|i| {
            Entry::item(
                layersets::display_name(app.lang, doc, i),
                layer_set_edit(LayerSetEdit::MoveLayers {
                    ids: ids.clone(),
                    set: doc.layer_sets()[i].id,
                }),
            )
            .enabled(free)
        })
        .collect();
    Some(Entry::submenu(app.lang.t("layersets-move-to-layer-set"), entries).enabled(free))
}
