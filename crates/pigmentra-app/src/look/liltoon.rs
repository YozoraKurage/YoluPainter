//! lilToon（2.3.4、MIT・Copyright (c) 2020-present lilxyzw）のマテリアルの表: 3D ビューで再現するプロパティの名前・既定・範囲と、
//! テクスチャのスロット、シェーダーの名前と描画モードの対応。既定と範囲はシェーダーの `Properties`（`Shader/lts_o.shader`）の値、
//! 節の分け方・並び・名前はインスペクター（`Editor/lilInspector/*.cs` と `Editor/Localization/ja-JP.po`・`en-US.po`）に合わせる。
//!
//! 値は [`pigmentra_core::look::MaterialLook`] にプロパティの名前で持ち、無い名前はここの既定で描く。ここに無い名前（ファー・宝石・
//! AudioLink など、再現しない機能の値や Live Link で受けた値）も設定には残り、描かないだけ。

use pigmentra_core::look::{MaterialLook, LILTOON_SHADER};

use super::Section;
use crate::lang::Lang;

/// 値の欄の種類。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// 0 / 1 の入切（Unity の `[lilToggle]` の Int）。
    Toggle,
    /// 範囲のある数（`Range`。`power` は Unity の `PowerSlider` の指数、1 なら等間隔）。
    Slider { min: f32, max: f32, power: f32 },
    /// 範囲の無い数（`Float`。欄は `min`〜`max` で動かす）。
    Number { min: f32, max: f32 },
    /// 選ぶ（値は番号）。名前は日英。
    Choice(&'static [Label]),
    /// 色（`hdr` なら 1 を超えてよい）。
    Color { hdr: bool },
    /// 角度（`[lilAngle]`。値はラジアン、欄は −180〜180 度）。
    Angle,
    /// ミップの段（`[lilLOD]`。欄は値の 4 乗根を 0〜1 で動かす）。
    Lod,
    /// ベクトル（欄は成分ごとに、節の作りが決める）。
    Vector,
}

/// 表（const）の画面の名前。文は `locales/<言語>/look.ftl` にあり、表は引き方（`|l| l.t("キー")`）を持つ。
#[derive(Clone, Copy)]
pub enum Label {
    /// .ftl の文。
    Text(fn(Lang) -> &'static str),
    /// 言語によらない名前（Unity のプロパティの名前そのもの）。
    Name(&'static str),
}

impl Label {
    pub const fn new(text: fn(Lang) -> &'static str) -> Label {
        Label::Text(text)
    }

    pub fn get(self, lang: Lang) -> &'static str {
        match self {
            Label::Text(text) => text(lang),
            Label::Name(name) => name,
        }
    }
}

impl std::fmt::Debug for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Label({:?}, {:?})",
            self.get(Lang::Ja),
            self.get(Lang::En)
        )
    }
}

/// 同じ名前か（日英の文が同じ）。
impl PartialEq for Label {
    fn eq(&self, other: &Label) -> bool {
        Lang::ALL.iter().all(|l| self.get(*l) == other.get(*l))
    }
}

/// 1 つのプロパティ。
#[derive(Clone, Copy, Debug)]
pub struct Prop {
    pub name: &'static str,
    /// 既定（数は x。色はガンマの空間の RGBA）。
    pub default: [f32; 4],
    pub kind: Kind,
    pub label: Label,
}

impl Prop {
    pub fn label(&self, lang: Lang) -> &'static str {
        self.label.get(lang)
    }
}

const BLEND: &[Label] = &[
    Label::new(|l| l.t("look-normal")),
    Label::new(|l| l.t("look-add")),
    Label::new(|l| l.t("look-screen")),
    Label::new(|l| l.t("look-multiply")),
];
pub const CULL: &[Label] = &[
    Label::new(|l| l.t("look-off-2")),
    Label::new(|l| l.t("look-front")),
    Label::new(|l| l.t("look-back")),
];
const ALPHA_MASK: &[Label] = &[
    Label::new(|l| l.t("look-none")),
    Label::new(|l| l.t("look-replace")),
    Label::new(|l| l.t("look-multiply")),
    Label::new(|l| l.t("look-add")),
    Label::new(|l| l.t("look-subtract")),
];
const SHADOW_MASK: &[Label] = &[
    Label::new(|l| l.t("look-strength")),
    Label::new(|l| l.t("look-flat-2")),
    Label::new(|l| l.t("look-sdf")),
];
const SHADOW_COLOR_TYPE: &[Label] = &[
    Label::new(|l| l.t("look-normal")),
    Label::new(|l| l.t("look-lut")),
];
const EMISSION_UV: &[Label] = &[
    Label::new(|l| l.t("look-uv0")),
    Label::new(|l| l.t("look-uv1")),
    Label::new(|l| l.t("look-uv2")),
    Label::new(|l| l.t("look-uv3")),
    Label::new(|l| l.t("look-rim")),
];
const LAYER_UV: &[Label] = &[
    Label::new(|l| l.t("look-uv0")),
    Label::new(|l| l.t("look-uv1")),
    Label::new(|l| l.t("look-uv2")),
    Label::new(|l| l.t("look-uv3")),
    Label::new(|l| l.t("look-matcap-2")),
];
const UV4: &[Label] = &[
    Label::new(|l| l.t("look-uv0")),
    Label::new(|l| l.t("look-uv1")),
    Label::new(|l| l.t("look-uv2")),
    Label::new(|l| l.t("look-uv3")),
];
const UV2: &[Label] = &[
    Label::new(|l| l.t("look-uv0")),
    Label::new(|l| l.t("look-uv1")),
];
const OUTLINE_VERTEX: &[Label] = &[
    Label::new(|l| l.t("look-none")),
    Label::new(|l| l.t("look-r-width")),
    Label::new(|l| l.t("look-rgba-normal-width")),
];
const DISTANCE_FADE_MODE: &[Label] = &[
    Label::new(|l| l.t("look-vertex")),
    Label::new(|l| l.t("look-position")),
];

const fn f(
    name: &'static str,
    default: f32,
    min: f32,
    max: f32,
    label: fn(Lang) -> &'static str,
) -> Prop {
    Prop {
        name,
        default: [default, 0.0, 0.0, 0.0],
        kind: Kind::Slider {
            min,
            max,
            power: 1.0,
        },
        label: Label::Text(label),
    }
}

const fn p3(
    name: &'static str,
    default: f32,
    min: f32,
    max: f32,
    label: fn(Lang) -> &'static str,
) -> Prop {
    Prop {
        name,
        default: [default, 0.0, 0.0, 0.0],
        kind: Kind::Slider {
            min,
            max,
            power: 3.0,
        },
        label: Label::Text(label),
    }
}

const fn n(
    name: &'static str,
    default: f32,
    min: f32,
    max: f32,
    label: fn(Lang) -> &'static str,
) -> Prop {
    Prop {
        name,
        default: [default, 0.0, 0.0, 0.0],
        kind: Kind::Number { min, max },
        label: Label::Text(label),
    }
}

