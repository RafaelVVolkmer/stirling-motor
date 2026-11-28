use super::*;
use stirling_experiment::quantities::Quantity;

fn math_fit(out: &mut String, x: f64, y: f64, size: f64, width: f64, label: &str, color: &str) {
    math(
        out,
        x,
        y,
        size.min(width / (label.chars().count().max(1) as f64 * 0.55)),
        color,
        label,
        false,
    );
}
fn equation_row(
    out: &mut String,
    part: &Part,
    index: usize,
    y: f64,
    req: &RenderRequest,
    selected: bool,
) -> f64 {
    let relation = &part.relations[index];
    let rotation = relation.result.key == "rotation";
    let title = format!("{}. {}", index + 1, tr(&relation.title));
    let equation = if rotation {
        "θ(t) − θ₀ = ∫₀ᵗ ω(τ) dτ".into()
    } else {
        relation.expression.format(|q| q.symbol.to_owned())
    };
    let size = reader_font(req);
    let title_size = size * 1.18;
    let stacked = req.panel_width < 570 || equation.chars().count() > 31;
    let words = if stacked { 555. } else { 240. };
    let titles = wrap(&title, (words / (title_size * 0.56)) as usize);
    let effects = wrap(tr(&relation.effect), (words / (size * 0.52)) as usize);
    let leading = size * 1.45;
    let text_h = title_size * 1.3 * titles.len() as f64 + leading * effects.len() as f64;
    let h = (28. + text_h + if stacked { size * 2.35 } else { 0. }).max(98.);
    if selected {
        write!(out,"<g class='formula-choice formula-detail-equation' data-disclosure='formula' role='button' tabindex='0' aria-controls='formula-explanation' aria-description='{}' aria-expanded='{}' aria-label='{}'>",esc(&format!("{equation}. {}",tr(&relation.effect))),req.formula_expanded,esc(&message("relation.explain", &[tr(&relation.title)]))).unwrap();
    } else {
        write!(out,"<g class='formula-choice' data-formula='{index}' role='button' tabindex='0' aria-label='{}'>",esc(&message("relation.open", &[&(index+1).to_string(),tr(&relation.title)]))).unwrap();
    }
    rect(
        out,
        BoxArea {
            x: 20.,
            y,
            w: 620.,
            h,
        },
        BG,
        BORDER,
        0.,
    );
    let mut baseline = y + 14. + title_size;
    for row in titles {
        text(out, 34., baseline, title_size, TEXT, &row, true);
        baseline += title_size * 1.3;
    }
    for row in effects {
        text(out, 34., baseline, size, MUTED, &row, false);
        baseline += leading;
    }
    let (x, eq_y, space) = if stacked {
        (34., y + h - 17., 550.)
    } else {
        (291., y + h * 0.5 + 7., 295.)
    };
    if rotation {
        let em = size * 1.5;
        // Place the upper and lower integration limits on the integral sign.
        text(out, x, eq_y, em, BLUE, "θ(t) − θ₀ =", false);
        let integral = x + em * 5.45;
        text(out, integral, eq_y + em * 0.16, em * 1.55, BLUE, "∫", false);
        text(
            out,
            integral + em * 0.67,
            eq_y - em * 0.96,
            em * 0.51,
            BLUE,
            "t",
            false,
        );
        text(
            out,
            integral - em * 0.15,
            eq_y + em * 0.48,
            em * 0.51,
            BLUE,
            "0",
            false,
        );
        text(out, integral + em * 0.98, eq_y, em, BLUE, "ω(τ) dτ", false);
    } else {
        math_fit(out, x, eq_y, size * 1.5, space, &equation, BLUE);
    }
    let turn = if !selected {
        -90
    } else if req.formula_expanded {
        180
    } else {
        0
    };
    write!(out,"<path aria-hidden='true' data-carbon-icon='chevron--down' transform='translate(615 {}) rotate({turn}) scale({})' d='m-6 -3 6 6 6 -6' fill='none' stroke='{TEXT}' stroke-width='1.6'/></g>",y+h/2.,size/14.).unwrap();
    if !selected {
        return h;
    }
    // Keep the disclosure and its target mounted while the plots update.
    write!(
        out,
        "<g id='formula-explanation' display='{}'>",
        if req.formula_expanded {
            "inline"
        } else {
            "none"
        }
    )
    .unwrap();
    let mut paragraphs = Vec::new();
    if rotation {
        paragraphs.push(tr("relation.flywheel.rotation.explain").into());
        paragraphs.push(tr("relation.flywheel.rotation.symbols").into());
    } else {
        let mut seen = Vec::new();
        for q in relation.expression.quantities() {
            if !seen.contains(&q.key) {
                paragraphs.push(format!("{} · {} ({})", q.symbol, tr(q.label_key), q.unit));
                seen.push(q.key);
            }
        }
    }
    let mut body = String::new();
    let mut dy = 12.;
    for paragraph in &paragraphs {
        for line in wrap(paragraph, (585. / (size * 0.54)) as usize) {
            text(&mut body, 34., y + h + dy + size, size, TEXT, &line, false);
            dy += leading;
        }
        dy += if rotation { 9. } else { 2. };
    }
    rect(
        out,
        BoxArea {
            x: 20.,
            y: y + h,
            w: 620.,
            h: dy,
        },
        BG,
        BORDER,
        0.,
    );
    out.push_str(&body);
    out.push_str("</g>");
    h + if req.formula_expanded { dy } else { 0. }
}
/// Explain the physical symbols shown on the engine overview.
pub fn overview_legend() -> String {
    let mut html = String::new();
    for (symbol, key) in [
        ("ω", "legend.speed"),
        ("p", "legend.pressure"),
        ("V", "legend.volume"),
        ("K, °C", "legend.temperature"),
    ] {
        write!(html, "<dt>{symbol}</dt><dd>{}</dd>", esc(tr(key))).unwrap();
    }
    html
}
pub fn legend_html(part: &Part, index: Option<usize>) -> String {
    let mut items = Vec::<&Quantity>::new();
    for (_, relation) in part
        .relations
        .iter()
        .enumerate()
        .filter(|(i, _)| index.is_none_or(|j| *i == j))
    {
        for q in relation.expression.quantities() {
            if !items.iter().any(|p| p.key == q.key) {
                items.push(q);
            }
        }
    }
    let mut out = String::new();
    if let Some(relation) = index.and_then(|i| part.relations.get(i)) {
        write!(
            out,
            "<dt>{}</dt><dd>{}</dd>",
            esc(tr("legend.relation")),
            esc(tr(&relation.effect))
        )
        .unwrap();
    }
    for q in items {
        write!(
            out,
            "<dt>{}</dt><dd>{} · {}</dd>",
            esc(q.symbol),
            esc(tr(q.label_key)),
            esc(q.unit)
        )
        .unwrap();
    }
    let expressions = part
        .relations
        .iter()
        .enumerate()
        .filter(|(i, _)| index.is_none_or(|j| *i == j))
        .map(|(_, r)| r.expression.format(|q| q.symbol.to_string()))
        .collect::<Vec<_>>()
        .join(" ");
    for (symbol, meaning) in [
        ("π", tr("legend.pi")),
        ("yd(0)", tr("legend.height")),
        ("vd(0)", tr("legend.velocity")),
        ("∫", tr("legend.integral")),
    ] {
        if expressions.contains(symbol) {
            write!(out, "<dt>{symbol}</dt><dd>{}</dd>", esc(meaning)).unwrap();
        }
    }
    out
}
pub fn inspector_svg(request: &RenderRequest) -> (String, f64) {
    let angles = request.inspector_view == InspectorView::Angles;
    if !angles && request.selected.is_none() {
        let mut out = String::new();
        write!(out,"<g id='physics-panel' data-selected='overview' data-layout='{}' data-inspector-view='formulas' data-formula-view='overview' data-time='{:.9}'>",if request.compact {"compact"} else {"wide"},request.reading.state.elapsed).unwrap();
        let mut y = 16.;
        y += live_plot::draw(
            &mut out,
            y,
            request,
            stirling_experiment::quantities::get("omega").unwrap(),
        );
        out.push_str("</g>");
        return (out, y.ceil());
    }
    let key = if angles {
        "angles"
    } else {
        request.selected.as_deref().unwrap_or("gas")
    };
    let part = catalog().part(Some(key), angles);
    let index = request.formula.filter(|&i| i < part.relations.len());
    let relation = &part.relations[index.unwrap_or(0)];
    let compact = request.compact;
    let mut out = String::new();
    write!(out,"<g id='physics-panel' data-selected='{}' data-layout='{}' data-inspector-view='{}' data-formula-view='{}' data-time='{:.9}'>",
        esc(key),if compact{"compact"}else{"wide"},request.inspector_view.as_str(),index.map_or_else(||"list".into(),|i|i.to_string()),request.reading.state.elapsed).unwrap();
    let mut y = 16.;
    if let Some(i) = index {
        y += equation_row(&mut out, part, i, y, request, true) + 32.;
        y += live_plot::draw(&mut out, y, request, relation.result);
        let reading = &request.reading;
        if key == "crank" && i < 2 {
            write!(out, "<g id='torque-illustration' data-top='{y}'>").unwrap();
            y += diagrams::torque(
                &mut out,
                reading.sample.torque,
                request.angle_deg,
                y,
                compact,
            );
            out.push_str("</g>");
        }
    }
    if angles {
        out.push_str("<g>");
        y += diagrams::wheels(&mut out, request.angle_deg, y, compact) + 12.;
        out.push_str("</g>");
    }
    if index.is_none() {
        for i in 0..part.relations.len() {
            y += equation_row(&mut out, part, i, y, request, false) + 4.;
        }
    }
    out.push_str("</g>");
    (out, (y + 12.).ceil())
}

