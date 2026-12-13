//! core の型と io の分類から、画面用の短い理由を作る。
use super::Lang;
use crate::stencil::StencilError;
use crate::view3d::model::ViewError;
use pigmentra_core::generator::{self, anchor};
use pigmentra_core::geometry::GeometryError;
use pigmentra_core::skin::RigError;
use pigmentra_core::{
    CoreError, FallbackEffect, InactiveEffect, InactiveReason, InactiveTarget, Reason,
};
use pigmentra_model::ModelError;

use crate::library::{REFUSAL_PNG, REFUSAL_PNG_SIZE, REFUSAL_UNSUPPORTED};
use crate::shelf::Block;
use crate::update::Failure as UpdateFailure;
use crate::view3d::pose::hide::store::StoreError as HideStoreError;
use crate::view3d::pose::presets::store::StoreError as PoseStoreError;
use pigmentra_core::paths::{self, RebindError};
use pigmentra_io::brushes::BrushImportError;
use pigmentra_io::library as files;
use pigmentra_io::psd::CopyRefusal;
use pigmentra_io::shelf::{REFUSAL_ARCHIVE_BUDGET, REFUSAL_MEMORY_BUDGET, REFUSAL_RESOURCE_COUNT};
use pigmentra_io::smart::{
    REFUSAL_GENERATORS, REFUSAL_IMAGES, REFUSAL_NEW_FILTERS, REFUSAL_PATH_LISTS,
    REFUSAL_POINT_GRADIENTS, REFUSAL_RUST_ADJUSTMENTS, REFUSAL_RUST_GENERATORS,
    REFUSAL_USER_CHANNELS,
};

/// 効いているロックの名前（「すべて」が付いていればそれだけ。複数なら「、」でつなぐ）。名前の表は `layerops::lock_name` の 1 つだけで、
/// レイヤーの欄の錠の印・プロパティ・ロックの付け外しの状態の文と、断りの文が同じ言い方になる。
fn lock_list(lang: Lang, lock: pigmentra_core::LayerLocks) -> String {
    use pigmentra_core::LayerLocks as L;
    if lock.contains(L::ALL) {
        return crate::layerops::lock_name(lang, L::ALL).into();
    }
    crate::layerops::lock_names(lang, lock).join(lang.t("lang-text"))
}

impl Lang {
    /// 設定の予算で断った理由のうち、どの予算かを言う文（pigmentra-io の理由の文で見分ける。数は出さない）。日本語は pigmentra-io の文、
    /// 英語は短い文。どの予算か分からなければ None。
    pub(crate) fn budget_reason(self, text: &str) -> Option<String> {
        let key = if text.contains(pigmentra_io::OVER_LAYER_PIXELS_DOCUMENT) {
            self.f("lang-a-project-exceeds-the-layer", &[("text", &text)])
        } else if text.contains(pigmentra_io::OVER_LAYER_PIXELS_TOTAL) {
            self.f("lang-the-whole-exceeds-the-layer", &[("text", &text)])
        } else if text.contains("グループの入れ子の上限") {
            self.f("lang-groups-are-nested-too-deeply-2", &[("text", &text)])
        } else if text.contains("キャンバスの辺の上限") {
            self.f("lang-the-canvas-edge-exceeds-the", &[("text", &text)])
        } else if text.contains("レイヤーの数の上限") {
            self.f("lang-too-many-layers-limit-2048", &[("text", &text)])
        } else {
            return None;
        };
        Some(key)
    }

    pub fn core_error(self, error: &CoreError) -> String {
        crate::crash::problem(self.core_error_text(error))
    }
    /// core の誤りの文。同じ誤りはどの操作でも同じ文にする（前は、塗るツール・棚・覚えた選択範囲がそれぞれ別の文を持っていた）。
    /// 下の個別の文の無い誤りは、日本語は core の文、英語は種類ごとの短い文。
    fn core_error_text(self, error: &CoreError) -> String {
        match error {
            CoreError::LayerLocked {
                layer,
                holder,
                lock,
            } => {
                let locks = self.quote(&lock_list(self, *lock));
                match (self, layer == holder) {
                    (Lang::Ja, true) => format!("レイヤーの{locks}がロックされています"),
                    (Lang::Ja, false) => format!("親グループの{locks}がロックされています"),
                    (Lang::En, true) => format!("The layer has {locks} locked"),
                    (Lang::En, false) => format!("A parent group has {locks} locked"),
                    (Lang::ZhTw, true) => format!("圖層的{locks}已鎖定"),
                    (Lang::ZhTw, false) => format!("上層群組的{locks}已鎖定"),
                }
            }
            CoreError::Cancelled => self.t("lang-cancelled").into(),
            CoreError::StrokeActive => super::refusals::during_stroke(self).into(),
            CoreError::NoActiveStroke => self.t("lang-stroke-already-ended").into(),
            CoreError::LayerNotFound | CoreError::InvalidArgument(Reason::NoLayersToSave) => {
                self.t("lang-layer-not-found").into()
            }
            CoreError::ChannelNotFound => self.t("lang-channel-not-found").into(),
            // 予算は設定のウィンドウの名前（レイヤーのメモリ・1 回の操作）で言う
            CoreError::SourceBudgetExceeded => self.t("lang-over-the-layer-memory-budget").into(),
            CoreError::StrokeBudgetExceeded => self.t("lang-over-the-memory-budget-of").into(),
            CoreError::WorkingBudgetExceeded => {
                self.t("lang-working-memory-budget-exceeded").into()
            }
            CoreError::Unsupported(Reason::UserChannelMappingDoesNotMatch) => {
                self.t("lang-channels-do-not-match").into()
            }
            CoreError::InvalidArgument(Reason::TooManyLayers) => {
                self.t("lang-too-many-layers").into()
            }
            CoreError::InvalidArgument(Reason::NoMaskToSave) => self.t("lang-no-mask").into(),
            CoreError::InvalidArgument(Reason::SmartMaterialName) => {
                self.t("lang-name-not-allowed").into()
            }
            CoreError::InvalidArgument(Reason::TargetNotGroup) => {
                self.t("lang-target-is-not-a-group").into()
            }
            CoreError::InvalidArgument(Reason::SelectionNameTooLong) => self.f(
                "lang-the-name-is-too-long",
                &[(
                    "max_saved_name_chars",
                    &pigmentra_core::MAX_SAVED_NAME_CHARS,
                )],
            ),
            CoreError::InvalidArgument(Reason::SavedSelectionNameExists) => {
                self.t("lang-a-saved-selection-with-that").into()
            }
            // core の文（「できない: 〜」のようにコロンでつないだ形）は、何が（なぜ）の 1 つの文に組み直す
            CoreError::MergeRefused(reason) => {
                self.with_reason(self.t("lang-cannot-merge"), self.merge_refusal(*reason))
            }
            CoreError::MergeAppearance(report) => self.with_reason(
                self.t("lang-merge-changes-the-appearance-beyond"),
                report.max_visible_difference.to_string(),
            ),
            CoreError::InactiveEffect { reason, .. } => self.with_reason(
                self.t("lang-cannot-bake-an-inactive-effect"),
                self.inactive_reason(reason),
            ),
            CoreError::InvalidArgument(what) => {
                self.with_reason(self.t("lang-invalid-value"), self.reason(*what))
            }
            CoreError::Unsupported(what) => self.with_reason(self.reason(*what), ""),
            _ if self == Self::Ja => error.to_string(),
            CoreError::Clipboard(reason) => clipboard_refusal(*reason).into(),
            CoreError::BatchActive => "Not allowed inside a batch of edits".into(),
            CoreError::TileUnreadable => "Cannot read a tile back from the disk cache".into(),
        }
    }

