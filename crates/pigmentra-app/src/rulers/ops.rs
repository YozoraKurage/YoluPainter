//! 定規を変える操作。文書を変えるものは 1 つが 1 回の取り消し（`Document::set_rulers`・`move_rulers`・`set_snap_ruler`。新しいレイヤーに作るときは
//! `batch` でレイヤーと定規を 1 回に）。描いている間と読むだけのセットでは `Action::apply` が先に断る。

use pigmentra_core::Reason;
use pigmentra_core::{CoreError, LayerId, Ruler, RulerId, RulerKind, RulerScope, RulerSpace};

use super::{Place, RulerState};
use crate::notice::{Kind, Source};
use crate::state::AppState;

/// `Action::Ruler` の中身。
#[derive(Clone, Debug, PartialEq)]
pub enum RulerAction {
    /// 定規を選ぶ（画面だけ）。
    Select(Option<(LayerId, RulerId)>),
    /// 「定規にスナップ」「特殊定規にスナップ」の入り切り（画面だけ）。
    ToggleSnapRuler,
    ToggleSnapSpecial,
    /// 新しい定規を作る（ID は付け直す。作る先はツールの「編集レイヤーに作成」。特殊定規は印を付けて選ぶ）。
    Create(Ruler),
    /// 持ち主の一覧の同じ ID の定規を、この値に替える。`coalesce` ならドラッグ・スライダーの途中を 1 回の取り消しにまとめる。
    Replace {
        owner: LayerId,
        ruler: Ruler,
        coalesce: bool,
    },
    /// 定規を消す。
    Delete {
        owner: LayerId,
        ids: Vec<RulerId>,
    },
    /// そのレイヤーの定規の表示を全部入り切りする・表示の範囲を全部に当てる。
    SetAllVisible {
        owner: LayerId,
        visible: bool,
    },
    SetAllScope {
        owner: LayerId,
        scope: RulerScope,
    },
    /// そのレイヤーの定規を全部、別のレイヤー（グループ）へ移す。
    MoveAll {
        from: LayerId,
        to: LayerId,
    },
    /// 同じ空間で見えるほかの特殊定規の印を外して、この定規をスナップする特殊定規にする。
    MarkSnap {
        owner: LayerId,
        id: RulerId,
    },
    /// スナップする特殊定規を、見えている特殊定規の中で次へ回す（今の描いているビューの空間で）。
    SwitchSpecial,
}

impl RulerAction {
    /// 文書を変えるか（描いている間・読むだけのセットでは断る）。
    pub fn edits_document(&self) -> bool {
        !matches!(
            self,
            RulerAction::Select(_) | RulerAction::ToggleSnapRuler | RulerAction::ToggleSnapSpecial
        )
    }
}

impl AppState {
    /// 定規の操作を当てる（`Action::Ruler`）。
    pub fn ruler_action(&mut self, action: RulerAction) {
        match action {
            RulerAction::Select(selected) => {
                self.rulers.selected = selected;
                // 編集のモードでは、3D の定規を選ぶと編集のモードの選び（印・ギズモ）も同じ定規になる
                if let Some((layer, id)) = selected {
                    let is_3d = self
                        .session
                        .doc
                        .layer(layer)
                        .and_then(|l| l.rulers().iter().find(|r| r.id == id))
                        .is_some_and(|r| r.space() == RulerSpace::Model);
                    if is_3d {
                        crate::objects::select_when_editing(
                            self,
                            crate::objects::Object::Ruler { layer, id },
                        );
                    }
                }
            }
            RulerAction::ToggleSnapRuler => {
                if !self.is_stroking() {
                    self.rulers.snap_ruler = !self.rulers.snap_ruler;
                }
            }
            RulerAction::ToggleSnapSpecial => {
                if !self.is_stroking() {
                    self.rulers.snap_special = !self.rulers.snap_special;
                }
            }
            edit => {
                let before = self.session.doc.revision();
                if let Err(e) = self.ruler_edit(edit) {
                    self.notify(Kind::of_core(&e), Source::Ruler, self.lang.core_error(&e));
                }
                self.session.mark_modified_if_changed(before);
            }
        }
    }

