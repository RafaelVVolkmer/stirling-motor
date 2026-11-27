//! Surface materials in the imported camera coordinates.
//! A front-facing cylinder normal is (cos a, sin a) in screen/depth axes.
use super::*;
use crate::Pose;

fn group(id: &str) -> &str {
    id.trim_start_matches('/').split('/').next().unwrap_or("")
}
pub(super) fn actuated(id: &str) -> bool {
    matches!(
        group(id),
        "11" | "12" | "27" | "31" | "32" | "33" | "34" | "35"
    ) || id.starts_with("/25/")
        || id == "/22"
        || id == "/23/12"
        || id.starts_with("/26/")
        || id.starts_with("/28/")
}

// The pressed ribs follow the projected ellipse of the tin. Their separate
// translucent gradient lets the broad reflection continue through each rib.
fn tin_texture(g: [Point; 2]) -> Option<Arc<SurfaceTexture>> {
    let [x0, x1] = g.map(|p| p[0]);
    let dx = x1 - x0;
    if dx.abs() < 1e-8 {
        return None;
    }
    let foot = |x: f64| {
        let depth = (1.187_f64.powi(2) - (x + 4.15).powi(2)).max(0.).sqrt();
        -2.68 - dx.signum() * 0.20791169 * depth
    };
    let dy = foot(x1) - foot(x0);
    let scale = 2.622 * dx / (dx * dx + dy * dy);
    let axis = [[x0, foot(x0)], [x0 - scale * dy, foot(x0) + scale * dx]];
    static RIBS: std::sync::OnceLock<Vec<Color>> = std::sync::OnceLock::new();
    let colors = RIBS.get_or_init(|| {
        (0..=240)
            .map(|i| {
                let height = i as f64 / 240.;
                let phase = (height - 0.14) / 0.18;
                let d = phase - phase.round();
                let rib = if (-0.5..4.5).contains(&phase) {
                    0.18 * (-((d - 0.06) / 0.08).powi(2)).exp()
                        - 0.13 * (-((d + 0.06) / 0.11).powi(2)).exp()
                } else {
                    0.
                };
                let value = if rib > 0. { 1. } else { 0. };
                [value, value, value, rib.abs()]
            })
            .collect()
    });
    Some(Arc::new(SurfaceTexture { axis, colors }))
}

pub(super) fn prepare(id: &str, s: &mut Shape) {
    if id == "/23/14/0/3" {
        // One reflection spans the entire CD face, under the hub and angle marker.
        let opacity = s.f[0][3];
        s.f = Arc::new(vec![
            [0.32, 0.36, 0.42, opacity],
            [0.56, 0.62, 0.68, opacity],
            [0.77, 0.84, 0.82, opacity],
            [0.89, 0.86, 0.78, opacity],
            [0.66, 0.64, 0.70, opacity],
            [0.48, 0.53, 0.60, opacity],
            [0.66, 0.72, 0.76, opacity],
        ]);
        return;
    }
    let part = group(id);
    if part == "15" {
        // The original water took much of its blue from the painted vessel.
        // Keep the liquid visibly blue over bare steel without hiding its base.
        for color in Arc::make_mut(&mut s.f) {
            color[3] = 1. - (1. - color[3]).powi(3);
        }
        return;
    }
    if matches!(id, "/23/11" | "/23/12") {
        s.w = 1.6;
        s.s = Arc::new(vec![[0.84, 0.89, 0.82, 0.88]]);
        return;
    }
    if part == "24" || id.starts_with("/23/0/") {
        // Bent wire retains the original paired outlines and its joint locations.
        for c in Arc::make_mut(&mut s.s) {
            let v = 0.25 * c[0] + 0.57 * c[1] + 0.18 * c[2];
            c[..3].copy_from_slice(&[0.16 + 0.76 * v, 0.18 + 0.76 * v, 0.19 + 0.8 * v]);
        }
        return;
    }
    if !matches!(
        part,
        "0" | "1" | "5" | "6" | "7" | "9" | "10" | "13" | "14" | "16" | "17" | "19" | "20" | "25"
    ) {
        return;
    }
    let c = s.f[0];
    if matches!(part, "6" | "9" | "16" | "17") {
        // Exposed cut sheet and rolled rims catch light even on painted cans.
        for edge in Arc::make_mut(&mut s.s) {
            edge[..3].copy_from_slice(&[0.76, 0.80, 0.81]);
        }
        return;
    }
    if c[3] < 0.35 {
        return;
    }
    // Tessellated faces use a matching stroke to close subpixel gaps. Shade
    // both with the same material so their boundaries do not become a grid.
    let matched_outline = s.s == s.f;
    if part == "19" {
        let [_, top, _, bottom] = shape_bounds(s);
        s.g = [
            [-4.72, (360. - top) / 100.],
            [-3.59, (360. - bottom) / 100.],
        ];
        s.f = Arc::new(vec![
            [0.12, 0.46, 0.45, 0.91],
            [0.39, 0.75, 0.68, 0.93],
            [0.18, 0.60, 0.56, 0.91],
            [0.08, 0.36, 0.37, 0.94],
        ]);
        return;
    }

    if part == "0" && s.f.len() == 2 && s.g[0][1] == s.g[1][1] {
        s.texture = tin_texture(s.g);
    }
    let radius = match part {
        "0" | "1" => 1.187,
        "14" => 1.05,
        "20" => 0.28,
        "25" => 0.27,
        _ => 0.644,
    };
    let metal = matches!(part, "0" | "1" | "14");
    let stops = Arc::make_mut(&mut s.f);
    let last = stops.len() - 1;
    for (i, color) in stops.iter_mut().enumerate() {
        // Evaluate the light at the authored stops. Adjacent cylinder facets
        // share their endpoint normals, including across the cutaway.
        let t = if last == 0 {
            0.5
        } else {
            i as f64 / last as f64
        };
        let x = mix(s.g[0][0], s.g[1][0], t);
        let nx = ((x + 4.15) / radius).clamp(-1., 1.);
        let nz = (1. - nx * nx).sqrt();
        let diffuse = (0.86 * nz - 0.51 * nx).max(0.);
        let highlight = (-((nx + 0.44) / 0.33).powi(2)).exp();
        let gain = 0.64 + 0.30 * diffuse;
        let gloss = if metal { 0.16 } else { 0.065 } * highlight;
        // Group 14 is the sheet of the cold-water jacket. Its blue channel
        // encodes the imported facet lighting. Map that to a darker tin finish;
        // the water above it is a separate translucent surface.
        if part == "14" {
            let light = ((color[2] - 0.68) / 0.32).clamp(0., 1.);
            color[..3].fill(0.86 * mix(0.36, 0.92, light));
        }
        for (channel, v) in color[..3].iter_mut().enumerate() {
            let tint = match part {
                "0" | "1" | "14" => [0.90, 0.95, 1.0][channel],
                "25" => [1.04, 1.00, 0.89][channel],
                _ => 1.,
            };
            *v = (*v * gain * tint + gloss).clamp(0., 1.);
        }
    }
    if matched_outline {
        s.s = s.f.clone();
    }
    if matches!(id, "/25/44" | "/25/45") {
        s.g = [[-4.15, -2.135], [-4.15, -1.78]];
        s.f = Arc::new(if id.ends_with("44") {
            vec![
                [0.37, 0.52, 0.96, 0.82],
                [1., 0.75, 0.26, 0.96],
                [0.99, 0.41, 0.09, 0.75],
            ]
        } else {
            vec![[0.52, 0.61, 1., 0.85], [1., 0.95, 0.68, 0.95]]
        });
    }
}