    /// .pgt・ファイルの失敗の文。日本語は診断（どの項目か）をそのまま出し、英語は種類ごとの短い文にする
    /// （診断の本文は日本語なので、英語のウィンドウには出さない）。OS のエラーは番号を添える。
    pub fn io_error(self, error: &pigmentra_io::Error) -> String {
        crate::crash::problem(self.io_error_text(error))
    }
    fn io_error_text(self, error: &pigmentra_io::Error) -> String {
        use pigmentra_io::{Error, Unwritable};
        match error {
            Error::Core(e) => self.core_error(e),
            Error::Io(e) => self.file_error(e),
            // 日本語は pigmentra-io が作った診断をそのまま出し（.ftl は `{ $text }`）、英語は種類ごとの短い文（.ftl は
            // `{ $text -> *[other] 英語の文 }`。`text` は日英で引数の組を揃えるための印で、英語の文には出ない）
            Error::Json(e) => self.f("lang-invalid-json", &[("e", e)]),
            Error::InvalidData(text) => self.f(
                "lang-invalid-or-unsupported-project-data",
                &[("text", text)],
            ),
            // 設定の予算で断ったものは、どの予算かを英語でも言う（pigmentra-io の理由の文で見分ける）
            Error::Budget(text) => self
                .budget_reason(text)
                .unwrap_or_else(|| self.f("lang-size-count-or-memory-limit", &[("text", text)])),
            Error::Unwritable(what) => match what {
                Unwritable::GeneratorRampMixing => self.f(
                    "lang-color-mixing-in-a-fill",
                    &[("text", &what.to_string())],
                ),
            },
            // 保存の衝突のうち、保存先が外で変わったのではない理由（pigmentra-io の store.rs）は言い分ける。
            // 別の保存がロックを持っているのは待ち、前の版の置き場とロックの場所の不具合は保存先の周りの事情
            Error::SaveConflict(text) if text.contains("進行中") => {
                self.f("lang-another-save-is-in-progress", &[("text", text)])
            }
            Error::SaveConflict(text)
                if text.contains("バックアップ先がフォルダーではありません") =>
            {
                self.f("lang-backup-location-is-not-a", &[("text", text)])
            }
            Error::SaveConflict(text) if text.contains("バックアップ先がシンボリックリンク") => {
                self.f("lang-backup-location-is-a-link", &[("text", text)])
            }
            Error::SaveConflict(text) if text.contains("ロックのファイル") => {
                self.f("lang-save-lock-file-is-a", &[("text", text)])
            }
            // 保存先の名前（.pgt で終わらない）と、保存の直前に外から作られた新規の保存先
            Error::SaveConflict(text) if text.contains(".pgt で終わっていません") => {
                self.f("lang-the-file-name-must-end", &[("text", text)])
            }
            Error::SaveConflict(text) if text.contains("外部で作られました") => {
                self.f("lang-a-file-appeared-at-the", &[("text", text)])
            }
            // 保存先が、開いたあとで外で消された・動かされた（変わったのとは言い分ける）
            Error::SaveConflict(text) if text.contains("外部で消されています") => {
                self.f("lang-the-save-target-was-deleted", &[("text", text)])
            }
            // 開いた .pgt の古い版の写し（置換の規則が POSIX でないファイルシステムで、保存が置き換えるために手放した）
            Error::SaveConflict(text) if text.contains(pigmentra_io::SOURCE_RELEASED) => {
                self.f("lang-the-opened-pgt-was-replaced", &[("text", text)])
            }
            Error::SaveConflict(text) => {
                self.f("lang-save-target-or-backup-changed", &[("text", text)])
            }
            Error::UnsupportedFormat {
                format,
                app,
                version,
            } => self.f(
                "lang-the-pgt-format-is-not",
                &[
                    ("value", &format),
                    ("app", &app),
                    ("version", &version),
                    ("max_format", &pigmentra_io::MAX_FORMAT),
                ],
            ),
        }
    }

