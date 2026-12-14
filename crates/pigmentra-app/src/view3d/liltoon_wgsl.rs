//! lilToon の再現のシェーダーの元（`shaders/liltoon/` の部品を、この順につないだもの）。`render.rs` が `shaders/scene.wgsl` の後ろに
//! つないで 1 つのモジュールにする（一様バッファ・束ね・色の変換・影は scene.wgsl のもの）。部品はどの順でも WGSL として同じ意味だが、
//! 説明の頭（`head.wgsl`）を先頭に、宣言は使う所より前に置く順にしてある。部品の 1 行目は出どころ（`// 出どころ: …`）。

/// つないだ元。
pub const SOURCE: &str = concat!(
    include_str!("shaders/liltoon/head.wgsl"),
    include_str!("shaders/liltoon/bindings.wgsl"),
    include_str!("shaders/liltoon/pipeline.wgsl"),
    include_str!("shaders/liltoon/params.wgsl"),
    include_str!("shaders/liltoon/slots.wgsl"),
    include_str!("shaders/liltoon/functions.wgsl"),
    include_str!("shaders/liltoon/light.wgsl"),
    include_str!("shaders/liltoon/output.wgsl"),
    include_str!("shaders/liltoon/layers.wgsl"),
    include_str!("shaders/liltoon/glitter.wgsl"),
    include_str!("shaders/liltoon/surface.wgsl"),
    include_str!("shaders/liltoon/distance_fade.wgsl"),
    include_str!("shaders/liltoon/outline.wgsl"),
    include_str!("shaders/liltoon/view.wgsl"),
);