const fn t(name: &'static str, default: f32, label: fn(Lang) -> &'static str) -> Prop {
    Prop {
        name,
        default: [default, 0.0, 0.0, 0.0],
        kind: Kind::Toggle,
        label: Label::Text(label),
    }
}

const fn e(
    name: &'static str,
    default: f32,
    options: &'static [Label],
    label: fn(Lang) -> &'static str,
) -> Prop {
    Prop {
        name,
        default: [default, 0.0, 0.0, 0.0],
        kind: Kind::Choice(options),
        label: Label::Text(label),
    }
}

const fn c(
    name: &'static str,
    default: [f32; 4],
    hdr: bool,
    label: fn(Lang) -> &'static str,
) -> Prop {
    Prop {
        name,
        default,
        kind: Kind::Color { hdr },
        label: Label::Text(label),
    }
}

const fn v(name: &'static str, default: [f32; 4]) -> Prop {
    Prop {
        name,
        default,
        kind: Kind::Vector,
        label: Label::Name(name),
    }
}

const fn a(name: &'static str, label: fn(Lang) -> &'static str) -> Prop {
    Prop {
        name,
        default: [0.0; 4],
        kind: Kind::Angle,
        label: Label::Text(label),
    }
}

const fn lod(name: &'static str) -> Prop {
    Prop {
        name,
        default: [0.0; 4],
        kind: Kind::Lod,
        label: Label::Text(|l| l.t("look-lod")),
    }
}

const BASE: &[Prop] = &[
    f("_Cutoff", 0.5, -0.001, 1.001, |l| l.t("look-cutoff")),
    e("_Cull", 2.0, CULL, |l| l.t("look-cull-mode")),
    t("_FlipNormal", 0.0, |l| l.t("look-flip-backface-normal")),
    f("_BackfaceForceShadow", 0.0, 0.0, 1.0, |l| {
        l.t("look-backface-force-shadow")
    }),
    c("_BackfaceColor", [0.0, 0.0, 0.0, 0.0], true, |l| {
        l.t("look-color-2")
    }),
    t("_Invisible", 0.0, |l| l.t("look-invisible")),
    f("_AAStrength", 1.0, 0.0, 1.0, |l| {
        l.t("look-anti-aliasing-shading")
    }),
];

const LIGHTING: &[Prop] = &[
    f("_LightMinLimit", 0.05, 0.0, 1.0, |l| {
        l.t("look-lower-brightness-limit")
    }),
    f("_LightMaxLimit", 1.0, 0.0, 10.0, |l| {
        l.t("look-upper-brightness-limit")
    }),
    f("_MonochromeLighting", 0.0, 0.0, 1.0, |l| {
        l.t("look-monochrome-lighting")
    }),
    f("_ShadowEnvStrength", 0.0, 0.0, 1.0, |l| {
        l.t("look-environment-strength-on-shadow-color")
    }),
    f("_AsUnlit", 0.0, 0.0, 1.0, |l| l.t("look-as-unlit")),
    v("_LightDirectionOverride", [0.001, 0.002, 0.001, 0.0]),
];

const UV: &[Prop] = &[
    v("_MainTex_ST", [1.0, 1.0, 0.0, 0.0]),
    v("_MainTex_ScrollRotate", [0.0; 4]),
    t("_ShiftBackfaceUV", 0.0, |l| l.t("look-shift-backface-uv")),
];

/// メインカラー 2nd・3rd の同じ形の値（`_Use<名>Tex`・`_Color<n>`・`_<名>Tex…`）。
macro_rules! layer {
    ($l:literal, $n:literal, $label:expr) => {
        [
            t(concat!("_Use", $l, "Tex"), 0.0, $label),
            c(concat!("_Color", $n), [1.0; 4], true, |l| {
                l.t("look-color-2")
            }),
            v(concat!("_", $l, "Tex_ST"), [1.0, 1.0, 0.0, 0.0]),
            a(concat!("_", $l, "TexAngle"), |l| l.t("look-angle")),
            e(concat!("_", $l, "Tex_UVMode"), 0.0, LAYER_UV, |l| {
                l.t("look-uv-mode")
            }),
            e(concat!("_", $l, "Tex_Cull"), 0.0, CULL, |l| {
                l.t("look-cull-mode")
            }),
            t(concat!("_", $l, "TexIsMSDF"), 0.0, |l| {
                l.t("look-msdf-texture")
            }),
            f(concat!("_", $l, "EnableLighting"), 1.0, 0.0, 1.0, |l| {
                l.t("look-enable-lighting")
            }),
            e(concat!("_", $l, "TexBlendMode"), 0.0, BLEND, |l| {
                l.t("look-blending-mode")
            }),
            e(concat!("_", $l, "TexAlphaMode"), 0.0, ALPHA_MASK, |l| {
                l.t("look-transparent-mode")
            }),
            t(concat!("_", $l, "TexIsDecal"), 0.0, |l| {
                l.t("look-as-decal")
            }),
            t(concat!("_", $l, "TexIsLeftOnly"), 0.0, |l| {
                l.t("look-left-only")
            }),
            t(concat!("_", $l, "TexIsRightOnly"), 0.0, |l| {
                l.t("look-right-only")
            }),
            t(concat!("_", $l, "TexShouldCopy"), 0.0, |l| l.t("look-copy")),
            t(concat!("_", $l, "TexShouldFlipMirror"), 0.0, |l| {
                l.t("look-flip-mirror")
            }),
            t(concat!("_", $l, "TexShouldFlipCopy"), 0.0, |l| {
                l.t("look-flip-copy")
            }),
            v(concat!("_", $l, "TexDecalAnimation"), [1.0, 1.0, 1.0, 30.0]),
            v(concat!("_", $l, "TexDecalSubParam"), [1.0, 1.0, 0.0, 1.0]),
            v(concat!("_", $l, "DistanceFade"), [0.1, 0.01, 0.0, 0.0]),
        ]
    };
}

const MAIN2ND: [Prop; 19] = layer!("Main2nd", "2nd", |l| l.t("look-main-color-2nd"));
const MAIN3RD: [Prop; 19] = layer!("Main3rd", "3rd", |l| l.t("look-main-color-3rd"));

const MAIN: &[Prop] = &[
    c("_Color", [1.0, 1.0, 1.0, 1.0], true, |l| {
        l.t("look-color-2")
    }),
    v("_MainTexHSVG", [0.0, 1.0, 1.0, 1.0]),
    e("_AlphaMaskMode", 0.0, ALPHA_MASK, |l| {
        l.t("look-alpha-mask")
    }),
    v("_AlphaMask_ST", [1.0, 1.0, 0.0, 0.0]),
    n("_AlphaMaskScale", 1.0, -1.0, 1.0, |l| l.t("look-scale")),
    n("_AlphaMaskValue", 0.0, -1.0, 1.0, |l| l.t("look-offset")),
];