    /// 読み書きの失敗の文。種類で言い分け、OS のエラー番号（共有違反・空き不足などの手掛かり）を添える。
    pub fn file_error(self, error: &std::io::Error) -> String {
        crate::crash::problem(self.file_error_text(error))
    }
    fn file_error_text(self, error: &std::io::Error) -> String {
        use std::io::ErrorKind::*;
        let reason = match error.kind() {
            NotFound => self.t("lang-file-or-folder-not-found"),
            PermissionDenied => self.t("lang-access-denied"),
            AlreadyExists => self.t("lang-file-already-exists"),
            InvalidData => self.t("lang-invalid-file-data"),
            StorageFull => self.t("lang-disk-full"),
            QuotaExceeded => self.t("lang-disk-quota-exceeded"),
            ReadOnlyFilesystem => self.t("lang-read-only-location"),
            ResourceBusy => self.t("lang-file-in-use"),
            FileTooLarge => self.t("lang-file-too-large"),
            _ => self.t("lang-file-i-o-failed"),
        };
        match error.raw_os_error() {
            Some(code) => self.f("lang-os-error", &[("reason", &reason), ("code", &code)]),
            None => reason.into(),
        }
    }

    /// メッシュマップの誤りの文（英語は理由の種類から引く。スレッドの束の失敗は OS・rayon の文）。
    pub fn mesh_map_error(self, error: &pigmentra_core::mesh_maps::MeshMapError) -> String {
        use pigmentra_core::mesh_maps::MeshMapError;
        crate::crash::problem(match error {
            MeshMapError::Refused(why) => self.reason(*why).into(),
            // スレッドの束の失敗は OS・rayon の文（英語ならそのまま）
            MeshMapError::Threads(why) if self == Lang::Ja || why.is_ascii() => why.clone(),
            MeshMapError::Threads(why) => {
                self.f("lang-unsupported-value-or-operation", &[("text", why)])
            }
        })
    }

    /// 別のスレッドを起こせなかった理由（OS の英語の文をそのまま出さず、種類で言い分けて、OS のエラー番号を添える）。
    /// 何ができなかったかは呼ぶ側が `with_reason` の「何が」で言う。
    pub fn thread_error(self, error: &std::io::Error) -> String {
        use std::io::ErrorKind::*;
        let reason = match error.kind() {
            WouldBlock | OutOfMemory => self.t("lang-not-enough-system-resources"),
            _ => self.t("lang-the-system-refused-to-start"),
        };
        crate::crash::problem(match error.raw_os_error() {
            Some(code) => self.f("lang-os-error", &[("reason", &reason), ("code", &code)]),
            None => reason.into(),
        })
    }

    /// ステンシルの画像を読めない理由（core の断り・ファイルの失敗は他のウィンドウと同じ文を通す）。
    pub fn stencil_error(self, error: &StencilError) -> String {
        crate::crash::problem(self.stencil_error_text(error))
    }
    fn stencil_error_text(self, error: &StencilError) -> String {
        match error {
            StencilError::Core(e) => self.core_error(e),
            StencilError::File(e) => self.file_error(e),
            StencilError::NotPng => self.t("lang-not-a-readable-png").into(),
            StencilError::TooLarge {
                width,
                height,
                side,
            } => self.f(
                "lang-image-too-large-maximum-side",
                &[("width", &width), ("height", &height), ("side", &side)],
            ),
            StencilError::Limits => self.t("lang-image-too-large-memory-limit").into(),
        }
    }

    /// 開いたときの知らせの短い文（日本語は診断をそのまま、英語は種類ごとに）。
    pub fn project_note(self, note: &pigmentra_io::Note) -> String {
        use pigmentra_io::Note;
        if self == Self::Ja {
            return note.to_string();
        }
        match note {
            Note::ViewSlotUnreadable(_) => "Unreadable material slot in view.json; using 0".into(),
            Note::Migrated { format } => {
                format!("Migrated format {format} to the format 7 layout in memory")
            }
            Note::MaterialRefsMigrated { format } => {
                format!("Migrated format {format} material references to format 7 in memory")
            }
            Note::UnknownEntryKept(name) => format!("Unsupported entry kept as is: {name}"),
            Note::SetNotConvertible { set, issue } => {
                format!(
                    "Texture set “{set}” cannot be converted: {}",
                    issue_key(issue)
                )
            }
            Note::SmartResourceKept(name) => {
                format!("Smart resource “{name}” kept as a file (no preview expansion)")
            }
            Note::BrushKept => {
                "Brush settings and images kept as is (not validated or executed)".into()
            }
        }
    }

    /// 効果が入力のまま通している理由（日本語は core の文、英語は種類ごとの短い文。core が理由の文だけを持つ設定の不備は一般の文）。
    pub fn inactive_reason(self, reason: &InactiveReason) -> String {
        use generator::Inactive as I;
        if self == Self::Ja {
            return reason.to_string();
        }
        match reason {
            InactiveReason::Generator(I::MissingMap(k)) => format!("No {k:?} map"),
            InactiveReason::Generator(I::StaleMap(k)) => {
                format!("The {k:?} map was baked with other settings")
            }
            InactiveReason::Generator(I::UnverifiedMap(k)) => {
                format!("The {k:?} map cannot be verified")
            }
            InactiveReason::Generator(I::MapSize(k)) => {
                format!("The {k:?} map size differs from the texture set")
            }
            InactiveReason::Generator(I::PinMismatch(k)) => {
                format!("The {k:?} map differs from the pinned bake")
            }
            InactiveReason::Generator(I::MissingFrame) => "Model root position is unknown".into(),
            InactiveReason::Generator(I::EmptyBounds) => "Position bounds have zero size".into(),
            InactiveReason::Generator(I::NoIdColors) => "No ID colors selected".into(),
            InactiveReason::Generator(I::Anchor(anchor::Issue::NotChosen)) => {
                "No anchor chosen".into()
            }
            InactiveReason::Generator(I::Anchor(anchor::Issue::Missing)) => {
                "The anchor to read is gone".into()
            }
            InactiveReason::Generator(I::Anchor(anchor::Issue::NotBelow)) => {
                "The anchor is not below its layer".into()
            }
            InactiveReason::Generator(I::NoImage) => "No image chosen".into(),
            InactiveReason::Generator(I::MissingImage) => {
                "The image is not in the project or cannot be read".into()
            }
            InactiveReason::Generator(I::NoModel) => "No model".into(),
            InactiveReason::Generator(I::IslandMap) => {
                "The UV island map does not fit in the memory budget".into()
            }
            InactiveReason::Rejected(why) if why.is_ascii() => why.clone(),
            InactiveReason::Rejected(_) => "Settings cannot be used".into(),
        }
    }

