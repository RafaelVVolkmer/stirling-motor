use super::*;
use crate::interaction::Polyline;
use std::{collections::BTreeMap, fmt::Write};
const NS: &str = "http://www.w3.org/2000/svg";

struct PartNodes {
    hit: Element,
    closed: Element,
    open: Element,
    label: Element,
    leader: Element,
}
struct SelectionNodes {
    group: Element,
    outline: Element,
    leader: Element,
    cd: Element,
    cd_zero: Element,
    cd_arc: Element,
    cd_radius: Element,
    cd_point: Element,
    cd_name: Element,
    cd_zero_name: Element,
}
pub(crate) struct Overlay {
    pub(super) data: Interaction,
    nodes: BTreeMap<String, PartNodes>,
    selected: SelectionNodes,
    initialized: bool,
    previous_selection: Option<String>,
    previous_angle: Option<(f64, f64)>,
    cutaway: bool,
}

fn svg(
    doc: &Document,
    tag: &str,
    attrs: &[(&str, String)],
    parent: &Element,
) -> Result<Element, JsValue> {
    let node = doc.create_element_ns(Some(NS), tag)?;
    for (key, value) in attrs {
        attr(&node, key, value)?;
    }
    parent.append_child(&node)?;
    Ok(node)
}
fn show(node: &Element, visible: bool) -> Result<(), JsValue> {
    if visible {
        node.remove_attribute("display")
    } else {
        attr(node, "display", "none")
    }
}
fn fmt_path(a: &[[f64; 2]], b: &[[f64; 2]], fraction: f64, closed: bool, tip_dy: f64) -> String {
    let mut text = String::with_capacity(a.len() * 22 + 3);
    for (i, p) in a.iter().enumerate() {
        let q = b.get(i).unwrap_or(p);
        let _ = write!(
            text,
            "{}{:0.3},{:0.3} ",
            if i == 0 { 'M' } else { 'L' },
            p[0] + (q[0] - p[0]) * fraction,
            p[1] + (q[1] - p[1]) * fraction + if i + 1 == a.len() { tip_dy } else { 0. }
        );
    }
    if closed {
        text.push('Z');
    }
    text
}
fn paths(a: &[Polyline], b: &[Polyline], fraction: f64, closed: Option<bool>) -> String {
    let mut result = String::new();
    for (i, path) in a.iter().enumerate() {
        if closed.is_none_or(|v| path.closed == v) {
            let next = b.get(i).map_or(path, |p| p);
            result.push_str(&fmt_path(
                &path.points,
                &next.points,
                fraction,
                path.closed,
                0.,
            ));
        }
    }
    result
}

fn overlay_pixel([x, y]: [f64; 2]) -> [f64; 2] {
    [800. + 100. * x, 450. - 100. * y]
}

fn exterior_visible(key: &str) -> bool {
    !matches!(key, "gas" | "displacer")
}
fn clip_part(node: &Element, key: &str, cutaway: bool) -> Result<(), JsValue> {
    match (cutaway, key) {
        (false, "wires" | "piston" | "cap" | "nylon") => {
            attr(node, "clip-path", "url(#red-window)")
        }
        (false, "candle") => attr(node, "clip-path", "url(#stand-openings)"),
        _ => node.remove_attribute("clip-path"),
    }
}

