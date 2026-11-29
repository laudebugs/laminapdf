//! The appearances of a new field's widgets, drawn through the document's [`Appearances`]
//! (E8d's builders): every request is read and checked before anything is written.

use laminapdf_cos::{Dict, Name, ObjRef, Object};
use laminapdf_model::{FieldFlags, FieldKind};

use super::build::Plan;
use super::spec::FieldSpec;
use crate::annot::{AnnotColor, Appearances, FieldAppearanceRequest, FieldContent, TextAlign};
use crate::blob::BlobStore;
use crate::error::{Error, Result};

/// What every widget of the new field shows, read once: its text or rows.
pub(super) struct Drawing {
    /// A text field's or combo box's shown text, or a push button's caption.
    text: String,
    /// A list box's rows.
    rows: Vec<String>,
    /// A list box's chosen rows.
    selected: Vec<usize>,
}

impl Drawing {
    /// Reads what the widgets show and asks `appearances` whether it can draw each.
    ///
    /// # Errors
    /// `appearance-unavailable` without a generator, and the generator's refusal.
    pub(super) fn check(
        plan: &Plan<'_>,
        appearances: Option<&dyn Appearances>,
        blobs: &BlobStore,
    ) -> Result<Self> {
        let drawing = Self {
            text: match &plan.op.kind {
                FieldSpec::PushButton { caption, .. } => caption.clone(),
                _ => plan.shown.clone(),
            },
            rows: plan.options.iter().map(|(_, display)| display.clone()).collect(),
            selected: plan.selected.clone(),
        };
        let generator = appearances.ok_or(Error::AppearanceUnavailable)?;
        for i in 0..plan.op.widgets.len() {
            for on in drawing.states(plan) {
                generator.check_field(&drawing.request(plan, i, on, Some(blobs)))?;
            }
        }
        Ok(drawing)
    }

    /// The states a widget draws: on and off for a button, one drawing for anything else.
    fn states(&self, plan: &Plan<'_>) -> Vec<Option<bool>> {
        if matches!(plan.kind, FieldKind::CheckBox | FieldKind::RadioGroup) {
            vec![Some(true), Some(false)]
        } else {
            vec![None]
        }
    }

    /// The request for widget `i`; `on` is the state of a button.
    fn request<'a>(
        &'a self,
        plan: &'a Plan<'_>,
        i: usize,
        on: Option<bool>,
        blobs: Option<&'a BlobStore>,
    ) -> FieldAppearanceRequest<'a> {
        let w = &plan.op.widgets[i];
        let look = plan.look(i);
        let content = match (plan.kind, on) {
            (_, Some(on)) => FieldContent::Button {
                caption: if plan.kind == FieldKind::RadioGroup { 'l' } else { '4' },
                on,
            },
            (FieldKind::ListBox, _) => FieldContent::List {
                rows: &self.rows,
                selected: &self.selected,
                top: 0,
            },
            _ => {
                let multiline = plan.flags & FieldFlags::MULTILINE != 0;
                let password = plan.flags & FieldFlags::PASSWORD != 0;
                let comb = (plan.flags & FieldFlags::COMB != 0 && !multiline && !password)
                    .then_some(plan.max_len)
                    .flatten()
                    .filter(|n| *n > 0);
                FieldContent::Text {
                    text: &self.text,
                    multiline,
                    comb,
                    password,
                }
            }
        };
        FieldAppearanceRequest {
            rect: w.rect,
            rotation: w.rotation,
            background: look.background,
            border: look.border,
            border_width: look.border_width,
            family: plan.family,
            size: (plan.op.appearance.size > 0.0).then_some(plan.op.appearance.size),
            color: plan.op.appearance.color.unwrap_or(AnnotColor::Gray(0.0)),
            align: if plan.kind == FieldKind::PushButton {
                TextAlign::Center
            } else {
                plan.op.appearance.align
            },
            content,
            fallbacks: &plan.op.fonts,
            blobs,
            intent: plan.intent,
            embed_fonts: plan.pdfa,
        }
    }

    /// Draws widget `i`; returns its `/AP` and the fonts given by their bytes it embeds.
    ///
    /// # Errors
    /// The generator's errors and the overlay's.
    pub(super) fn write(
        &self,
        plan: &Plan<'_>,
        doc: &mut laminapdf_model::Document,
        appearances: Option<&dyn Appearances>,
        blobs: &BlobStore,
        i: usize,
    ) -> Result<(Object, Vec<ObjRef>)> {
        let generator = appearances.ok_or(Error::AppearanceUnavailable)?;
        let mut embedded = Vec::new();
        if matches!(plan.kind, FieldKind::CheckBox | FieldKind::RadioGroup) {
            // A button gains both states: its on-state and `Off`.
            let mut states = Dict::new();
            for (name, on) in [(plan.states[i].as_str(), true), ("Off", false)] {
                let request = self.request(plan, i, Some(on), Some(blobs));
                let drawn = generator.field(&mut doc.cos_mut().edit(), &request)?;
                states.insert(Name::from(name), Object::Ref(drawn.normal));
            }
            let ap: Dict = [("N", Object::Dict(states))].into_iter().collect();
            return Ok((Object::Dict(ap), embedded));
        }
        let request = self.request(plan, i, None, Some(blobs));
        let drawn = generator.field(&mut doc.cos_mut().edit(), &request)?;
        for (_, font) in drawn.fonts {
            if !embedded.contains(&font) {
                embedded.push(font);
            }
        }
        let ap: Dict = [("N", Object::Ref(drawn.normal))].into_iter().collect();
        Ok((Object::Dict(ap), embedded))
    }
}