    /// 効かない効果 1 件の 1 文（レイヤーの名前・種類が効いていないことと、その理由）。
    pub fn inactive_effect(self, effect: &InactiveEffect) -> String {
        let name = self.quote(&effect.layer_name);
        let what = match (self, effect.target) {
            (Lang::Ja, InactiveTarget::Generator { mask, kind }) => format!(
                "{name}{}の {} は効いていません",
                if mask { "（マスク）" } else { "" },
                pigmentra_core::effects::generator_kind_name(kind)
            ),
            (Lang::Ja, InactiveTarget::FillGradient(c)) => {
                format!("{name}（{c:?}）のグラデーションは値を見せています")
            }
            (Lang::Ja, InactiveTarget::Decal) => format!("{name}のデカールは出ていません"),
            (Lang::Ja, InactiveTarget::FillImage(c)) => {
                format!("{name}（{c:?}）は画像を投影していません")
            }
            (Lang::Ja, InactiveTarget::FillPoints(c)) => {
                format!("{name}（{c:?}）の点のグラデーションは値を見せています")
            }
            (Lang::En, target) => {
                let what = match target {
                    InactiveTarget::Generator { mask, kind } => format!(
                        "{}{}",
                        generator_kind_name(kind),
                        if mask { " (mask)" } else { "" }
                    ),
                    InactiveTarget::FillGradient(c) => format!("gradient ({c:?})"),
                    InactiveTarget::Decal => "decal".into(),
                    InactiveTarget::FillImage(c) => format!("image ({c:?})"),
                    InactiveTarget::FillPoints(c) => format!("point gradient ({c:?})"),
                };
                format!("{name} {what} has no effect")
            }
            (Lang::ZhTw, target) => {
                let what = match target {
                    InactiveTarget::Generator { mask, kind } => format!(
                        "{}{}",
                        generator_kind_name(kind),
                        if mask { "（遮罩）" } else { "" }
                    ),
                    InactiveTarget::FillGradient(c) => format!("漸層（{c:?}）"),
                    InactiveTarget::Decal => "貼花".into(),
                    InactiveTarget::FillImage(c) => format!("圖片（{c:?}）"),
                    InactiveTarget::FillPoints(c) => format!("點漸層（{c:?}）"),
                };
                format!("{name}的{what}沒有作用")
            }
        };
        self.with_reason(what, self.inactive_reason(&effect.reason))
    }

    /// 位置のマップが使えなくて UV の空間で評価しているノイズ・グランジの段 1 件の 1 行（日本語は core の文、英語はレイヤーの名前・種類・理由）。
    pub fn fallback_effect(self, effect: &FallbackEffect) -> String {
        if self == Self::Ja {
            return effect.to_string();
        }
        format!(
            "\"{}\" {}{}: evaluated in UV space. {}",
            effect.layer_name,
            generator_kind_name(effect.kind),
            if effect.mask { " (mask)" } else { "" },
            self.inactive_reason(&effect.reason)
        )
    }

    /// 保存で書き直したセットの効かない効果が、合成の PNG に入っていないことの知らせ（正本には設定が残る）。初めの 1 件の理由を添える。
    pub fn inactive_effects_not_in_composite(
        self,
        set: &str,
        effects: &[InactiveEffect],
    ) -> String {
        let first = effects
            .first()
            .map(|e| self.inactive_effect(e))
            .unwrap_or_default();
        let what = match self {
            Self::Ja => format!(
                "「{set}」の効いていない効果 {} 件は合成の PNG に入っていません",
                effects.len()
            ),
            Self::En => format!(
                "{} inactive effect(s) in \"{set}\" are not in the composite PNG",
                effects.len()
            ),
            Self::ZhTw => format!(
                "「{set}」中 {} 個沒有作用的效果未包含在合成 PNG 中",
                effects.len()
            ),
        };
        format!(" {}", self.with_reason(what, first))
    }

    /// 文書を core へ変換できない項目の一覧の文（初めの 3 つと数）。項目のキーは英数字なので、英語のウィンドウにもそのまま出す。
    pub fn unsupported_features(self, issues: &[String]) -> String {
        let shown = issues
            .iter()
            .take(3)
            .map(|i| self.pick(i.as_str(), issue_key(i)))
            .collect::<Vec<_>>();
        let more = issues.len().saturating_sub(3);
        match self {
            Self::Ja => {
                let mut text = shown.join("、");
                if more > 0 {
                    text += &format!(" ほか {more} 件");
                }
                format!("編集に対応していない中身（{text}）")
            }
            Self::En => {
                let mut text = shown.join(", ");
                if more > 0 {
                    text += &format!(" and {more} more");
                }
                format!("Unsupported project features ({text})")
            }
            Self::ZhTw => {
                let mut text = shown.join("、");
                if more > 0 {
                    text += &format!(" 等 {more} 項");
                }
                format!("不支援編輯的內容（{text}）")
            }
        }
    }
}

/// 項目の説明（`layers[2].filters（フィルター・Generator）`）から、英数字のキーだけ。
fn issue_key(issue: &str) -> &str {
    issue.split('（').next().unwrap_or(issue)
}

/// Generator の種類の英語の名前（日本語は core の `generator_kind_name`）。
fn generator_kind_name(kind: generator::Kind) -> &'static str {
    match kind {
        generator::Kind::EdgeWear => "Edge wear",
        generator::Kind::Dirt => "Dirt",
        generator::Kind::PositionGradient => "Position gradient",
        generator::Kind::Thickness => "Thickness",
        generator::Kind::Direction => "Direction",
        generator::Kind::ShapeGradient => "Shape gradient",
        generator::Kind::IdColor => "ID color",
        generator::Kind::Anchor => "Anchor",
        generator::Kind::Noise => "Noise",
        generator::Kind::Grunge => "Grunge",
        generator::Kind::Image => "Image",
        generator::Kind::Pattern => "Pattern",
        generator::Kind::Light => "Light",
        generator::Kind::MaskBuilder => "Mask builder",
        generator::Kind::UvIslandVariation => "UV island variation",
    }
}

