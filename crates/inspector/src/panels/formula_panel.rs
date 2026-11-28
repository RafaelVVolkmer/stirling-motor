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
    compact: bool,
    selected: bool,
) -> f64 {
    let a = &part.relations[index];
    let title = format!("{}. {}", index + 1, tr(&a.title));
    let equation = a.expression.format(|q| q.symbol.to_owned());
    let h = if compact { 188. } else { 112. };
    if selected {
        write!(out,"<g class='formula-choice formula-detail-equation' data-formula='all' role='button' tabindex='0' aria-label='{}'>",esc(&message("relation.back", &[tr(&part.title)]))).unwrap();
    } else {
        write!(out,"<g class='formula-choice' data-formula='{index}' role='button' tabindex='0' aria-label='{}'>",esc(&message("relation.open", &[&(index+1).to_string(),tr(&a.title)]))).unwrap();
    }
    rect(
        out,
        BoxArea {
            x: 12.,
            y,
            w: 636.,
            h,
        },
        BG,
        BORDER,
        0.,
    );
    text(
        out,
        24.,
        y + if compact { 30. } else { 24. },
        if compact { 25. } else { 18. },
        TEXT,
        &title,
        true,
    );
    math_fit(
        out,
        24.,
        y + if compact { 64. } else { 53. },
        if compact { 25. } else { 20. },
        582.,
        &equation,
        if selected { BLUE } else { TEXT },
    );
    let mut baseline = y + if compact { 94. } else { 80. };
    for line in wrap(tr(&a.effect), if compact { 48 } else { 76 }) {
        text(
            out,
            24.,
            baseline,
            if compact { 23. } else { 15. },
            MUTED,
            &line,
            false,
        );
        baseline += if compact { 26. } else { 20. };
    }
    if selected {
        // IBM Carbon Icons, Chevron down (32), Apache-2.0.
        let scale = if compact { 1.1 } else { 0.94 };
        let icon_y = y + 4.;
        write!(out,"<path data-carbon-icon='chevron--down' aria-hidden='true' transform='translate(604 {icon_y:.2}) scale({scale})' fill='{TEXT}' d='M16 22 6 12l1.41-1.41L16 19.17l8.59-8.58L26 12z'/>").unwrap();
    } else {
        write!(
            out,
            "<path d='M624 {} L630 {} L624 {}' fill='none' stroke='{BLUE}' stroke-width='1.5'/>",
            y + h / 2. - 5.,
            y + h / 2.,
            y + h / 2. + 5.
        )
        .unwrap();
    }
    out.push_str("</g>");
    h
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
        let mut y = 12.;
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
    let mut y = 12.;
    if let Some(i) = index {
        y += equation_row(&mut out, part, i, y, compact, true) + 12.;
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
            y += equation_row(&mut out, part, i, y, compact, false) + 4.;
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
                    assert!(svg.contains(&format!(
                        "aria-label='{}'",
                        esc(&message("relation.back", &[tr(&part.title)]))
                    )));
                    assert!(legend_html(part, Some(i)).contains(&esc(tr(&relation.effect))));
                    for compact in [false, true] {
                        let height = if compact { 188. } else { 112. };
                        let mut card = String::new();
                        let actual = equation_row(&mut card, part, i, 12., compact, true);
                        assert_eq!(actual, height);
                        assert!(card.contains(&format!("width='636.00' height='{height:.2}'")));
                        let lines = wrap(tr(&relation.effect), if compact { 48 } else { 76 });
                        assert!(lines.len() <= if compact { 4 } else { 2 }, "{key}/{i}");
                        for line in lines {
                            assert!(card.contains(&esc(&line)));
                        }
                    }
                }
            }
        }
    }
}
