//! The dictation HUD overlay: a compact pill with a state dot, label, and timer.
//! The overlay surface is non-activating and click-through by default.

use rune::tok::{self, radius, type_};
use rune::{Cx, El, col, el, row, text};

use crate::theme::pal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudKind {
    Recording,
    Busy,
    Done,
    Error,
}

#[derive(Debug, Clone)]
pub struct HudState {
    pub kind: HudKind,
    pub label: String,
    pub elapsed_secs: u64,
    /// Normalized 0..1 input level for the meter.
    pub level: f32,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            kind: HudKind::Done,
            label: String::new(),
            elapsed_secs: 0,
            level: 0.0,
        }
    }
}

pub fn view(h: &HudState, cx: &mut Cx<HudState>) -> El {
    let p = pal(cx.system_dark());
    let t = p.t;
    let dot = match h.kind {
        HudKind::Recording => p.record,
        HudKind::Busy => p.accent,
        HudKind::Done => p.accent,
        HudKind::Error => p.record,
    };
    let mut pill = row()
        .key("pill")
        .h(36.0)
        .px(14.0)
        .gap(8.0)
        .center()
        .radius(18.0)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(el().key("dot").size(8.0, 8.0).radius(4.0).fill(dot))
        .child(text(&h.label).key("label").font(type_::LABEL).color(t.text));
    if h.kind == HudKind::Recording {
        let weights = [0.35f32, 0.7, 1.0, 0.75, 0.45];
        let mut bars = row().key("meter").gap(2.0).center_y().h(16.0);
        for w in weights {
            let px = (3.0 + 13.0 * (h.level * w).sqrt()).clamp(3.0, 16.0);
            bars = bars.child(el().size(2.5, px).radius(1.25).fill(t.text_secondary));
        }
        pill = pill.child(bars).child(
            text(format!(
                "{}:{:02}",
                h.elapsed_secs / 60,
                h.elapsed_secs % 60
            ))
            .key("timer")
            .font(type_::LABEL)
            .color(t.text_secondary),
        );
    }
    col().key("hud").w_full().h_full().center().child(pill)
}

/// Snapshot scene helper for headless tests.
pub fn demo() -> HudState {
    HudState {
        kind: HudKind::Recording,
        label: crate::copy::HUD_LISTENING.into(),
        elapsed_secs: 3,
        level: 0.55,
    }
}

#[allow(dead_code)]
fn _theme_is_linked() {
    let _ = tok::theme(false);
    let _ = radius::LG;
}