fn clipboard_refusal(reason: pigmentra_core::ClipboardRefusal) -> &'static str {
    use pigmentra_core::ClipboardRefusal::*;
    match reason {
        NoPixels => "This layer has no pixels",
        NothingToCopy { selection: true } => "Nothing inside the selection",
        NothingToCopy { selection: false } => "The layer is empty",
        TooLarge { .. } => "The area to copy is too large",
        OperationBudget { .. } => "The pasted layer exceeds the operation budget",
        NotPaintLayer => "A fill layer cannot be cut",
    }
}

impl Lang {
    /// 統合を断った理由。日本語は core の文（`MergeRefusal` の `Display`）、英語は種類ごとの短い文。
    fn merge_refusal(self, reason: pigmentra_core::MergeRefusal) -> String {
        use pigmentra_core::MergeRefusal::*;
        let text = reason.to_string();
        match reason {
            NoLayerBelow => self.f("lang-no-layer-below", &[("text", &text)]),
            LayerBelowIsGroup => self.f("lang-the-layer-below-is-a", &[("text", &text)]),
            LayerBelowIsAdjustment => self.f("lang-the-layer-below-is-an", &[("text", &text)]),
            HiddenLayer => self.f("lang-a-layer-is-hidden", &[("text", &text)]),
            IsGroup => self.f("lang-the-target-is-a-group", &[("text", &text)]),
            NotGroup => self.f("lang-not-a-group", &[("text", &text)]),
            EmptyGroup => self.f("lang-the-group-is-empty", &[("text", &text)]),
            NothingVisible => self.f("lang-no-visible-layers", &[("text", &text)]),
            DifferentGroups => self.f(
                "lang-layers-have-different-parent-groups",
                &[("text", &text)],
            ),
            TooManyRulers => self.f("lang-the-merged-layer-would-have", &[("text", &text)]),
        }
    }

    pub fn surface_error(self, error: &pigmentra_core::geometry::SurfaceStrokeError) -> String {
        crate::crash::problem(self.surface_error_text(error))
    }
    fn surface_error_text(self, error: &pigmentra_core::geometry::SurfaceStrokeError) -> String {
        use pigmentra_core::geometry::SurfaceStrokeError;
        match error {
            SurfaceStrokeError::Core(e) => self.core_error(e),
            SurfaceStrokeError::Dab(e) => self.dab_refusal(*e).into(),
            SurfaceStrokeError::TooManyDabs => self.t("lang-cancelled-the-stroke-is-too").into(),
            SurfaceStrokeError::Sampling(e) => self.sampling_error(*e).into(),
            SurfaceStrokeError::EffectWithSymmetry => self.t("lang-smudge-and-clone-do-not").into(),
            SurfaceStrokeError::CloneSource => self.t("lang-the-clone-source-is-not").into(),
        }
    }
    /// 指先・クローンの読み元を決められなかった理由。どれもストロークごと取り消すので、「取り消し」を言う。内部の言葉（スナップショット・予算・図）は使わない。
    pub fn sampling_error(self, error: pigmentra_core::geometry::SamplingError) -> &'static str {
        crate::crash::problem(self.sampling_error_text(error))
    }
    fn sampling_error_text(self, error: pigmentra_core::geometry::SamplingError) -> &'static str {
        use pigmentra_core::geometry::SamplingError::*;
        match error {
            SnapshotChanged => self.t("lang-cancelled-the-model-changed"),
            BindingMismatch => self.t("lang-cancelled-the-surface-does-not"),
            InvalidArguments => self.t("lang-cancelled-brush-size-or-position"),
            ChartBudget => self.t("lang-cancelled-too-many-faces-to"),
            LookupBudget => self.t("lang-cancelled-the-area-to-read"),
            Unreachable => self.t("lang-cancelled-some-pixels-cannot-reach"),
        }
    }
    /// 対称の写しが塗られなかった理由（短い状態）。
    pub fn mirror_note(self, outcome: pigmentra_core::geometry::MirrorOutcome) -> &'static str {
        use pigmentra_core::geometry::MirrorOutcome::*;
        match outcome {
            NoSurface => self.t("lang-symmetry-copies-with-no-surface"),
            OtherSlot => self.t("lang-symmetry-copies-on-another-texture"),
            Hidden => self.t("lang-symmetry-copies-that-cannot-be"),
            UvMismatch => self.t("lang-symmetry-copies-with-flat-or"),
            Painted | OnPlane => "",
        }
    }
    /// 指先が、つながらない面で拾い直したときの状態。
    pub fn smudge_lost(self) -> &'static str {
        self.t("lang-smudge-picked-up-again-on")
    }
    pub fn dab_refusal(self, error: pigmentra_core::geometry::DabRefusal) -> &'static str {
        crate::crash::problem(self.dab_refusal_text(error))
    }
    /// パスの評価が 3D の打ち（ブラシの 1 回分）を塗れなかった理由。パスの評価は、どの理由でも評価ごと失敗して何も塗られない
    /// （`pigmentra_core::paths` は断りがあれば種類を問わず `Error::Dab` を返す）ので、飛ばして続ける 3 つに「一部」とは言わない。
    pub fn path_dab_refusal(self, error: pigmentra_core::geometry::DabRefusal) -> &'static str {
        crate::crash::problem(self.path_dab_refusal_text(error))
    }
    fn path_dab_refusal_text(self, error: pigmentra_core::geometry::DabRefusal) -> &'static str {
        use pigmentra_core::geometry::DabRefusal::*;
        match error {
            SnapshotChanged => self.t("lang-not-painted-because-the-model"),
            InvalidArguments => self.t("lang-not-painted-brush-size-out"),
            BindingMismatch => self.t("lang-not-painted-the-surface-does"),
            TriangleBudget => self.t("lang-not-painted-the-brush-covers"),
            PixelBudget => self.t("lang-not-painted-the-brush-area"),
            VisibilityBudget => self.t("lang-not-painted-too-many-points"),
            BvhBudget => self.t("lang-not-painted-too-many-overlapping"),
            MemoryBudget => self.t("lang-not-painted-not-enough-memory"),
        }
    }
    /// 3D のブラシのストロークで、打ち（ブラシの 1 回分。対称の写し・デュアルブラシの 2 つ目の打ちも）を塗れなかった理由。2D の
    /// ストロークと同じく、どれもストロークごと取り消す（塗り残しを作らない）ので、「取り消し」を言う。1 回の操作のメモリが足りない
    /// ときは、2D の予算を超えたときと同じ文。パスの評価の文は `path_dab_refusal`。内部の言葉（BVH・予算・レイ・スナップショット）は
    /// 使わず、原因を使う人の言葉で短く言う。
    fn dab_refusal_text(self, error: pigmentra_core::geometry::DabRefusal) -> &'static str {
        use pigmentra_core::geometry::DabRefusal::*;
        match error {
            SnapshotChanged => self.t("lang-cancelled-the-model-changed"),
            InvalidArguments => self.t("lang-cancelled-brush-size-or-camera"),
            BindingMismatch => self.t("lang-cancelled-the-surface-does-not"),
            TriangleBudget => self.t("lang-cancelled-the-brush-covers-too"),
            PixelBudget => self.t("lang-cancelled-the-brush-area-is"),
            VisibilityBudget => self.t("lang-cancelled-too-many-points-to"),
            BvhBudget => self.t("lang-cancelled-too-many-overlapping-faces"),
            // 2D の `CoreError::StrokeBudgetExceeded` と同じ文
            MemoryBudget => self.t("lang-over-the-memory-budget-of"),
        }
    }
}