    fn ruler_edit(&mut self, action: RulerAction) -> Result<(), CoreError> {
        match action {
            RulerAction::Create(ruler) => self.ruler_create(ruler).map(|_| ()),
            RulerAction::Replace {
                owner,
                ruler,
                coalesce,
            } => self.ruler_put(owner, ruler, coalesce),
            RulerAction::Delete { owner, ids } => {
                let mut list = self.ruler_list(owner)?;
                list.retain(|r| !ids.contains(&r.id));
                self.session.doc.set_rulers(owner, list, false)?;
                if self
                    .rulers
                    .selected
                    .is_some_and(|(o, id)| o == owner && ids.contains(&id))
                {
                    self.rulers.selected = None;
                }
                Ok(())
            }
            RulerAction::SetAllVisible { owner, visible } => {
                let mut list = self.ruler_list(owner)?;
                for r in &mut list {
                    r.visible = visible;
                }
                self.session.doc.set_rulers(owner, list, false)
            }
            RulerAction::SetAllScope { owner, scope } => {
                let mut list = self.ruler_list(owner)?;
                for r in &mut list {
                    r.scope = scope;
                    r.visible = true;
                }
                self.session.doc.set_rulers(owner, list, false)
            }
            RulerAction::MoveAll { from, to } => {
                let ids: Vec<RulerId> = self.ruler_list(from)?.iter().map(|r| r.id).collect();
                self.session.doc.move_rulers(from, to, &ids)?;
                if let Some((owner, id)) = self.rulers.selected {
                    if owner == from {
                        self.rulers.selected = Some((to, id));
                    }
                }
                Ok(())
            }
            RulerAction::MarkSnap { owner, id } => {
                self.session
                    .doc
                    .set_snap_ruler(owner, id, self.session.selected_layer)?;
                self.rulers.snap_special = true;
                Ok(())
            }
            RulerAction::SwitchSpecial => self.ruler_switch_special(),
            RulerAction::Select(_)
            | RulerAction::ToggleSnapRuler
            | RulerAction::ToggleSnapSpecial => Ok(()),
        }
    }

    /// 持ち主の一覧の同じ ID の定規を `ruler` に替える（`coalesce` ならドラッグの途中を 1 回の取り消しにまとめる）。編集のモードの G/R/S・ギズモ・端の点も
    /// 続けて変える操作として通る。
    pub fn ruler_put(
        &mut self,
        owner: LayerId,
        ruler: Ruler,
        coalesce: bool,
    ) -> Result<(), CoreError> {
        let mut list = self.ruler_list(owner)?;
        let slot = list
            .iter_mut()
            .find(|r| r.id == ruler.id)
            .ok_or(CoreError::InvalidArgument(Reason::RulerNotOnLayer))?;
        *slot = ruler;
        let before = self.session.doc.revision();
        self.session.doc.set_rulers(owner, list, coalesce)?;
        self.session.mark_modified_if_changed(before);
        Ok(())
    }

    /// レイヤーの定規の一覧の写し。
    fn ruler_list(&self, owner: LayerId) -> Result<Vec<Ruler>, CoreError> {
        Ok(self
            .session
            .doc
            .layer(owner)
            .ok_or(CoreError::LayerNotFound)?
            .rulers()
            .to_vec())
    }

