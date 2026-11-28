//! The inspector displays one chronological snapshot of the coupled experiment.
use std::{f64::consts::TAU, fmt::Write};
use stirling_lesson::i18n::{decimal, message, tr};
use stirling_lesson::{
    catalog::{Part, catalog},
    playback::{InspectorView, RenderRequest},
};
mod diagrams;
mod formula_panel;
mod graph;
mod live_plot;
pub use formula_panel::{inspector_svg, legend_html, overview_legend};
const BG: &str = "#161616";
const BORDER: &str = "#454545";
const TEXT: &str = "#f4f4f4";
const MUTED: &str = "#c6c6c6";
const BLUE: &str = "#78a9ff";
const TEAL: &str = "#3ddbd9";
const RED: &str = "#ff8389";
const PURPLE: &str = "#be95ff";
const ORANGE: &str = "#ff832b";
const YELLOW: &str = "#f1c21b";

#[derive(Clone, Copy)]
struct BoxArea {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// Format a sample in its displayed chart units, preserving small signals.
pub fn sample_label(value: f64, unit: &str) -> String {
    format!("{} {unit}", graph::number(value))
}

fn reader_font(req: &RenderRequest) -> f64 {
    (14. * 660. / f64::from(req.panel_width.max(1))).clamp(14., 31.)
}

fn esc(s: &str) -> std::borrow::Cow<'_, str> {
    if !s.contains(['&', '<', '>', '"', '\'']) {
        return s.into();
    }
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
        .into()
}

fn text(out: &mut String, x: f64, y: f64, size: f64, color: &str, label: &str, bold: bool) {
    write!(out,"<text x='{x:.2}' y='{y:.2}' font-size='{size:.2}' fill='{color}' font-weight='{}'>{}</text>",
        if bold {600} else {400},esc(label)).unwrap();
}

fn end_text(out: &mut String, x: f64, y: f64, size: f64, label: &str) {
    write!(out,"<text x='{x:.2}' y='{y:.2}' text-anchor='end' font-size='{size:.2}' fill='{MUTED}'>{}</text>",esc(label)).unwrap();
}

fn centered(out: &mut String, x: f64, y: f64, size: f64, color: &str, label: &str) {
    write!(out,"<text x='{x:.2}' y='{y:.2}' text-anchor='middle' font-size='{size:.2}' fill='{color}'>{}</text>",esc(label)).unwrap();
}

fn line(out: &mut String, a: (f64, f64), b: (f64, f64), color: &str, width: f64, opacity: f64) {
    write!(out,"<path d='M {:.2} {:.2} L {:.2} {:.2}' fill='none' stroke='{color}' stroke-width='{width:.2}' opacity='{opacity:.2}'/>",a.0,a.1,b.0,b.1).unwrap();
}

fn circle(out: &mut String, x: f64, y: f64, r: f64, fill: &str, stroke: &str, width: f64) {
    write!(out,"<circle cx='{x:.2}' cy='{y:.2}' r='{r:.2}' fill='{fill}' stroke='{stroke}' stroke-width='{width:.2}'/>").unwrap();
}

fn rect(out: &mut String, area: BoxArea, fill: &str, stroke: &str, radius: f64) {
    write!(out,"<rect x='{:.2}' y='{:.2}' width='{:.2}' height='{:.2}' rx='{radius:.2}' fill='{fill}' stroke='{stroke}' stroke-width='.8'/>",area.x,area.y,area.w,area.h).unwrap();
}

fn wrap(s: &str, max: usize) -> Vec<String> {
    let mut result = Vec::new();
    let mut row = String::new();
    for word in s.split_whitespace() {
        if !row.is_empty() && row.chars().count() + 1 + word.chars().count() > max {
            result.push(row);
            row = String::new();
        }
        if !row.is_empty() {
            row.push(' ');
        }
        row.push_str(word);
    }
    if !row.is_empty() {
        result.push(row);
    }
    result
}

/// Renderiza os subscritos/sobrescritos do catálogo sem TeX/MathJax em execução.
fn math_tspans(source: &str) -> String {
    let mut out = String::new();
    let mut plain = String::new();
    let chars: Vec<char> = source.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if (chars[i] == '_' || chars[i] == '^') && chars.get(i + 1) == Some(&'{') {
            out.push_str(&esc(&plain));
            plain.clear();
            let shift = if chars[i] == '_' { "sub" } else { "super" };
            i += 2;
            let start = i;
            while i < chars.len() && chars[i] != '}' {
                i += 1;
            }
            let part: String = chars[start..i].iter().collect();
            write!(out,"<tspan baseline-shift='{shift}' font-size='72%'>{}</tspan><tspan baseline-shift='baseline' font-size='100%'></tspan>",esc(&part)).unwrap();
            if i < chars.len() {
                i += 1;
            }
        } else {
            plain.push(chars[i]);
            i += 1;
        }
    }
    out.push_str(&esc(&plain));
    out
}

fn math(out: &mut String, x: f64, y: f64, size: f64, color: &str, label: &str, bold: bool) {
    let visible = label.replace("_{", "").replace("^{", "").replace('}', "");
    let estimated = visible.chars().count() as f64 * size * 0.50;
    let fitted = if estimated > 616.0 {
        size * 616.0 / estimated
    } else {
        size
    };
    write!(out,"<text x='{x:.2}' y='{y:.2}' fill='{color}' font-size='{fitted:.2}' font-weight='{}'>{}</text>",if bold{600}else{400},math_tspans(label)).unwrap();
}