impl Lang {
    /// 3D ビュー・ポーズの失敗の文。
    pub fn view_error(self, error: &ViewError) -> String {
        crate::crash::problem(self.view_error_text(error))
    }
    fn view_error_text(self, error: &ViewError) -> String {
        // モデルの読み込みの誤りは、日本語も「何が（なぜ）」の 1 文に組み直した形で
        if let ViewError::Model(e) = error {
            return self.model_error_text(e);
        }
        if self == Self::Ja {
            return error.to_string();
        }
        match error {
            ViewError::Stroking => super::refusals::during_stroke(self).into(),
            ViewError::NoPoseModel => "No model to pose".into(),
            ViewError::NoPoseEdit => "Pose edit not started".into(),
            ViewError::NoLinkModel => "Pose received before model".into(),
            ViewError::NoPoseBase => "No model to apply the pose to".into(),
            ViewError::BadMeshIndex => "Mesh index exceeds the vertex count".into(),
            ViewError::NoTriangles => "No triangles".into(),
            ViewError::Cancelled => "Cancelled".into(),
            ViewError::LoadStopped => "Loading stopped".into(),
            ViewError::PoseGeneration {
                pose,
                model: Some(model),
            } => {
                format!("Pose generation {pose} differs from model generation {model}")
            }
            ViewError::PoseGeneration { pose, model: None } => {
                format!("No model for pose generation {pose}")
            }
            ViewError::PoseMesh => "Pose mesh index out of range".into(),
            ViewError::PoseVertices => "Pose vertex count differs from the mesh".into(),
            ViewError::Rig(e) => self.rig_error(e),
            ViewError::Geometry(e) => self.geometry_error(*e).into(),
            ViewError::Model(e) => self.model_error(e),
        }
    }

    pub fn rig_error(self, error: &RigError) -> String {
        crate::crash::problem(self.rig_error_text(error))
    }
    fn rig_error_text(self, error: &RigError) -> String {
        if self == Self::Ja {
            return error.to_string();
        }
        match error {
            RigError::TooLarge { what, value, limit } => {
                format!("Too many {} ({value}, maximum {limit})", rig_what(what))
            }
            RigError::BadParent { bone } => format!("Invalid parent of bone {bone}"),
            RigError::BadMesh { mesh } => format!("Invalid indices or vertex count in mesh {mesh}"),
            RigError::BadSkin { mesh } => format!("Invalid skin in mesh {mesh}"),
            RigError::BadBlendShape { mesh, shape } => {
                format!("Invalid BlendShape {shape} in mesh {mesh}")
            }
            RigError::NonFinite { what } => format!("Non-finite value in {}", rig_what(what)),
            RigError::PoseMismatch => "Pose does not match the model".into(),
        }
    }

    pub fn geometry_error(self, error: GeometryError) -> &'static str {
        crate::crash::problem(self.geometry_error_text(error))
    }
    fn geometry_error_text(self, error: GeometryError) -> &'static str {
        match error {
            GeometryError::NonFinite => self.t("lang-non-finite-position-or-uv"),
            GeometryError::BoundsOverflow => self.t("lang-mesh-bounds-exceed-the-supported"),
            GeometryError::InvalidTolerance => self.t("lang-weld-tolerance-must-be-positive"),
            GeometryError::TooManyTriangles => self.t("lang-too-many-triangles"),
            GeometryError::Canceled => self.t("lang-cancelled"),
            GeometryError::Mismatch => self.t("lang-triangle-order-differs-from-the"),
        }
    }

    pub fn model_error(self, error: &ModelError) -> String {
        let text = self.model_error_text(error);
        // ufbx の文には制作物の中の名前が入りうるので、失敗の文として覚えない
        if matches!(error, ModelError::Parse(_)) {
            text
        } else {
            crate::crash::problem(text)
        }
    }
    fn model_error_text(self, error: &ModelError) -> String {
        match error {
            // 「〜できません: 理由」のコロンでつないだ形にしない
            ModelError::Io(e) => self.with_reason(self.t("lang-cannot-read-the-file"), e),
            ModelError::Parse(e) => self.with_reason(self.t("lang-invalid-fbx"), e),
            _ if self == Self::Ja => error.to_string(),
            ModelError::FileTooLarge { bytes, limit } => format!(
                "File too large ({:.1} MiB, maximum {:.0} MiB)",
                *bytes as f64 / 1048576.0,
                *limit as f64 / 1048576.0
            ),
            ModelError::NoMesh => "No triangle mesh".into(),
            ModelError::Cancelled => "Cancelled".into(),
            ModelError::Rig(e) => self.rig_error(e),
            ModelError::Changed => "The file has changed since it was loaded".into(),
            ModelError::NoTake => "The take is not in the file".into(),
        }
    }
}