    /// 新しい定規を作る。作る先は、ツールの「編集レイヤーに作成」が入なら選んでいるレイヤー（グループ）、切なら選んでいるレイヤーのすぐ上の
    /// 新しいレイヤー「定規」（レイヤーと定規で 1 回の取り消し。選んでいるレイヤーはそのまま。範囲は「同じグループの中」）。特殊定規は、描くレイヤーから見えるほかの特殊定規の
    /// 印を外して印を付け、「特殊定規にスナップ」を入れる。選んでいるレイヤーに作ったときだけ、作った定規を選ぶ。
    pub fn ruler_create(&mut self, mut ruler: Ruler) -> Result<RulerId, CoreError> {
        let Some(drawing) = self.session.selected_layer else {
            return Err(CoreError::LayerNotFound);
        };
        let on_layer = self.rulers.on_layer;
        let name = self.lang.t("rulers-ruler");
        let special = ruler.is_special();
        ruler.snap = false;
        if !on_layer {
            // 「定規」のレイヤーには描かないので、「選んでいるときだけ」では効く時が無い。下のレイヤーに描くときに効く範囲にする
            ruler.scope = RulerScope::Group;
        }
        let (owner, id) = self.session.doc.batch(|d| {
            let owner = if on_layer {
                drawing
            } else {
                d.add_layer_above(name, Some(drawing))?
            };
            ruler.id = d.new_ruler_id();
            let mut list = d
                .layer(owner)
                .ok_or(CoreError::LayerNotFound)?
                .rulers()
                .to_vec();
            list.push(ruler.clone());
            d.set_rulers(owner, list, false)?;
            if special {
                d.set_snap_ruler(owner, ruler.id, Some(drawing))?;
            }
            Ok((owner, ruler.id))
        })?;
        // 別のレイヤー（新しい「定規」）に作ったときは、選んでいるレイヤーは替えないので、その定規は選べない（つまみも出ない）
        self.rulers.selected = on_layer.then_some((owner, id));
        if special {
            self.rulers.snap_special = true;
        }
        Ok(id)
    }

    /// 「スナップする特殊定規の切り替え」の空間のビュー: ポインタが乗っているビュー、無ければ最後に描いたビュー、どちらも無ければ描ける先が 3D だけなら 3D、そうでなければ 2D。
    pub fn ruler_view_place(&self) -> Place {
        self.rulers
            .pointer_in
            .or(self.rulers.last_drew)
            .unwrap_or(if self.paints_only_in_3d() {
                Place::View3d
            } else {
                Place::Canvas
            })
    }

    /// スナップする特殊定規を、見えている特殊定規（`ruler_view_place` のビューの空間）の中で次へ回す。候補が無いときは何もしない。
    fn ruler_switch_special(&mut self) -> Result<(), CoreError> {
        let drawing = self.session.selected_layer;
        let space = self.ruler_view_place().space();
        let candidates: Vec<(LayerId, RulerId, bool)> = self
            .session
            .doc
            .special_ruler_candidates(drawing, space)
            .into_iter()
            .map(|r| (r.owner, r.ruler.id, r.ruler.snap))
            .collect();
        if candidates.is_empty() {
            return Ok(());
        }
        // 効いているもの（上のレイヤー、同じレイヤーなら後ろ）の、次の候補へ
        let current = candidates.iter().rposition(|c| c.2);
        let next = match current {
            Some(i) => (i + 1) % candidates.len(),
            None => 0,
        };
        let (owner, id, _) = candidates[next];
        self.session.doc.set_snap_ruler(owner, id, drawing)?;
        self.rulers.snap_special = true;
        Ok(())
    }
}

/// これから作る定規にツールの設定（パースの点の数、対称の線の本数と線対称）を当てる。
pub fn configure_new(state: &RulerState, mut r: Ruler) -> Ruler {
    r.two_points = state.kind == RulerKind::Perspective && state.two_points;
    if state.kind == RulerKind::Symmetry {
        r.lines = super::fit_lines(state.lines, state.line_symmetry);
        r.line_symmetry = state.line_symmetry;
    }
    r
}

/// これから作る 2D の定規（ツールの設定と、引いた 2 点）。ID は作るときに付け直す。
pub fn new_ruler(
    state: &RulerState,
    a: pigmentra_core::glam::DVec2,
    b: pigmentra_core::glam::DVec2,
) -> Ruler {
    configure_new(state, Ruler::canvas(RulerId(1), state.kind, a, b))
}