const SHADOW: &[Prop] = &[
    t("_UseShadow", 0.0, |l| l.t("look-shadow")),
    e("_ShadowMaskType", 0.0, SHADOW_MASK, |l| {
        l.t("look-mask-type")
    }),
    f("_ShadowStrength", 1.0, 0.0, 1.0, |l| l.t("look-strength")),
    lod("_ShadowStrengthMaskLOD"),
    f("_ShadowFlatBorder", 1.0, -2.0, 2.0, |l| l.t("look-border")),
    f("_ShadowFlatBlur", 1.0, 0.001, 2.0, |l| l.t("look-blur")),
    e("_ShadowColorType", 0.0, SHADOW_COLOR_TYPE, |l| {
        l.t("look-color-type")
    }),
    c("_ShadowColor", [0.82, 0.76, 0.85, 1.0], false, |l| {
        l.t("look-1st-color")
    }),
    f("_ShadowBorder", 0.5, 0.0, 1.0, |l| l.t("look-border")),
    f("_ShadowBlur", 0.1, 0.0, 1.0, |l| l.t("look-blur")),
    f("_ShadowNormalStrength", 1.0, 0.0, 1.0, |l| {
        l.t("look-normal-map-strength")
    }),
    f("_ShadowReceive", 0.0, 0.0, 1.0, |l| {
        l.t("look-receive-shadow")
    }),
    c("_Shadow2ndColor", [0.68, 0.66, 0.79, 1.0], false, |l| {
        l.t("look-2nd-color")
    }),
    f("_Shadow2ndBorder", 0.15, 0.0, 1.0, |l| l.t("look-border")),
    f("_Shadow2ndBlur", 0.1, 0.0, 1.0, |l| l.t("look-blur")),
    f("_Shadow2ndNormalStrength", 1.0, 0.0, 1.0, |l| {
        l.t("look-normal-map-strength")
    }),
    f("_Shadow2ndReceive", 0.0, 0.0, 1.0, |l| {
        l.t("look-receive-shadow")
    }),
    c("_Shadow3rdColor", [0.0, 0.0, 0.0, 0.0], false, |l| {
        l.t("look-3rd-color")
    }),
    f("_Shadow3rdBorder", 0.25, 0.0, 1.0, |l| l.t("look-border")),
    f("_Shadow3rdBlur", 0.1, 0.0, 1.0, |l| l.t("look-blur")),
    f("_Shadow3rdNormalStrength", 1.0, 0.0, 1.0, |l| {
        l.t("look-normal-map-strength")
    }),
    f("_Shadow3rdReceive", 0.0, 0.0, 1.0, |l| {
        l.t("look-receive-shadow")
    }),
    c("_ShadowBorderColor", [1.0, 0.1, 0.0, 1.0], false, |l| {
        l.t("look-border-color")
    }),
    f("_ShadowBorderRange", 0.08, 0.0, 1.0, |l| {
        l.t("look-border-range")
    }),
    f("_ShadowMainStrength", 0.0, 0.0, 1.0, |l| {
        l.t("look-contrast")
    }),
    lod("_ShadowBlurMaskLOD"),
    lod("_ShadowBorderMaskLOD"),
    t("_ShadowPostAO", 0.0, |l| {
        l.t("look-ignore-border-properties")
    }),
    v("_ShadowAOShift", [1.0, 0.0, 1.0, 0.0]),
    v("_ShadowAOShift2", [1.0, 0.0, 1.0, 0.0]),
];

const RIM_SHADE: &[Prop] = &[
    t("_UseRimShade", 0.0, |l| l.t("look-rimshade")),
    c("_RimShadeColor", [0.5, 0.5, 0.5, 1.0], false, |l| {
        l.t("look-color-2")
    }),
    f("_RimShadeNormalStrength", 1.0, 0.0, 1.0, |l| {
        l.t("look-normal-map-strength")
    }),
    f("_RimShadeBorder", 0.5, 0.0, 1.0, |l| l.t("look-border")),
    f("_RimShadeBlur", 1.0, 0.0, 1.0, |l| l.t("look-blur")),
    p3("_RimShadeFresnelPower", 1.0, 0.01, 50.0, |l| {
        l.t("look-fresnel-power")
    }),
];

const EMISSION: &[Prop] = &[
    t("_UseEmission", 0.0, |l| l.t("look-emission")),
    c("_EmissionColor", [1.0, 1.0, 1.0, 1.0], true, |l| {
        l.t("look-color-2")
    }),
    v("_EmissionMap_ST", [1.0, 1.0, 0.0, 0.0]),
    v("_EmissionMap_ScrollRotate", [0.0; 4]),
    e("_EmissionMap_UVMode", 0.0, EMISSION_UV, |l| {
        l.t("look-uv-mode")
    }),
    f("_EmissionMainStrength", 0.0, 0.0, 1.0, |l| {
        l.t("look-main-color-power")
    }),
    f("_EmissionBlend", 1.0, 0.0, 1.0, |l| l.t("look-blend")),
    v("_EmissionBlendMask_ST", [1.0, 1.0, 0.0, 0.0]),
    v("_EmissionBlendMask_ScrollRotate", [0.0; 4]),
    e("_EmissionBlendMode", 1.0, BLEND, |l| {
        l.t("look-blending-mode")
    }),
    f("_EmissionFluorescence", 0.0, 0.0, 1.0, |l| {
        l.t("look-fluorescence")
    }),
    t("_UseEmission2nd", 0.0, |l| l.t("look-emission-2nd")),
    c("_Emission2ndColor", [1.0, 1.0, 1.0, 1.0], true, |l| {
        l.t("look-color-2")
    }),
    v("_Emission2ndMap_ST", [1.0, 1.0, 0.0, 0.0]),
    v("_Emission2ndMap_ScrollRotate", [0.0; 4]),
    e("_Emission2ndMap_UVMode", 0.0, EMISSION_UV, |l| {
        l.t("look-uv-mode")
    }),
    f("_Emission2ndMainStrength", 0.0, 0.0, 1.0, |l| {
        l.t("look-main-color-power")
    }),
    f("_Emission2ndBlend", 1.0, 0.0, 1.0, |l| l.t("look-blend")),
    v("_Emission2ndBlendMask_ST", [1.0, 1.0, 0.0, 0.0]),
    v("_Emission2ndBlendMask_ScrollRotate", [0.0; 4]),
    e("_Emission2ndBlendMode", 1.0, BLEND, |l| {
        l.t("look-blending-mode")
    }),
    f("_Emission2ndFluorescence", 0.0, 0.0, 1.0, |l| {
        l.t("look-fluorescence")
    }),
];