pub(super) fn apply(id: &str, s: Arc<Shape>, p: Pose) -> Option<Arc<Shape>> {
    if !actuated(id) {
        return Some(s);
    }
    // The coloured dots are Eulerian temperature markers, not molecular trajectories.
    if let Some(temps) = p.gas_temperatures {
        match group(id) {
            "11" | "12" | "33" | "34" => {
                let temperature = temps[usize::from(matches!(group(id), "12" | "34"))];
                let fraction = ((temperature - 275.) / 100.).clamp(0., 1.);
                let mut shape = (*s).clone();
                shape.cacheable = false;
                let color = |c: &mut Color| {
                    c[0] = 0.18 + 0.82 * fraction;
                    c[1] = 0.67 - 0.31 * fraction;
                    c[2] = 0.97 - 0.71 * fraction;
                };
                for c in Arc::make_mut(&mut shape.f) {
                    color(c);
                }
                for c in Arc::make_mut(&mut shape.s) {
                    color(c);
                }
                return Some(Arc::new(shape));
            }
            // The source arrows depict a prescribed isothermal cycle. The
            // experiment reports instantaneous signed heat rates in the inspector.
            "26" | "27" | "28" | "31" | "32" | "35" => return None,
            _ => {}
        }
    }
    if (id.starts_with("/26/") || id.starts_with("/28/")) && p.flame_fraction <= 0. {
        return None;
    }
    if matches!(id, "/25/44" | "/25/45") && p.flame_fraction <= 0. {
        return None;
    }
    if id == "/22" {
        let mut placed = (*s).clone();
        placed.offset_y += p.wool_offset;
        placed.z += p.wool_offset * 1.7;
        return Some(Arc::new(placed));
    }
    if id == "/23/12" && p.wool_offset.abs() > 1e-9 {
        let mut rope = (*s).clone();
        rope.cacheable = false;
        rope.bounds = None;
        let curve = Arc::make_mut(&mut rope.p);
        for path in curve {
            if let [a, _, _, d] = path.as_slice() {
                let moved = p.nylon_curve(*a, *d, 1.);
                path.copy_from_slice(&moved);
            }
        }
        return Some(Arc::new(rope));
    }
    let Some(piece) = id
        .strip_prefix("/25/")
        .and_then(|v| v.parse::<usize>().ok())
    else {
        return Some(s);
    };
    let drop = 0.50 * (1. - p.wax_fraction);
    let wax_width =
        stirling_engine::CANDLE_RADIUS / (0.27143 * stirling_engine::METRES_PER_PROJECTED_UNIT);
    if drop < 1e-9 && piece == 43 {
        return Some(s);
    }
    let mut shape = (*s).clone();
    if piece != 43 {
        // Keep the projected ellipse at the foot; only the top of the wax recedes.
        let base =
            s.p.iter()
                .flatten()
                .map(|v| v[1])
                .fold(f64::INFINITY, f64::min);
        let place = |y: f64| {
            if piece < 42 {
                base + (y - base) * p.wax_fraction
            } else if piece == 42 {
                y - drop
            } else {
                -2.1363 + (y + 2.1363) * p.flame_fraction - drop
            }
        };
        for point in Arc::make_mut(&mut shape.p).iter_mut().flatten() {
            point[1] = place(point[1]);
            point[0] = -4.15 + (point[0] + 4.15) * wax_width;
        }
        for point in &mut shape.g {
            point[1] = place(point[1]);
            point[0] = -4.15 + (point[0] + 4.15) * wax_width;
        }
        shape.cacheable = false;
        shape.bounds = None;
    } else {
        shape.offset_y = -drop;
    }
    Some(Arc::new(shape))
}