impl Overlay {
    pub(super) fn new(doc: &Document, data: Interaction) -> Result<Self, JsValue> {
        if data.parts.len() != 14 || data.frames.len() < 2 {
            return Err(err("Mapa de peças incompleto"));
        }
        let root = el(doc, "engine-interaction")?;
        let defs = svg(doc, "defs", &[], &root)?;
        let window = fmt_path(&data.red_window, &[], 0., true, 0.);
        let lower_mask = data
            .exterior_parts
            .get("lower_shell")
            .map(|p| paths(&p.hit, &p.hit, 0., Some(true)))
            .unwrap_or_default();
        for (id, path) in [
            ("red-window", window),
            ("stand-openings", format!("M0 0H1600V900H0Z{lower_mask}")),
        ] {
            let clip = svg(doc, "clipPath", &[("id", id.into())], &defs)?;
            svg(
                doc,
                "path",
                &[("d", path), ("clip-rule", "evenodd".into())],
                &clip,
            )?;
        }
        let baseline = svg(doc, "g", &[("class", "baseline-labels".into())], &root)?;
        let hits = svg(doc, "g", &[("aria-hidden", "true".into())], &root)?;
        let group = svg(
            doc,
            "g",
            &[
                ("class", "selection-graphics".into()),
                ("aria-hidden", "true".into()),
            ],
            &root,
        )?;
        let outline = svg(
            doc,
            "path",
            &[
                ("fill", "none".into()),
                ("stroke", "#78a9ff".into()),
                ("stroke-width", "2.4".into()),
                ("stroke-linejoin", "round".into()),
            ],
            &group,
        )?;
        let leader = svg(
            doc,
            "path",
            &[
                ("fill", "none".into()),
                ("stroke", "#78a9ff".into()),
                ("stroke-width", "1.8".into()),
                ("marker-end", "url(#selected-arrow)".into()),
            ],
            &group,
        )?;
        let cd = svg(
            doc,
            "g",
            &[("data-cd-angle-overlay", "true".into())],
            &group,
        )?;
        let cd_zero = svg(
            doc,
            "path",
            &[
                ("fill", "none".into()),
                ("stroke", "#c6c6c6".into()),
                ("stroke-opacity", "0.55".into()),
                ("stroke-width", "1".into()),
                ("stroke-dasharray", "3 3".into()),
            ],
            &cd,
        )?;
        let cd_arc = svg(
            doc,
            "path",
            &[
                ("fill", "none".into()),
                ("stroke", "#78a9ff".into()),
                ("stroke-opacity", "0.7".into()),
                ("stroke-width", "1.5".into()),
            ],
            &cd,
        )?;
        let cd_radius = svg(
            doc,
            "path",
            &[
                ("fill", "none".into()),
                ("stroke", "#78a9ff".into()),
                ("stroke-width", "2".into()),
            ],
            &cd,
        )?;
        let cd_point = svg(
            doc,
            "circle",
            &[
                ("r", "3.8".into()),
                ("fill", "#78a9ff".into()),
                ("stroke", "#f4f4f4".into()),
                ("stroke-width", "0.8".into()),
            ],
            &cd,
        )?;
        let cd_name = svg(
            doc,
            "text",
            &[
                ("font-size", "12".into()),
                ("fill", "#78a9ff".into()),
                ("font-weight", "700".into()),
            ],
            &cd,
        )?;
        cd_name.set_text_content(Some("P"));
        let cd_zero_name = svg(
            doc,
            "text",
            &[("font-size", "10.5".into()), ("fill", "#c6c6c6".into())],
            &cd,
        )?;
        cd_zero_name.set_text_content(Some("0°"));
        show(&group, false)?;
        let labels = svg(doc, "g", &[], &root)?;
        let mut nodes = BTreeMap::new();
        let mut sorted = data.parts.clone();
        sorted.sort_by_key(|p| p.priority);
        for meta in &sorted {
            let hit = svg(
                doc,
                "g",
                &[
                    ("class", "component-hit".into()),
                    ("data-component", meta.key.clone()),
                ],
                &hits,
            )?;
            let closed = svg(
                doc,
                "path",
                &[
                    ("fill", "transparent".into()),
                    ("stroke", "none".into()),
                    ("fill-rule", "evenodd".into()),
                    ("pointer-events", "fill".into()),
                ],
                &hit,
            )?;
            let open = svg(
                doc,
                "path",
                &[
                    ("fill", "none".into()),
                    ("stroke", "transparent".into()),
                    ("stroke-width", meta.hit_width.to_string()),
                    ("stroke-linejoin", "round".into()),
                    ("stroke-linecap", "round".into()),
                    ("pointer-events", "stroke".into()),
                ],
                &hit,
            )?;
            let base_leader = svg(doc, "path", &[], &baseline)?;
            let label = svg(
                doc,
                "g",
                &[
                    ("class", "component-label-hit".into()),
                    ("data-component", meta.key.clone()),
                    ("tabindex", "0".into()),
                    ("role", "button".into()),
                    ("aria-pressed", "false".into()),
                ],
                &labels,
            )?;
            let b = meta.label_box;
            svg(
                doc,
                "rect",
                &[
                    ("x", (b[0] - 7.0).to_string()),
                    ("y", (b[1] - 6.0).to_string()),
                    ("width", (b[2] + 14.0).to_string()),
                    ("height", (b[3] + 12.0).to_string()),
                    ("fill", "transparent".into()),
                    ("stroke", "none".into()),
                    ("pointer-events", "all".into()),
                ],
                &label,
            )?;
            let text = svg(
                doc,
                "text",
                &[
                    ("x", meta.label_anchor[0].to_string()),
                    ("y", meta.label_anchor[1].to_string()),
                    ("font-size", meta.label_font_size.to_string()),
                    ("text-anchor", "middle".into()),
                    ("dominant-baseline", "central".into()),
                    ("pointer-events", "none".into()),
                ],
                &label,
            )?;
            attr(
                &text,
                "data-i18n",
                stirling_lesson::i18n::scene_key(&meta.key),
            )?;
            nodes.insert(
                meta.key.clone(),
                PartNodes {
                    hit,
                    closed,
                    open,
                    label,
                    leader: base_leader,
                },
            );
        }
        Ok(Self {
            data,
            nodes,
            selected: SelectionNodes {
                group,
                outline,
                leader,
                cd,
                cd_zero,
                cd_arc,
                cd_radius,
                cd_point,
                cd_name,
                cd_zero_name,
            },
            initialized: false,
            cutaway: true,
            previous_selection: None,
            previous_angle: None,
        })
    }