const NORMAL: &[Prop] = &[
    t("_UseBumpMap", 0.0, |l| l.t("look-normal-map")),
    v("_BumpMap_ST", [1.0, 1.0, 0.0, 0.0]),
    f("_BumpScale", 1.0, -10.0, 10.0, |l| l.t("look-scale")),
    t("_UseBump2ndMap", 0.0, |l| l.t("look-normal-map-2nd")),
    v("_Bump2ndMap_ST", [1.0, 1.0, 0.0, 0.0]),
    f("_Bump2ndScale", 1.0, -10.0, 10.0, |l| l.t("look-scale")),
    e("_Bump2ndMap_UVMode", 0.0, UV4, |l| l.t("look-uv-mode")),
    t("_UseAnisotropy", 0.0, |l| l.t("look-anisotropy")),
    v("_AnisotropyTangentMap_ST", [1.0, 1.0, 0.0, 0.0]),
    f("_AnisotropyScale", 1.0, -1.0, 1.0, |l| l.t("look-scale")),
    v("_AnisotropyScaleMask_ST", [1.0, 1.0, 0.0, 0.0]),
    t("_Anisotropy2Reflection", 0.0, |l| l.t("look-reflection")),
    f("_AnisotropyTangentWidth", 1.0, 0.0, 10.0, |l| {
        l.t("look-tangent-width")
    }),
    f("_AnisotropyBitangentWidth", 1.0, 0.0, 10.0, |l| {
        l.t("look-bitangent-width")
    }),
    f("_AnisotropyShift", 0.0, -10.0, 10.0, |l| l.t("look-offset")),
    f("_AnisotropyShiftNoiseScale", 0.0, -1.0, 1.0, |l| {
        l.t("look-noise-strength")
    }),
    f("_AnisotropySpecularStrength", 1.0, 0.0, 10.0, |l| {
        l.t("look-strength")
    }),
    f("_Anisotropy2ndTangentWidth", 1.0, 0.0, 10.0, |l| {
        l.t("look-tangent-width")
    }),
    f("_Anisotropy2ndBitangentWidth", 1.0, 0.0, 10.0, |l| {
        l.t("look-bitangent-width")
    }),
    f("_Anisotropy2ndShift", 0.0, -10.0, 10.0, |l| {
        l.t("look-offset")
    }),
    f("_Anisotropy2ndShiftNoiseScale", 0.0, -1.0, 1.0, |l| {
        l.t("look-noise-strength")
    }),
    f("_Anisotropy2ndSpecularStrength", 0.0, 0.0, 10.0, |l| {
        l.t("look-strength")
    }),
    v("_AnisotropyShiftNoiseMask_ST", [1.0, 1.0, 0.0, 0.0]),
    t("_Anisotropy2MatCap", 0.0, |l| l.t("look-matcap")),
    t("_Anisotropy2MatCap2nd", 0.0, |l| l.t("look-matcap-2nd")),
];

const BACKLIGHT: &[Prop] = &[
    t("_UseBacklight", 0.0, |l| l.t("look-backlight")),
    c("_BacklightColor", [0.85, 0.8, 0.7, 1.0], true, |l| {
        l.t("look-color-2")
    }),
    v("_BacklightColorTex_ST", [1.0, 1.0, 0.0, 0.0]),
    f("_BacklightMainStrength", 0.0, 0.0, 1.0, |l| {
        l.t("look-main-color-power")
    }),
    t("_BacklightReceiveShadow", 1.0, |l| {
        l.t("look-receive-shadow")
    }),
    t("_BacklightBackfaceMask", 1.0, |l| l.t("look-backface-mask")),
    f("_BacklightNormalStrength", 1.0, 0.0, 1.0, |l| {
        l.t("look-normal-map-strength")
    }),
    f("_BacklightBorder", 0.35, 0.0, 1.0, |l| l.t("look-border")),
    f("_BacklightBlur", 0.05, 0.0, 1.0, |l| l.t("look-blur")),
    n("_BacklightDirectivity", 5.0, 0.0, 20.0, |l| {
        l.t("look-directivity")
    }),
    f("_BacklightViewStrength", 1.0, 0.0, 1.0, |l| {
        l.t("look-view-direction-strength")
    }),
];

const REFLECTION: &[Prop] = &[
    t("_UseReflection", 0.0, |l| l.t("look-reflection")),
    f("_Smoothness", 1.0, 0.0, 1.0, |l| l.t("look-smoothness")),
    v("_SmoothnessTex_ST", [1.0, 1.0, 0.0, 0.0]),
    f("_GSAAStrength", 0.0, 0.0, 1.0, |l| l.t("look-gsaa")),
    f("_Metallic", 0.0, 0.0, 1.0, |l| l.t("look-metallic")),
    v("_MetallicGlossMap_ST", [1.0, 1.0, 0.0, 0.0]),
    c("_ReflectionColor", [1.0; 4], true, |l| l.t("look-color-2")),
    v("_ReflectionColorTex_ST", [1.0, 1.0, 0.0, 0.0]),
    f("_Reflectance", 0.04, 0.0, 1.0, |l| l.t("look-reflectance")),
    t("_ApplySpecular", 1.0, |l| l.t("look-apply-specular")),
    t("_SpecularToon", 1.0, |l| l.t("look-specular-toon")),
    f("_SpecularNormalStrength", 1.0, 0.0, 1.0, |l| {
        l.t("look-normal-map-strength")
    }),
    f("_SpecularBorder", 0.5, 0.0, 1.0, |l| l.t("look-border")),
    f("_SpecularBlur", 0.0, 0.0, 1.0, |l| l.t("look-blur")),
    t("_ApplyReflection", 0.0, |l| {
        l.t("look-environment-reflections")
    }),
    f("_ReflectionNormalStrength", 1.0, 0.0, 1.0, |l| {
        l.t("look-normal-map-strength")
    }),
    t("_ReflectionApplyTransparency", 1.0, |l| {
        l.t("look-apply-transparency")
    }),
    e("_ReflectionBlendMode", 1.0, BLEND, |l| {
        l.t("look-blending-mode")
    }),
];