fn rig_what(what: &str) -> &str {
    match what {
        "ボーン" => "bones",
        "メッシュ" => "meshes",
        "頂点" => "vertices",
        "三角形" => "triangles",
        "ウェイト" => "weights",
        "BlendShape" => "BlendShapes",
        "BlendShape の差分" => "BlendShape offsets",
        "1 つの頂点のウェイト" => "weights per vertex",
        "ボーンの変換" => "bone transforms",
        "メッシュの位置・法線・UV" => "mesh positions, normals and UVs",
        "ポーズ" => "the pose",
        "スキンの行列・ウェイト（負のウェイトを含む）" => {
            "skin matrices and weights"
        }
        _ if what.is_ascii() => what,
        _ => "values",
    }
}

/// pigmentra-io の断りの短い理由（読み込み・棚の予算・保存）。
pub fn shelf_io_error(lang: Lang, e: &pigmentra_io::Error) -> String {
    if let Some(text) = library_known_error(lang, e) {
        return text;
    }
    let m = e.to_string();
    if m.contains(REFUSAL_RESOURCE_COUNT) {
        crate::lang::refusals::shelf_full(lang).into()
    } else if m.contains(REFUSAL_IMAGES) {
        Block::Images.reason(lang)
    } else if m.contains(REFUSAL_GENERATORS) {
        Block::Generators.reason(lang)
    } else if m.contains(REFUSAL_MEMORY_BUDGET) {
        lang.t("lang-over-the-asset-budget").into()
    } else if m.contains(REFUSAL_ARCHIVE_BUDGET) {
        lang.t("lang-over-the-file-size-limit").into()
    } else if m.contains(REFUSAL_USER_CHANNELS) {
        lang.t("lang-it-uses-user-channels").into()
    } else if m.contains(REFUSAL_RUST_GENERATORS) {
        lang.t("lang-it-uses-noise-and-grunge").into()
    } else if m.contains(REFUSAL_RUST_ADJUSTMENTS) {
        lang.t("lang-it-uses-colour-adjustments").into()
    } else if m.contains(REFUSAL_NEW_FILTERS) {
        lang.t("lang-it-uses-filters-or-generators").into()
    } else if m.contains(REFUSAL_PATH_LISTS) {
        lang.t("lang-it-uses-a-path-list").into()
    } else if m.contains(REFUSAL_POINT_GRADIENTS) {
        lang.t("lang-it-uses-a-point-gradient").into()
    } else {
        lang.io_error(e)
    }
}

/// ライブラリのフォルダ・画像の断りの短い文（そうでない断りは None）。
pub fn library_known_error(lang: Lang, e: &pigmentra_io::Error) -> Option<String> {
    let m = e.to_string();
    let has = |text: &str| m.contains(text);
    let short = if has(files::REFUSAL_ROOT_LINK) {
        lang.t("lang-the-library-folder-is-a")
    } else if has(files::REFUSAL_ROOT_NOT_FOLDER) {
        lang.t("lang-the-library-location-is-not")
    } else if has(files::REFUSAL_LINK) {
        lang.t("lang-links-are-not-followed")
    } else if has(files::REFUSAL_PATH) {
        lang.t("lang-the-name-has-disallowed-characters")
    } else if has(files::REFUSAL_NOT_FILE) {
        lang.t("lang-not-a-file")
    } else if has(files::REFUSAL_TOO_LARGE) {
        lang.t("lang-too-large")
    } else if has(files::REFUSAL_EMPTY) {
        lang.t("lang-empty-file")
    } else if has(files::REFUSAL_NO_NAME) {
        lang.t("lang-cannot-choose-a-name")
    } else if has(REFUSAL_UNSUPPORTED) {
        lang.t("lang-png-and-pgsmart-only")
    } else if has(REFUSAL_PNG_SIZE) {
        lang.t("lang-image-sides-must-be-1")
    } else if has(REFUSAL_PNG) {
        lang.t("lang-not-a-readable-png")
    } else {
        return None;
    };
    Some(short.to_owned())
}

/// 断りの理由の短い文（ライブラリのフォルダの断り・画像の断りは言語ごとに、ほかは棚の言い方）。
pub fn library_io_error(lang: Lang, e: &pigmentra_io::Error) -> String {
    library_known_error(lang, e).unwrap_or_else(|| shelf_io_error(lang, e))
}

/// 取り込めない理由の文（言語ごと）。
pub fn brush_import_error(lang: Lang, error: &BrushImportError) -> String {
    match error {
        BrushImportError::Io(e) => lang.file_error(e),
        other => lang.pick(other.to_string(), other.english()),
    }
}

/// パスの評価の失敗の文。
pub fn path_error(lang: Lang, error: &paths::Error) -> String {
    use paths::Error;
    match error {
        // 点の検査の理由は、そのまま短い理由（「値が範囲外です（…）」で包まない）
        Error::Invalid(why) => crate::crash::problem(lang.reason(*why)).into(),
        Error::ModelMismatch => lang.t("lang-the-model-differs-from-the").into(),
        Error::MissingTriangle => lang.t("lang-the-path-refers-to-a").into(),
        Error::TooManySamples => lang.t("lang-the-path-is-too-long").into(),
        Error::Canceled => lang.t("lang-cancelled").into(),
        Error::Core(e) => lang.core_error(e),
        Error::Dab(d) => lang.path_dab_refusal(*d).into(),
        Error::MissingImage => lang.t("lang-the-ribbon-image-is-not").into(),
        Error::FillIslands => lang.t("lang-the-fill-path-does-not").into(),
    }
}