    pub(crate) fn update(
        &mut self,
        angle: f64,
        selected: Option<&str>,
        pose: crate::Pose,
        cutaway: bool,
        gas_edges: &crate::scene::GasEdges,
    ) -> Result<(), JsValue> {
        let changed_view = self.cutaway != cutaway;
        let dy = pose.wool_offset;
        let geometry_changed = self.previous_angle != Some((angle, dy));
        if !changed_view && !geometry_changed && self.previous_selection.as_deref() == selected {
            return Ok(());
        }
        let n = angle.rem_euclid(360.0) / 360.0 * (self.data.frames.len() - 1) as f64;
        let index = n.floor() as usize;
        let next = (index + 1).min(self.data.frames.len() - 1);
        let fraction = n - index as f64;
        for meta in &self.data.parts {
            let node = &self.nodes[&meta.key];
            let fa = self.data.part(index, &meta.key).unwrap();
            let fb = self.data.part(next, &meta.key).unwrap();
            let exterior = (!cutaway)
                .then(|| self.data.exterior_parts.get(&meta.key))
                .flatten();
            if changed_view || !self.initialized {
                show(&node.hit, cutaway || exterior_visible(&meta.key))?;
                show(
                    &node.leader,
                    cutaway || (exterior_visible(&meta.key) && meta.key != "candle"),
                )?;
                clip_part(&node.hit, &meta.key, cutaway)?;
            }
            if !self.initialized
                || changed_view
                || (geometry_changed
                    && !meta.fixed
                    && exterior.is_none()
                    && (cutaway || exterior_visible(&meta.key)))
            {
                if let Some(surface) = exterior {
                    attr(
                        &node.closed,
                        "d",
                        paths(&surface.hit, &surface.hit, 0., Some(true)),
                    )?;
                    attr(&node.open, "d", "")?;
                } else if meta.key == "gas" && cutaway {
                    let mut path = String::new();
                    for edges in gas_edges.iter().filter(|edges| !edges.is_empty()) {
                        let points: Vec<_> = edges
                            .iter()
                            .map(|p| p[1])
                            .chain(edges.iter().rev().map(|p| p[0]))
                            .map(overlay_pixel)
                            .collect();
                        path.push_str(&fmt_path(&points, &[], 0., true, 0.));
                    }
                    attr(&node.closed, "d", path)?;
                    attr(&node.open, "d", "")?;
                } else if meta.key == "displacer" {
                    // The steel wool is a procedural fiber mass. Its hit region and
                    // highlighted edge come from that same geometry, not the old can.
                    let mut wool_outline = crate::steel_wool::outline_pixels(angle);
                    for p in &mut wool_outline {
                        p[1] -= 100. * dy;
                    }
                    if wool_outline.len() < 3
                        || wool_outline
                            .iter()
                            .any(|p| !p[0].is_finite() || !p[1].is_finite())
                    {
                        return Err(err("Contorno da palha de aço inválido"));
                    }
                    let wool_path = fmt_path(&wool_outline, &[], 0.0, true, 0.);
                    attr(&node.closed, "d", wool_path)?;
                    attr(&node.open, "d", "")?;
                } else if meta.key == "nylon" {
                    let points =
                        |frame: &crate::interaction::PartFrame| -> Result<[[f64; 2]; 3], JsValue> {
                            frame
                                .hit
                                .first()
                                .and_then(|path| path.points.as_slice().try_into().ok())
                                .ok_or_else(|| err("Percurso do nylon inválido"))
                        };
                    let a = points(fa)?;
                    let b = points(fb)?;
                    let [pin, guide, eye] = std::array::from_fn(|i| {
                        std::array::from_fn(|j| a[i][j] + (b[i][j] - a[i][j]) * fraction)
                    });
                    let [_, c1, c2, end] = pose.nylon_curve(guide, eye, -100.);
                    let curve = format!(
                        "M{},{} L{},{} C{},{} {},{} {},{}",
                        pin[0],
                        pin[1],
                        guide[0],
                        guide[1],
                        c1[0],
                        c1[1],
                        c2[0],
                        c2[1],
                        end[0],
                        end[1]
                    );
                    attr(&node.open, "d", curve)?;
                } else {
                    attr(
                        &node.closed,
                        "d",
                        paths(&fa.hit, &fb.hit, fraction, Some(true)),
                    )?;
                    attr(
                        &node.open,
                        "d",
                        paths(&fa.hit, &fb.hit, fraction, Some(false)),
                    )?;
                }
                let tip_dy = if meta.key == "displacer" {
                    -100. * dy
                } else {
                    0.
                };
                attr(
                    &node.leader,
                    "d",
                    if meta.key == "gas"
                        && cutaway
                        && let Some(&[lo, hi]) = gas_edges[1].iter().rev().nth(1)
                    {
                        let mut leader = fa.leader.clone();
                        if let Some(tip) = leader.last_mut() {
                            *tip = overlay_pixel([(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5]);
                        }
                        fmt_path(&leader, &[], 0., false, 0.)
                    } else if let Some(surface) = exterior {
                        fmt_path(&surface.leader, &[], 0., false, 0.)
                    } else {
                        fmt_path(&fa.leader, &fb.leader, fraction, false, tip_dy)
                    },
                )?;
            }
            if self.previous_selection.as_deref() != selected || !self.initialized {
                attr(
                    &node.label,
                    "aria-pressed",
                    if selected == Some(meta.key.as_str()) {
                        "true"
                    } else {
                        "false"
                    },
                )?;
            }
        }
        if changed_view || !self.initialized || self.previous_selection.as_deref() != selected {
            show(
                &self.selected.group,
                selected.is_some_and(|k| cutaway || exterior_visible(k)),
            )?;
            if let Some(key) = selected {
                clip_part(&self.selected.outline, key, cutaway)?;
            }
            show(&self.selected.cd, selected == Some("flywheel"))?;
            show(&self.selected.leader, cutaway || selected != Some("candle"))?;
        }
        if let Some(key) = selected
            && let (Some(fa), Some(fb)) = (self.data.part(index, key), self.data.part(next, key))
        {
            if let Some(surface) = (!cutaway)
                .then(|| self.data.exterior_parts.get(key))
                .flatten()
            {
                attr(
                    &self.selected.outline,
                    "d",
                    paths(&surface.outline, &surface.outline, 0., None),
                )?;
            } else if key == "displacer" || (key == "gas" && cutaway) {
                attr(
                    &self.selected.outline,
                    "d",
                    self.nodes[key]
                        .closed
                        .get_attribute("d")
                        .unwrap_or_default(),
                )?;
            } else if key == "nylon" {
                attr(
                    &self.selected.outline,
                    "d",
                    self.nodes[key].open.get_attribute("d").unwrap_or_default(),
                )?;
            } else {
                attr(
                    &self.selected.outline,
                    "d",
                    paths(&fa.outline, &fb.outline, fraction, None),
                )?;
            }
            attr(
                &self.selected.leader,
                "d",
                self.nodes[key]
                    .leader
                    .get_attribute("d")
                    .unwrap_or_default(),
            )?;
            if key == "flywheel" {
                self.update_cd(&fa.outline, angle)?;
            }
        }
        self.previous_selection = selected.map(str::to_owned);
        self.previous_angle = Some((angle, dy));
        self.cutaway = cutaway;
        self.initialized = true;
        Ok(())
    }

    fn update_cd(&self, outline: &[Polyline], angle: f64) -> Result<(), JsValue> {
        let Some(circle) = outline.first() else {
            return Ok(());
        };
        if circle.points.len() < 4 {
            return Ok(());
        }
        let mut center = [0.0, 0.0];
        for p in &circle.points {
            center[0] += p[0] / circle.points.len() as f64;
            center[1] += p[1] / circle.points.len() as f64;
        }
        let uy = [
            circle.points[0][0] - center[0],
            circle.points[0][1] - center[1],
        ];
        let q = circle.points
            [(circle.points.len() as f64 / 4.0).round() as usize % circle.points.len()];
        let uz = [q[0] - center[0], q[1] - center[1]];
        let point = |degrees: f64, fraction: f64| {
            let a = degrees.to_radians();
            [
                center[0] + fraction * (-uy[0] * a.cos() + uz[0] * a.sin()),
                center[1] + fraction * (-uy[1] * a.cos() + uz[1] * a.sin()),
            ]
        };
        let tip = point(angle, 0.83);
        let zero = point(0.0, 0.83);
        attr(
            &self.selected.cd_radius,
            "d",
            fmt_path(&[point(angle, 0.23), tip], &[], 0.0, false, 0.),
        )?;
        attr(
            &self.selected.cd_zero,
            "d",
            fmt_path(&[point(0.0, 0.23), zero], &[], 0.0, false, 0.),
        )?;
        let steps = (angle / 4.0).ceil().max(2.0) as usize;
        let arc: Vec<_> = (0..=steps)
            .map(|i| point(angle * i as f64 / steps as f64, 0.48))
            .collect();
        attr(
            &self.selected.cd_arc,
            "d",
            if angle < 0.001 {
                String::new()
            } else {
                fmt_path(&arc, &[], 0.0, false, 0.)
            },
        )?;
        attr(&self.selected.cd_point, "cx", tip[0].to_string())?;
        attr(&self.selected.cd_point, "cy", tip[1].to_string())?;
        attr(&self.selected.cd_name, "x", (tip[0] + 8.0).to_string())?;
        attr(&self.selected.cd_name, "y", (tip[1] - 6.0).to_string())?;
        attr(
            &self.selected.cd_zero_name,
            "x",
            (zero[0] + 8.0).to_string(),
        )?;
        attr(
            &self.selected.cd_zero_name,
            "y",
            (zero[1] + 15.0).to_string(),
        )?;
        Ok(())
    }
    pub(super) fn localize(&self) -> Result<(), JsValue> {
        for nodes in self.nodes.values() {
            let text = nodes.label.query_selector("text")?.unwrap();
            attr(
                &nodes.label,
                "aria-label",
                message(
                    "scene.highlight",
                    &[&text.text_content().unwrap_or_default()],
                ),
            )?;
            if let Some(bounds) = text
                .dyn_ref::<web_sys::SvgGraphicsElement>()
                .and_then(|label| label.get_b_box().ok())
            {
                let rect = nodes.label.query_selector("rect")?.unwrap();
                if bounds.width() > 0. {
                    attr(&rect, "x", (bounds.x() - 7.).to_string())?;
                    attr(&rect, "width", (bounds.width() + 14.).to_string())?;
                }
            }
        }
        Ok(())
    }
}