/// マットキャップ（1st・2nd）の同じ形の値。
macro_rules! matcap {
    ($m:literal, $label:expr) => {
        [
            t(concat!("_Use", $m), 0.0, $label),
            c(concat!("_", $m, "Color"), [1.0; 4], true, |l| {
                l.t("look-color-2")
            }),
            v(concat!("_", $m, "Tex_ST"), [1.0, 1.0, 0.0, 0.0]),
            t(concat!("_", $m, "ZRotCancel"), 1.0, |l| {
                l.t("look-z-axis-rotation-cancellation")
            }),
            t(concat!("_", $m, "Perspective"), 1.0, |l| {
                l.t("look-fix-perspective")
            }),
            f(concat!("_", $m, "MainStrength"), 0.0, 0.0, 1.0, |l| {
                l.t("look-main-color-power")
            }),
            f(concat!("_", $m, "NormalStrength"), 1.0, 0.0, 1.0, |l| {
                l.t("look-normal-map-strength")
            }),
            f(concat!("_", $m, "Blend"), 1.0, 0.0, 1.0, |l| {
                l.t("look-blend")
            }),
            v(concat!("_", $m, "BlendMask_ST"), [1.0, 1.0, 0.0, 0.0]),
            f(concat!("_", $m, "EnableLighting"), 1.0, 0.0, 1.0, |l| {
                l.t("look-enable-lighting")
            }),
            f(concat!("_", $m, "ShadowMask"), 0.0, 0.0, 1.0, |l| {
                l.t("look-shadow-mask")
            }),
            t(concat!("_", $m, "BackfaceMask"), 0.0, |l| {
                l.t("look-backface-mask")
            }),
            f(concat!("_", $m, "Lod"), 0.0, 0.0, 10.0, |l| {
                l.t("look-blur")
            }),
            e(concat!("_", $m, "BlendMode"), 1.0, BLEND, |l| {
                l.t("look-blending-mode")
            }),
            t(concat!("_", $m, "ApplyTransparency"), 1.0, |l| {
                l.t("look-apply-transparency")
            }),
            t(concat!("_", $m, "CustomNormal"), 0.0, |l| {
                l.t("look-custom-normal-map")
            }),
            v(concat!("_", $m, "BumpMap_ST"), [1.0, 1.0, 0.0, 0.0]),
            f(concat!("_", $m, "BumpScale"), 1.0, -10.0, 10.0, |l| {
                l.t("look-scale")
            }),
        ]
    };
}

const MATCAP1: [Prop; 18] = matcap!("MatCap", |l| l.t("look-matcap"));
const MATCAP2: [Prop; 18] = matcap!("MatCap2nd", |l| l.t("look-matcap-2nd"));

const RIM: &[Prop] = &[
    t("_UseRim", 0.0, |l| l.t("look-rim-light")),
    c("_RimColor", [0.66, 0.5, 0.48, 1.0], true, |l| {
        l.t("look-color-2")
    }),
    v("_RimColorTex_ST", [1.0, 1.0, 0.0, 0.0]),
    f("_RimMainStrength", 0.0, 0.0, 1.0, |l| {
        l.t("look-main-color-power")
    }),
    f("_RimEnableLighting", 1.0, 0.0, 1.0, |l| {
        l.t("look-enable-lighting")
    }),
    f("_RimShadowMask", 0.5, 0.0, 1.0, |l| l.t("look-shadow-mask")),
    t("_RimBackfaceMask", 1.0, |l| l.t("look-backface-mask")),
    t("_RimApplyTransparency", 1.0, |l| {
        l.t("look-apply-transparency")
    }),
    e("_RimBlendMode", 1.0, BLEND, |l| l.t("look-blending-mode")),
    f("_RimDirStrength", 0.0, 0.0, 1.0, |l| {
        l.t("look-light-direction-strength")
    }),
    f("_RimDirRange", 0.0, -1.0, 1.0, |l| {
        l.t("look-direct-light-width")
    }),
    f("_RimBorder", 0.5, 0.0, 1.0, |l| l.t("look-border")),
    f("_RimBlur", 0.65, 0.0, 1.0, |l| l.t("look-blur")),
    f("_RimIndirRange", 0.0, -1.0, 1.0, |l| {
        l.t("look-indirect-light-width")
    }),
    c("_RimIndirColor", [1.0, 1.0, 1.0, 1.0], true, |l| {
        l.t("look-color-2")
    }),
    f("_RimIndirBorder", 0.5, 0.0, 1.0, |l| l.t("look-border")),
    f("_RimIndirBlur", 0.1, 0.0, 1.0, |l| l.t("look-blur")),
    f("_RimNormalStrength", 1.0, 0.0, 1.0, |l| {
        l.t("look-normal-map-strength")
    }),
    p3("_RimFresnelPower", 3.5, 0.01, 50.0, |l| {
        l.t("look-fresnel-power")
    }),
];

const GLITTER: &[Prop] = &[
    t("_UseGlitter", 0.0, |l| l.t("look-glitter")),
    e("_GlitterUVMode", 0.0, UV2, |l| l.t("look-uv-mode")),
    c("_GlitterColor", [1.0; 4], true, |l| l.t("look-color-2")),
    v("_GlitterColorTex_ST", [1.0, 1.0, 0.0, 0.0]),
    e("_GlitterColorTex_UVMode", 0.0, UV4, |l| l.t("look-uv-mode")),
    f("_GlitterMainStrength", 0.0, 0.0, 1.0, |l| {
        l.t("look-main-color-power")
    }),
    f("_GlitterEnableLighting", 1.0, 0.0, 1.0, |l| {
        l.t("look-enable-lighting")
    }),
    f("_GlitterShadowMask", 0.0, 0.0, 1.0, |l| {
        l.t("look-shadow-mask")
    }),
    t("_GlitterBackfaceMask", 0.0, |l| l.t("look-backface-mask")),
    t("_GlitterApplyTransparency", 1.0, |l| {
        l.t("look-apply-transparency")
    }),
    v("_GlitterParams1", [256.0, 256.0, 0.16, 50.0]),
    f("_GlitterScaleRandomize", 0.0, 0.0, 1.0, |l| {
        l.t("look-randomize-size")
    }),
    n("_GlitterSensitivity", 0.25, 0.25, 100.0, |l| {
        l.t("look-sensitivity")
    }),
    v("_GlitterParams2", [0.25, 0.0, 0.0, 0.0]),
    f("_GlitterNormalStrength", 1.0, 0.0, 1.0, |l| {
        l.t("look-normal-map-strength")
    }),
    n("_GlitterPostContrast", 1.0, 0.0, 10.0, |l| {
        l.t("look-post-contrast")
    }),
];

const OUTLINE: &[Prop] = &[
    c("_OutlineColor", [0.6, 0.56, 0.73, 1.0], true, |l| {
        l.t("look-color-2")
    }),
    v("_OutlineTex_ST", [1.0, 1.0, 0.0, 0.0]),
    v("_OutlineTex_ScrollRotate", [0.0; 4]),
    v("_OutlineTexHSVG", [0.0, 1.0, 1.0, 1.0]),
    c("_OutlineLitColor", [1.0, 0.2, 0.0, 0.0], true, |l| {
        l.t("look-color-2")
    }),
    t("_OutlineLitApplyTex", 0.0, |l| {
        l.t("look-get-color-from-main")
    }),
    n("_OutlineLitScale", 10.0, -20.0, 20.0, |l| l.t("look-scale")),
    n("_OutlineLitOffset", -8.0, -20.0, 20.0, |l| {
        l.t("look-offset")
    }),
    t("_OutlineLitShadowReceive", 0.0, |l| {
        l.t("look-receive-shadow")
    }),
    f("_OutlineEnableLighting", 1.0, 0.0, 1.0, |l| {
        l.t("look-enable-lighting")
    }),
    f("_OutlineWidth", 0.08, 0.0, 1.0, |l| l.t("look-mask-width")),
    f("_OutlineFixWidth", 0.5, 0.0, 1.0, |l| {
        l.t("look-fix-width-by-distance")
    }),
    e("_OutlineVertexR2Width", 0.0, OUTLINE_VERTEX, |l| {
        l.t("look-vertex-color")
    }),
    t("_OutlineDeleteMesh", 0.0, |l| {
        l.t("look-remove-zero-width-vertices")
    }),
    n("_OutlineZBias", 0.0, -1.0, 1.0, |l| l.t("look-z-bias")),
];