#[cfg(test)]
mod localization_tests {
    use super::*;
    use stirling_lesson::{
        i18n::Language,
        playback::{Manifest, PlayerState},
    };

    #[test]
    fn every_language_describes_the_same_run_and_preserves_the_equations() {
        let mut state = PlayerState::new(Manifest::bundled().unwrap());
        state.seek_chapter(5);
        let mut request = state.request();
        for language in [Language::English, Language::Spanish, Language::Portuguese] {
            language.activate();
            for chapter in &state.manifest.chapters {
                for key in [&chapter.title, &chapter.explanation, &chapter.phase] {
                    assert!(!tr(key).is_empty());
                }
            }
            for (key, part) in catalog()
                .parts
                .iter()
                .map(|(k, v)| (k.as_str(), v))
                .chain(std::iter::once(("angles", &catalog().angle_relations)))
            {
                request.selected = Some(key.into());
                request.inspector_view = if key == "angles" {
                    InspectorView::Angles
                } else {
                    InspectorView::Formulas
                };
                for (i, relation) in part.relations.iter().enumerate() {
                    request.formula = Some(i);
                    let (svg, _) = inspector_svg(&request);
                    assert!(
                        svg.contains(&format!("data-time='{:.9}'", request.reading.state.elapsed))
                    );
                    assert!(svg.contains("aria-expanded='false'"));
                    assert!(legend_html(part, Some(i)).contains(&esc(tr(&relation.effect))));
                    for width in [320, 660, 930] {
                        request.panel_width = width;
                        request.compact = width < 620;
                        request.formula_expanded = true;
                        let (expanded, h) = inspector_svg(&request);
                        request.formula_expanded = false;
                        let (closed, collapsed_h) = inspector_svg(&request);
                        assert!(h > collapsed_h && expanded.contains("aria-expanded='true'"));
                        assert!(closed.contains("id='formula-explanation' display='none'"));
                        assert!(expanded.contains("id='formula-explanation' display='inline'"));
                    }
                }
            }
        }
    }
}
