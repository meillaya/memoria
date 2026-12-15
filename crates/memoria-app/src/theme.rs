//! Visual tokens. One neutral palette, one accent, one recording red.

use rune::Color;
use rune::tok::{self, Theme};

pub struct Pal {
    pub t: Theme,
    pub accent: Color,
    pub record: Color,
    pub sidebar: Color,
    pub selected: Color,
    pub code_bg: Color,
}

fn h(s: &str, fallback: Color) -> Color {
    rune::hex(s).unwrap_or(fallback)
}

pub fn pal(dark: bool) -> Pal {
    let t0 = tok::theme(dark);
    let mut t = t0;
    t.bg = h(if dark { "#141413" } else { "#FAFAF9" }, t0.bg);
    t.card = h(if dark { "#1C1B1A" } else { "#FFFFFF" }, t0.card);
    t.text = h(if dark { "#F5F5F4" } else { "#1C1917" }, t0.text);
    t.text_secondary = h(if dark { "#A8A29E" } else { "#57534E" }, t0.text_secondary);
    t.card_border = h(if dark { "#292524" } else { "#E7E5E4" }, t0.card_border);
    t.separator = h(if dark { "#292524" } else { "#E7E5E4" }, t0.separator);
    let accent = h(
        if dark { "#60A5FA" } else { "#2563EB" },
        tok::accent(0, dark),
    );
    let record = h(if dark { "#F87171" } else { "#B91C1C" }, t0.text);
    let sidebar = if dark {
        h("#1A1918", t0.bg)
    } else {
        h("#F5F5F4", t0.bg)
    };
    let selected = if dark {
        h("#292524", t0.card)
    } else {
        h("#E7E5E4", t0.card)
    };
    let code_bg = if dark {
        h("#0F0F0E", t0.bg)
    } else {
        h("#F5F5F4", t0.bg)
    };
    let _ = dark;
    Pal {
        t,
        accent,
        record,
        sidebar,
        selected,
        code_bg,
    }
}