const DISTANCE_FADE: &[Prop] = &[
    c("_DistanceFadeColor", [0.0, 0.0, 0.0, 1.0], true, |l| {
        l.t("look-color-2")
    }),
    v("_DistanceFade", [0.1, 0.01, 0.0, 0.0]),
    e("_DistanceFadeMode", 0.0, DISTANCE_FADE_MODE, |l| {
        l.t("look-mode")
    }),
    c("_DistanceFadeRimColor", [0.0; 4], true, |l| {
        l.t("look-color-2")
    }),
    p3("_DistanceFadeRimFresnelPower", 5.0, 0.01, 50.0, |l| {
        l.t("look-fresnel-power")
    }),
];

/// 節ごとのプロパティ（インスペクターの節の並び。既定に戻す単位）。
#[doc(hidden)]
pub const GROUPS: &[(Section, &[Prop])] = &[
    (Section::Base, BASE),
    (Section::Lighting, LIGHTING),
    (Section::Uv, UV),
    (Section::Main, MAIN),
    (Section::Main, &MAIN2ND),
    (Section::Main, &MAIN3RD),
    (Section::Shadow, SHADOW),
    (Section::RimShade, RIM_SHADE),
    (Section::Emission, EMISSION),
    (Section::Normal, NORMAL),
    (Section::Backlight, BACKLIGHT),
    (Section::Reflection, REFLECTION),
    (Section::MatCap, &MATCAP1),
    (Section::MatCap, &MATCAP2),
    (Section::Rim, RIM),
    (Section::Glitter, GLITTER),
    (Section::Outline, OUTLINE),
    (Section::DistanceFade, DISTANCE_FADE),
];

/// 再現するプロパティの全部（節の並び）。
pub fn props() -> impl Iterator<Item = &'static Prop> {
    GROUPS.iter().flat_map(|(_, p)| p.iter())
}

/// 節のプロパティの名前（既定に戻すと設定から外す名前）。影色への環境光影響度は、インスペクターと同じくライティングの節と影設定の
/// 両方に出るが、値の持ち主はライティングの節。
pub fn section_props(section: Section) -> impl Iterator<Item = &'static str> {
    GROUPS
        .iter()
        .filter(move |(s, _)| *s == section)
        .flat_map(|(_, p)| p.iter().map(|p| p.name))
}

/// Unity の `[HDR]` の色（Unity はマテリアルの値をリニアのまま渡す。ほかの色はガンマの値を sRGB → リニアにして渡す）。lilToon では
/// 発光の色の 2 つ（`[lilHDR]` だけの色は普通の色と同じ）。
pub fn is_linear_color(name: &str) -> bool {
    matches!(name, "_EmissionColor" | "_Emission2ndColor")
}

/// プロパティの表から名前で（無ければ None）。
pub fn prop(name: &str) -> Option<&'static Prop> {
    props().find(|p| p.name == name)
}

/// プロパティの値（設定に無ければ既定）。4 つの値（数は x）。表に無い名前は 0。
pub fn value(look: &MaterialLook, name: &str) -> [f32; 4] {
    let default = prop(name).map_or([0.0; 4], |p| p.default);
    look.vec4(name, default)
}

/// プロパティの数の値（設定に無ければ既定）。
pub fn number(look: &MaterialLook, name: &str) -> f32 {
    value(look, name)[0]
}

/// 入切のプロパティが入か。
pub fn on(look: &MaterialLook, name: &str) -> bool {
    number(look, name) > 0.5
}

/// テクスチャのスロットの既定（Unity の `"white"`・`"black"`・`"bump"`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotDefault {
    White,
    Black,
    Bump,
}

impl SlotDefault {
    /// 既定の RGBA（Unity の既定のテクスチャの値。`"bump"` は `Texture2D.normalTexture` と同じ (127, 127, 255, 255) / 255: 法線は
    /// ほぼ平らで、XY がわずかに負。異方性反射の接線のマップを割り当てないと、lilToon はこのわずかな傾きから接線を斜めに作る）。
    pub fn rgba(self) -> [f32; 4] {
        match self {
            SlotDefault::White => [1.0; 4],
            SlotDefault::Black => [0.0; 4],
            SlotDefault::Bump => [127.0 / 255.0, 127.0 / 255.0, 1.0, 1.0],
        }
    }
}

/// スロットの読み方（書き出しの詰め方と、割り当ての候補）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotUse {
    /// 色（sRGB のチャンネル。RGBA）。
    Color,
    /// マスク（スカラー。R、または RGB の成分ごとに意味がある）。
    Mask,
    /// 法線。
    Normal,
    /// 絵（マットキャップ。プロジェクトの画像）。
    Image,
}

/// テクスチャのスロット。
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub name: &'static str,
    pub default: SlotDefault,
    pub usage: SlotUse,
    pub label: Label,
    /// 書き出しのファイルの名前の末尾（`<名前>_<末尾>.png`）。
    pub suffix: &'static str,
}

impl Slot {
    pub fn label(&self, lang: Lang) -> &'static str {
        self.label.get(lang)
    }
}

const fn s(
    name: &'static str,
    default: SlotDefault,
    usage: SlotUse,
    label: fn(Lang) -> &'static str,
    suffix: &'static str,
) -> Slot {
    Slot {
        name,
        default,
        usage,
        label: Label::Text(label),
        suffix,
    }
}