/// 付け直せなかった理由の文（画面の言語で）。
pub fn rebind_error(lang: Lang, error: RebindError) -> String {
    match error {
        RebindError::OtherModel => lang.t("lang-the-path-was-drawn-on").into(),
        RebindError::NoMaterial => lang.t("lang-its-material-is-not-in").into(),
        RebindError::MissingTriangle { point } => lang.f(
            "lang-point-refers-to-a-triangle",
            &[("point", &(point + 1))],
        ),
        RebindError::SearchBudget { point } => {
            lang.f("lang-finding-point-on-the-new", &[("point", &(point + 1))])
        }
        RebindError::NoSurface { point, tolerance } => lang.f(
            "lang-point-has-no-surface-of",
            &[
                ("point", &(point + 1)),
                ("tolerance", &format!("{:.4}", tolerance)),
            ],
        ),
    }
}

/// 取り込めない理由（画面の言語。レイヤーの名前は利用者の名前なのでそのまま）。
pub fn psd_copy_refusal(lang: Lang, why: &CopyRefusal) -> String {
    match why {
        CopyRefusal::Malformed(text) => {
            lang.f("lang-not-a-readable-psd-damaged", &[("text", text)])
        }
        CopyRefusal::LargeDocument => lang.t("lang-psb-files-cannot-be-imported").into(),
        CopyRefusal::ColorFormat { depth, mode } => {
            let name = crate::psd_import::color_mode_name(lang, *mode);
            lang.f(
                "lang-only-rgb-8-bit-psds",
                &[("name", &name), ("depth", &depth)],
            )
        }
        CopyRefusal::NoLayers => lang.t("lang-no-layers-a-flattened-image").into(),
        CopyRefusal::TooManyLayers { count, limit } => lang.f(
            "lang-too-many-layers-limit",
            &[("value", &count), ("limit", &limit)],
        ),
        CopyRefusal::CanvasTooLarge { width, height } => lang.f(
            "lang-canvas-too-large",
            &[("width", &width), ("height", &height)],
        ),
        CopyRefusal::LayerTooLarge { layer } => {
            lang.f("lang-has-too-many-pixels", &[("layer", &layer)])
        }
        CopyRefusal::BudgetExceeded { layer } => {
            lang.f("lang-layer-memory-budget-exceeded-at", &[("layer", &layer)])
        }
        CopyRefusal::LayerDataTooLarge { layer } => {
            lang.f("lang-has-too-much-extra-data", &[("layer", &layer)])
        }
        CopyRefusal::EdgeOverLimit {
            width,
            height,
            limit,
        } => lang.f(
            "lang-canvas-too-large-limit",
            &[("width", &width), ("height", &height), ("limit", &limit)],
        ),
        CopyRefusal::LayerCountOverLimit { count, limit } => lang.f(
            "lang-too-many-layers-limit",
            &[("value", &count), ("limit", &limit)],
        ),
        CopyRefusal::NestingTooDeep { limit } => {
            lang.f("lang-groups-are-nested-too-deeply", &[("limit", &limit)])
        }
    }
}

/// 理由のツールチップ（予算で断ったものは、設定で上げられること）。
pub fn psd_copy_refusal_tooltip(lang: Lang, why: &CopyRefusal) -> Option<String> {
    why.raised_by_budget()
        .then(|| lang.t("lang-the-limit-follows-layer-memory-tip").into())
}

/// 更新の失敗の「何が」（`what` は "check" か "download"）。
fn update_head(lang: Lang, what: &str) -> &'static str {
    match what {
        "check" => lang.t("lang-cannot-check-for-updates"),
        _ => lang.t("lang-cannot-download-the-update"),
    }
}

/// 更新の仕事のスレッドを起こせなかった文。
#[doc(hidden)]
pub fn update_start_failure(lang: Lang, what: &str, error: &std::io::Error) -> String {
    lang.with_reason(update_head(lang, what), lang.thread_error(error))
}

#[doc(hidden)]
pub fn update_failure(lang: Lang, what: &'static str, failure: UpdateFailure) -> String {
    let head = update_head(lang, what);
    let reason = match failure {
        UpdateFailure::Network => lang.t("lang-connection-failed"),
        UpdateFailure::Verify => lang.t("lang-verification-failed"),
        UpdateFailure::NoAsset => lang.t("lang-no-download-for-this-system"),
        UpdateFailure::Disk => lang.t("lang-cannot-save-the-file"),
        UpdateFailure::Stopped => lang.t("lang-the-job-stopped"),
        UpdateFailure::Canceled => return lang.t("lang-download-canceled").into(),
    };
    lang.with_reason(head, reason)
}

/// 効果 1 件の理由。画像は、棚の画像を復号できなかったならその理由（壊れている・予算を超える）を言い、そうでなく棚に無いなら
/// 設定の不備ではなく画像が無いことを言う。`failure` は、その画像を復号できなかった理由。
#[doc(hidden)]
pub fn inactive_effect_reason(
    lang: Lang,
    effect: &InactiveEffect,
    failure: Option<&str>,
) -> String {
    if let (InactiveTarget::FillImage(_), InactiveReason::Rejected(why)) =
        (&effect.target, &effect.reason)
    {
        if let Some(why) = failure {
            return lang.f("lang-cannot-read-the-image", &[("why", &why)]);
        }
        if why.contains("その画像が無い") {
            return lang.t("lang-the-image-is-not-in").into();
        }
    }
    lang.inactive_reason(&effect.reason)
}

#[doc(hidden)]
pub fn hide_preset_save_error(lang: Lang, e: &HideStoreError) -> String {
    lang.with_reason(lang.t("lang-cannot-save-the-hide-set"), e.describe(lang))
}

pub fn pose_preset_save_error(lang: Lang, e: &PoseStoreError) -> String {
    lang.with_reason(lang.t("lang-cannot-save-the-pose"), e.describe(lang))
}