/// 再現するスロット（シェーダーへ渡す番号の順。`shaders/liltoon.wgsl` の `SLOT_*` と同じ並び）。並びは Live Link で受けた絵を
/// 3D ビューに持つ順（先の 16 枚）でもあるので、足すスロットは後ろに足す。
pub const SLOTS: &[Slot] = &[
    s(
        "_MainTex",
        SlotDefault::White,
        SlotUse::Color,
        |l| l.t("look-main-color"),
        "Main",
    ),
    s(
        "_MainColorAdjustMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-color-adjust-mask"),
        "MainAdjustMask",
    ),
    s(
        "_AlphaMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-alpha-mask"),
        "AlphaMask",
    ),
    s(
        "_BumpMap",
        SlotDefault::Bump,
        SlotUse::Normal,
        |l| l.t("look-normal-map"),
        "Normal",
    ),
    s(
        "_ShadowStrengthMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-shadow-strength-mask"),
        "ShadowStrengthMask",
    ),
    s(
        "_ShadowBorderMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-ao-map"),
        "ShadowBorderMask",
    ),
    s(
        "_ShadowBlurMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-blur-mask"),
        "ShadowBlurMask",
    ),
    s(
        "_ShadowColorTex",
        SlotDefault::Black,
        SlotUse::Color,
        |l| l.t("look-1st-shadow-color"),
        "ShadowColor",
    ),
    s(
        "_Shadow2ndColorTex",
        SlotDefault::Black,
        SlotUse::Color,
        |l| l.t("look-2nd-shadow-color"),
        "Shadow2ndColor",
    ),
    s(
        "_Shadow3rdColorTex",
        SlotDefault::Black,
        SlotUse::Color,
        |l| l.t("look-3rd-shadow-color"),
        "Shadow3rdColor",
    ),
    s(
        "_EmissionMap",
        SlotDefault::White,
        SlotUse::Color,
        |l| l.t("look-emission"),
        "Emission",
    ),
    s(
        "_EmissionBlendMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-emission-mask"),
        "EmissionMask",
    ),
    s(
        "_Emission2ndMap",
        SlotDefault::White,
        SlotUse::Color,
        |l| l.t("look-emission-2nd"),
        "Emission2nd",
    ),
    s(
        "_Emission2ndBlendMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-emission-2nd-mask"),
        "Emission2ndMask",
    ),
    s(
        "_MatCapTex",
        SlotDefault::White,
        SlotUse::Image,
        |l| l.t("look-matcap"),
        "MatCap",
    ),
    s(
        "_MatCapBlendMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-matcap-mask"),
        "MatCapMask",
    ),
    s(
        "_MatCap2ndTex",
        SlotDefault::White,
        SlotUse::Image,
        |l| l.t("look-matcap-2nd"),
        "MatCap2nd",
    ),
    s(
        "_MatCap2ndBlendMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-matcap-2nd-mask"),
        "MatCap2ndMask",
    ),
    s(
        "_RimColorTex",
        SlotDefault::White,
        SlotUse::Color,
        |l| l.t("look-rim-light-color"),
        "RimColor",
    ),
    s(
        "_OutlineTex",
        SlotDefault::White,
        SlotUse::Color,
        |l| l.t("look-outline-color"),
        "OutlineColor",
    ),
    s(
        "_OutlineWidthMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-outline-width"),
        "OutlineWidth",
    ),
    s(
        "_Main2ndTex",
        SlotDefault::White,
        SlotUse::Color,
        |l| l.t("look-main-color-2nd"),
        "Main2nd",
    ),
    s(
        "_Main2ndBlendMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-main-color-2nd-mask"),
        "Main2ndMask",
    ),
    s(
        "_Main3rdTex",
        SlotDefault::White,
        SlotUse::Color,
        |l| l.t("look-main-color-3rd"),
        "Main3rd",
    ),
    s(
        "_Main3rdBlendMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-main-color-3rd-mask"),
        "Main3rdMask",
    ),
    s(
        "_Bump2ndMap",
        SlotDefault::Bump,
        SlotUse::Normal,
        |l| l.t("look-normal-map-2nd"),
        "Normal2nd",
    ),
    s(
        "_Bump2ndScaleMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-normal-map-2nd-mask"),
        "Normal2ndMask",
    ),
    s(
        "_RimShadeMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-rimshade-mask"),
        "RimShadeMask",
    ),
    s(
        "_BacklightColorTex",
        SlotDefault::White,
        SlotUse::Color,
        |l| l.t("look-backlight-color"),
        "BacklightColor",
    ),
    s(
        "_SmoothnessTex",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-smoothness"),
        "Smoothness",
    ),
    s(
        "_MetallicGlossMap",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-metallic"),
        "Metallic",
    ),
    s(
        "_ReflectionColorTex",
        SlotDefault::White,
        SlotUse::Color,
        |l| l.t("look-reflection-color"),
        "ReflectionColor",
    ),
    s(
        "_GlitterColorTex",
        SlotDefault::White,
        SlotUse::Color,
        |l| l.t("look-glitter-color"),
        "GlitterColor",
    ),
    s(
        "_AnisotropyTangentMap",
        SlotDefault::Bump,
        SlotUse::Normal,
        |l| l.t("look-anisotropy-tangent-map"),
        "AnisotropyTangent",
    ),
    s(
        "_AnisotropyScaleMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-anisotropy-mask"),
        "AnisotropyMask",
    ),
    s(
        "_AnisotropyShiftNoiseMask",
        SlotDefault::White,
        SlotUse::Mask,
        |l| l.t("look-anisotropy-noise"),
        "AnisotropyNoise",
    ),
    s(
        "_MatCapBumpMap",
        SlotDefault::Bump,
        SlotUse::Normal,
        |l| l.t("look-matcap-normal-map"),
        "MatCapNormal",
    ),
    s(
        "_MatCap2ndBumpMap",
        SlotDefault::Bump,
        SlotUse::Normal,
        |l| l.t("look-matcap-2nd-normal-map"),
        "MatCap2ndNormal",
    ),
];

/// スロットの番号（シェーダーの並び）。
pub fn slot_index(name: &str) -> Option<usize> {
    SLOTS.iter().position(|s| s.name == name)
}

pub fn slot(name: &str) -> Option<&'static Slot> {
    SLOTS.iter().find(|s| s.name == name)
}

/// 後から足したスロット（`SLOTS` の 22 番目から）を読む機能: 機能の入切のプロパティと、その機能が読むスロット。Unity のパッケージの
/// Live Link が送るスロットの一覧（`LiveLinkMaterialValues.Slots`）がこれらのスロットを知らない版でも機能の入切と値は届くので、受けた
/// 見た目は、スロットが知らされた機能だけを描く（`look::link::received_look`）。割り当ても絵も無いスロットは既定（白）で読むので、
/// 知らないまま描くと、Unity でデカールを置いたメインカラー 2nd が全面に重なる。
pub const FEATURES_OF_LATER_SLOTS: &[(&str, &[&str])] = &[
    ("_UseMain2ndTex", &["_Main2ndTex", "_Main2ndBlendMask"]),
    ("_UseMain3rdTex", &["_Main3rdTex", "_Main3rdBlendMask"]),
    ("_UseBump2ndMap", &["_Bump2ndMap", "_Bump2ndScaleMask"]),
    ("_UseRimShade", &["_RimShadeMask"]),
    ("_UseBacklight", &["_BacklightColorTex"]),
    (
        "_UseReflection",
        &["_SmoothnessTex", "_MetallicGlossMap", "_ReflectionColorTex"],
    ),
    ("_UseGlitter", &["_GlitterColorTex"]),
    (
        "_UseAnisotropy",
        &[
            "_AnisotropyTangentMap",
            "_AnisotropyScaleMask",
            "_AnisotropyShiftNoiseMask",
        ],
    ),
    ("_MatCapCustomNormal", &["_MatCapBumpMap"]),
    ("_MatCap2ndCustomNormal", &["_MatCap2ndBumpMap"]),
];

/// 描画モード。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RenderMode {
    Opaque,
    Cutout,
    Transparent,
}

impl RenderMode {
    pub const ALL: [RenderMode; 3] = [
        RenderMode::Opaque,
        RenderMode::Cutout,
        RenderMode::Transparent,
    ];

    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            RenderMode::Opaque => lang.t("look-opaque"),
            RenderMode::Cutout => lang.t("look-cutout"),
            RenderMode::Transparent => lang.t("look-transparent"),
        }
    }
}

/// シェーダーの名前から分かること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderInfo {
    pub mode: RenderMode,
    pub outline: bool,
    /// このシェーダーの見た目を再現の範囲で描けるか（Lite・テッセレーション・ファー・宝石・屈折・知らない名前は false。近い描き方で描く）。
    pub exact: bool,
}

/// シェーダーの名前を読む（lilToon 2.3 の名前。マルチの版は `_TransparentMode`・`_UseOutline` の値で決める）。
pub fn shader_info(look: &MaterialLook) -> ShaderInfo {
    let name = look.shader_name();
    let base = name
        .strip_prefix("Hidden/")
        .or_else(|| name.strip_prefix("_lil/"))
        .unwrap_or(name);
    if base == "lilToonMulti" || base == "lilToonMultiOutline" {
        let mode = match look.float("_TransparentMode", 0.0).round() as i32 {
            1 => RenderMode::Cutout,
            2 => RenderMode::Transparent,
            _ => RenderMode::Opaque,
        };
        let exact = matches!(look.float("_TransparentMode", 0.0).round() as i32, 0..=2);
        return ShaderInfo {
            mode,
            outline: base.ends_with("Outline"),
            exact,
        };
    }
    let Some(rest) = base.strip_prefix("lilToon") else {
        return ShaderInfo {
            mode: RenderMode::Opaque,
            outline: false,
            exact: false,
        };
    };
    let outline = rest.ends_with("Outline");
    let rest = rest.strip_suffix("Outline").unwrap_or(rest);
    let (rest, variant) = match rest {
        r if r.starts_with("Lite") => (&r[4..], false),
        r if r.starts_with("Tessellation") => (&r[12..], false),
        r => (r, true),
    };
    let (mode, known) = match rest {
        "" => (RenderMode::Opaque, true),
        "Cutout" => (RenderMode::Cutout, true),
        "Transparent" | "OnePassTransparent" | "TwoPassTransparent" => {
            (RenderMode::Transparent, true)
        }
        _ => (RenderMode::Opaque, false),
    };
    ShaderInfo {
        mode,
        outline,
        exact: variant && known && rest != "TwoPassTransparent",
    }
}

/// 描画モードと輪郭線からシェーダーの名前（lilToon の通常の版）。
pub fn shader_name(mode: RenderMode, outline: bool) -> String {
    let mode = match mode {
        RenderMode::Opaque => "",
        RenderMode::Cutout => "Cutout",
        RenderMode::Transparent => "Transparent",
    };
    if mode.is_empty() && !outline {
        return LILTOON_SHADER.to_owned();
    }
    format!(
        "Hidden/lilToon{mode}{}",
        if outline { "Outline" } else { "" }
    )
}

/// テクスチャのスロットの節（インスペクターの節の並び。チャンネルの欄が、ユーザーチャンネルを部位ごとにまとめるのに使う）。
/// どのスロットもちょうど 1 つの節に入る。
pub const SLOT_SECTIONS: &[(Section, &[&str])] = &[
    (
        Section::Main,
        &[
            "_MainTex",
            "_MainColorAdjustMask",
            "_AlphaMask",
            "_Main2ndTex",
            "_Main2ndBlendMask",
            "_Main3rdTex",
            "_Main3rdBlendMask",
        ],
    ),
    (
        Section::Shadow,
        &[
            "_ShadowStrengthMask",
            "_ShadowBorderMask",
            "_ShadowBlurMask",
            "_ShadowColorTex",
            "_Shadow2ndColorTex",
            "_Shadow3rdColorTex",
        ],
    ),
    (Section::RimShade, &["_RimShadeMask"]),
    (
        Section::Emission,
        &[
            "_EmissionMap",
            "_EmissionBlendMask",
            "_Emission2ndMap",
            "_Emission2ndBlendMask",
        ],
    ),
    (
        Section::Normal,
        &[
            "_BumpMap",
            "_Bump2ndMap",
            "_Bump2ndScaleMask",
            "_AnisotropyTangentMap",
            "_AnisotropyScaleMask",
            "_AnisotropyShiftNoiseMask",
        ],
    ),
    (Section::Backlight, &["_BacklightColorTex"]),
    (
        Section::Reflection,
        &["_SmoothnessTex", "_MetallicGlossMap", "_ReflectionColorTex"],
    ),
    (
        Section::MatCap,
        &[
            "_MatCapTex",
            "_MatCapBlendMask",
            "_MatCap2ndTex",
            "_MatCap2ndBlendMask",
            "_MatCapBumpMap",
            "_MatCap2ndBumpMap",
        ],
    ),
    (Section::Rim, &["_RimColorTex"]),
    (Section::Glitter, &["_GlitterColorTex"]),
    (Section::Outline, &["_OutlineTex", "_OutlineWidthMask"]),
];

/// スロットの節。
pub fn slot_section(name: &str) -> Option<Section> {
    SLOT_SECTIONS
        .iter()
        .find(|(_, slots)| slots.contains(&name))
        .map(|(section, _)| *section)
}

/// 見た目がその節の機能を使っているか（機能の入切。メインカラーはいつも使う。輪郭線は輪郭線のシェーダー）。
pub fn section_in_use(look: &MaterialLook, section: Section) -> bool {
    let any = |names: &[&str]| names.iter().any(|n| on(look, n));
    match section {
        Section::Shadow => any(&["_UseShadow"]),
        Section::RimShade => any(&["_UseRimShade"]),
        Section::Emission => any(&["_UseEmission", "_UseEmission2nd"]),
        Section::Normal => any(&["_UseBumpMap", "_UseBump2ndMap", "_UseAnisotropy"]),
        Section::Backlight => any(&["_UseBacklight"]),
        Section::Reflection => any(&["_UseReflection"]),
        Section::MatCap => any(&["_UseMatCap", "_UseMatCap2nd"]),
        Section::Rim => any(&["_UseRim"]),
        Section::Glitter => any(&["_UseGlitter"]),
        Section::Outline => shader_info(look).outline,
        _ => true,
    }
}
