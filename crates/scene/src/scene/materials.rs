//! Surface materials in the imported camera coordinates.
//! A front-facing cylinder normal is (cos a, sin a) in screen/depth axes.
use super::*;
use crate::{Pose, studio};

fn group(id: &str) -> &str {
    id.trim_start_matches('/').split('/').next().unwrap_or("")
}
pub(super) fn actuated(id: &str) -> bool {
    matches!(
        group(id),
        "11" | "12" | "27" | "31" | "32" | "33" | "34" | "35"
    ) || id.starts_with("/25/")
        || id == "/0/68"
        || id == "/22"
        || id == "/23/12"
        || id.starts_with("/26/")
        || id.starts_with("/28/")
}

// The pressed ribs follow the projected ellipse of the tin. Their separate
// translucent gradient lets the broad reflection continue through each rib.
fn sheet_axis(g: [Point; 2], radius: f64, base: f64, height: f64) -> Option<[Point; 2]> {
    let [x0, x1] = g.map(|p| p[0]);
    let dx = x1 - x0;
    if dx.abs() < 1e-8 {
        return None;
    }
    let foot = |x: f64| {
        let depth = (radius.powi(2) - (x + 4.15).powi(2)).max(0.).sqrt();
        base - dx.signum() * 0.20791169 * depth
    };
    let dy = foot(x1) - foot(x0);
    let scale = height * dx / (dx * dx + dy * dy);
    Some([[x0, foot(x0)], [x0 - scale * dy, foot(x0) + scale * dx]])
}

fn tin_texture(g: [Point; 2]) -> Option<Arc<SurfaceTexture>> {
    let axis = sheet_axis(g, 1.187, -2.68, 2.622)?;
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
                // Forming marks follow the rolled sheet. Keep the return of the
                // top lip and the crimp at the foot darker than the open wall.
                let contact = 0.21 * studio::lobe(height - 0.991, 0.018)
                    + 0.15 * studio::lobe(height - 0.035, 0.028);
                let grain = 0.009 * (height * 577.).sin() + 0.006 * (height * 271.).cos();
                let relief = rib + grain - contact;
                let value = if relief > 0. { 1. } else { 0. };
                [value, value, value, relief.abs()]
            })
            .collect()
    });
    Some(Arc::new(SurfaceTexture { axis, colors }))
}

// Drawing marks and two shallow die impressions follow the aluminium around
// the can. The lacquer's broad vertical reflections are shaded independently.
fn lacquer_texture(g: [Point; 2]) -> Option<Arc<SurfaceTexture>> {
    let axis = sheet_axis(g, 0.65, 0.615, 1.99)?;
    static FINISH: std::sync::OnceLock<Vec<Color>> = std::sync::OnceLock::new();
    let colors = FINISH.get_or_init(|| {
        (0..=160)
            .map(|i| {
                let h = i as f64 / 160.;
                let grain = 0.015 * (h * 227.).sin() + 0.011 * (h * 379.).sin();
                let impression = |at| {
                    0.14 * studio::lobe(h - at, 0.007) - 0.22 * studio::lobe(h - at + 0.012, 0.010)
                };
                let relief = grain + impression(0.071) + impression(0.965);
                let v = f64::from(relief > 0.);
                [v, v, v, relief.abs()]
            })
            .collect()
    });
    Some(Arc::new(SurfaceTexture { axis, colors }))
}

fn red_housing(id: &str, s: &mut Shape) {
    let inside = id.starts_with("/5/72/");
    let shoulder = id.starts_with("/5/69/");
    let [a, b] = s.g;
    let original_alpha = s.f[0][3];
    if original_alpha < 0.35 {
        return;
    }
    let matched = s.s == s.f;
    if !shoulder && !inside {
        s.texture = lacquer_texture(s.g);
    }
    // A strip of the near softbox, a broad dark return and the opposite rim
    // cross the lacquer. Bare sheet is visible inside the sawn opening.
    let shade = |t| {
        let x = mix(a[0], b[0], t);
        let nx = ((x + 4.15) / if shoulder { 0.60 } else { 0.65 }).clamp(-1., 1.);
        let ny = if shoulder { 0.55 } else { 0. };
        let nz = (1. - nx * nx).sqrt();
        if inside {
            let v = 0.18
                + 0.21 * studio::diffuse(-nx, 0., nz)
                + 0.30 * studio::reflection(-nx, 0., 0.22);
            return [v * 1.09, v * 0.97, v * 0.96, original_alpha];
        }
        let light = studio::diffuse(nx, ny, nz);
        let broad = studio::reflection(nx, ny, 0.045);
        let glint = studio::lobe(nx + 0.56 - 0.12 * ny, 0.070);
        let dark = studio::lobe(nx - 0.29, 0.24);
        let coat = 0.40 * broad + 0.16 * glint;
        [
            (0.37 + 0.36 * light + 0.42 * broad - 0.19 * dark + 0.13 * glint).min(1.),
            0.026 + 0.052 * light + 0.70 * coat,
            0.052 + 0.061 * light + 0.67 * coat,
            original_alpha,
        ]
    };
    s.g = [[a[0], 0.], [b[0], 0.]];
    s.f = Arc::new([0., 0.5, 1.].map(shade).to_vec());
    if matched {
        s.s = s.f.clone();
    }
}

// Across a folded strip the normal turns much faster than around the cylinder.
// Map the profile to the two local arcs so its crest stays on the rolled edge.
fn folded_edge(s: &mut Shape) {
    let Some(path) = s.p.first() else { return };
    if path.len() != 16 {
        return;
    }
    let [a, b, c] = [path[0], path[3], path[12]];
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let length = dx.hypot(dy);
    if length < 0.0001 {
        return;
    }
    let normal = [-dy / length, dx / length];
    let height = (c[0] - a[0]) * normal[0] + (c[1] - a[1]) * normal[1];
    if height.abs() < 0.0001 {
        return;
    }
    s.g = [a, [a[0] + height * normal[0], a[1] + height * normal[1]]];
    let base = std::array::from_fn::<_, 3, _>(|i| 0.5 * (s.f[0][i] + s.f[1][i]));
    let profile = [-0.31, -0.08, 0.20, 0.38, 0.12, -0.11, -0.32];
    s.f = Arc::new(
        profile
            .into_iter()
            .map(|gain: f64| {
                let rgb = base.map(|v| {
                    if gain >= 0. {
                        mix(v, 0.94, gain)
                    } else {
                        v * (1. + gain)
                    }
                });
                [rgb[0], rgb[1], rgb[2], 1.]
            })
            .collect(),
    );
    s.w = 1.1;
    s.s = s.f.clone();
}

// On the horizontal tin tray, the candle interrupts the broad studio return
// and adds an amber reflection around its foot while the wick burns.
fn tray_colors(flame: f64) -> Vec<Color> {
    (0..=16)
        .map(|i| {
            let x = (i as f64 - 8.) / 8.;
            let light = 0.24 + 0.33 * studio::reflection(x, 0.6, 0.28)
                - 0.14 * studio::lobe(x - 0.11, 0.23);
            let warm = 0.34 * flame.clamp(0., 1.5) * studio::lobe(x, 0.36);
            [
                light + warm,
                light * 0.99 + 0.57 * warm,
                light * 0.96 + 0.20 * warm,
                1.,
            ]
        })
        .collect()
}

fn shade_wire(s: &mut Shape) {
    // The paired outlines preserve the wire gauge and the bends. Across
    // the wire, the nearer lip reflects the same upper-left softbox.
    if s.w >= 2.
        && s.s[0][3] > 0.
        && let Some(path) = s.p.first()
        && let (Some(a), Some(b)) = (path.first(), path.last())
    {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let len = dx.hypot(dy);
        if len > 0.001 {
            let side = if 0.52 * dy + 0.61 * dx >= 0. { 1. } else { -1. };
            let k = side * s.w * 0.005 / len;
            s.g = [
                [a[0] - dy * k, a[1] + dx * k],
                [a[0] + dy * k, a[1] - dx * k],
            ];
            let opacity = s.s[0][3];
            s.s = Arc::new(vec![
                [0.54, 0.56, 0.56, opacity],
                [0.87, 0.89, 0.87, opacity],
                [0.42, 0.46, 0.47, opacity],
                [0.16, 0.18, 0.20, opacity],
            ]);
        }
    }
}

// Recover the normal of each stamped annular band from its two meridian
// stations. Lighting the section normal gives the rolled lip its rounded edge.
fn formed_sheet(s: &mut Shape, start: f64, profile: &str) {
    let a = start.to_radians();
    let Some(path) = s.p.first().filter(|p| p.len() == 16) else {
        return;
    };
    let radial_change = (path[12][0] - path[0][0]) / a.cos();
    let height_change =
        path[12][1] - path[0][1] + radial_change * 12_f64.to_radians().sin() * a.sin();
    let length = height_change.hypot(radial_change);
    if !length.is_finite() || length < 1e-8 {
        return;
    }
    let (radial, ny) = (height_change / length, -radial_change / length);
    let painted = s.f[0][1] > 2. * s.f[0][0];
    let span = if profile == "mouth" { 12. } else { 20. };
    let stops = [start, start + 0.5 * span, start + span].map(|angle| {
        let (az, ax) = angle.to_radians().sin_cos();
        let (nx, nz) = (radial * ax, radial * az);
        if profile == "elastic" {
            let light = studio::diffuse(nx, ny, nz);
            return [
                0.42 + 0.51 * light,
                0.21 + 0.46 * light,
                0.084 + 0.26 * light,
                1.,
            ];
        }
        if profile.starts_with("latex-") {
            let light = studio::diffuse(-nx, -ny, -nz);
            let sheen = 0.12 * studio::reflection(-nx, -ny, 0.25);
            return [
                0.048 + sheen,
                0.21 + 0.32 * light + sheen,
                0.16 + 0.25 * light + sheen,
                1.,
            ];
        }
        let light = studio::diffuse(nx, ny, nz);
        let reflection = studio::reflection(nx, ny, if painted { 0.22 } else { 0.085 });
        if painted && 0.208 * ny + 0.978 * nz >= 0. {
            let sheen = 0.13 * reflection;
            [
                0.023 + sheen,
                0.19 + 0.23 * light + sheen,
                0.081 + sheen,
                1.,
            ]
        } else {
            let v = (0.16 + 0.49 * light + 0.36 * reflection).min(0.98);
            [v * 0.97, v, 0.020 + 0.98 * v, 1.]
        }
    });
    s.f = Arc::new(stops.to_vec());
    s.s = s.f.clone();
}

pub(super) fn prepare(id: &str, s: &mut Shape) {
    if let Some((_, surface)) = id.split_once("/formed/")
        && let Some(angle) = id.rsplit('/').next().and_then(|a| a.parse().ok())
    {
        formed_sheet(s, angle, surface.split('/').next().unwrap_or_default());
        return;
    }
    if id == "/5/lid" {
        s.g = [[-4.72, 2.78], [-3.58, 2.78]];
        s.f = Arc::new(vec![
            [0.24, 0.25, 0.27, 1.],
            [0.58, 0.60, 0.62, 1.],
            [0.37, 0.39, 0.40, 1.],
        ]);
        s.s = s.f.clone();
        return;
    }
    if group(id) == "5" {
        red_housing(id, s);
        return;
    }
    if id == "/10/0" {
        // The dome flattens into the same upward-facing aluminium at its centre.
        let v =
            0.16 + 0.49 * studio::diffuse(0., 1., 0.) + 0.36 * studio::reflection(0., 1., 0.085);
        s.f = Arc::new(vec![[v * 0.97, v, 0.020 + 0.98 * v, 1.]]);
        s.s = s.f.clone();
        return;
    }
    if id == "/0/68" {
        s.g = [[-5.34, -2.68], [-2.96, -2.68]];
        s.f = Arc::new(tray_colors(0.));
        s.s = s.f.clone();
        return;
    }
    if id == "/25/42" {
        // The top surface and its melt pool follow the receding wax.
        s.g = [[-4.40, -2.13], [-3.90, -2.13]];
        s.f = Arc::new(vec![
            [0.87, 0.82, 0.66, 1.],
            [0.98, 0.92, 0.74, 1.],
            [0.75, 0.66, 0.46, 1.],
            [0.66, 0.54, 0.35, 1.],
            [0.82, 0.74, 0.55, 1.],
            [0.96, 0.89, 0.70, 1.],
        ]);
        return;
    }
    if id == "/23/14/0/3" {
        // The foil is a plane. A stationary softbox and a narrow spectral
        // return sit underneath the separate rotating pin and hub geometry.
        let opacity = 0.94;
        s.g = [[-3.40, 2.68], [-2.00, 1.44]];
        s.f = Arc::new(vec![
            [0.25, 0.29, 0.33, opacity],
            [0.43, 0.49, 0.53, opacity],
            [0.75, 0.82, 0.84, opacity],
            [0.94, 0.95, 0.91, opacity],
            [0.73, 0.77, 0.78, opacity],
            [0.36, 0.40, 0.45, opacity],
            [0.24, 0.27, 0.31, opacity],
            [0.39, 0.41, 0.48, opacity],
            [0.60, 0.58, 0.62, opacity],
            [0.66, 0.69, 0.62, opacity],
            [0.46, 0.54, 0.55, opacity],
            [0.32, 0.37, 0.42, opacity],
        ]);
        return;
    }
    let part = group(id);
    let c = s.f[0];
    let radius = match part {
        "0" | "1" | "2" | "3" => 1.187,
        "14" | "15" | "16" | "17" => 1.05,
        "20" => 0.28,
        "25" => 0.27,
        _ => 0.644,
    };
    let normal_x = |x: f64| ((x + 4.15) / radius).clamp(-1., 1.);
    let nx = normal_x((s.g[0][0] + s.g[1][0]) * 0.5);
    // The jacket floor is one flat sheet. Use a shared reflection across
    // its coplanar patches so polygon edges don't break into bright teeth.
    if part == "14" && s.f.len() == 1 && c[0] == 0. {
        s.g = [[-5.20, 0.], [-3.10, 0.]];
        s.f = Arc::new(vec![
            [0.40, 0.42, 0.43, 1.],
            [0.53, 0.55, 0.56, 1.],
            [0.33, 0.35, 0.36, 1.],
        ]);
        s.s = s.f.clone();
        return;
    }
    if part == "15" {
        // The water plane reflects a strip of sky near the far meniscus.
        let [x, y] = s.g[0];
        let glint = studio::lobe(y - 0.58 + 0.17 * nx, 0.033) * studio::lobe(x + 4.55, 0.64);
        for color in Arc::make_mut(&mut s.f) {
            *color = [
                0.14 + 0.56 * glint,
                0.45 + 0.39 * glint,
                0.53 + 0.34 * glint,
                (1.45 * color[3] + 0.23 * glint).min(0.88),
            ];
        }
        return;
    }
    if matches!(id, "/23/11" | "/23/12") {
        s.w = 1.35;
        s.s = Arc::new(vec![[0.86, 0.87, 0.77, 0.83], [0.67, 0.72, 0.68, 0.69]]);
        return;
    }
    if part == "24" || id.starts_with("/23/0/") {
        shade_wire(s);
        return;
    }
    if part == "3" {
        // Each punched hole already has an open centre and an inner bevel.
        // Use the directed tangent of its rim to shade the thickness.
        if c[3] > 0.
            && let Some(path) = s.p.first()
            && path.len() >= 4
        {
            let dx = path[3][0] - path[0][0];
            let dy = path[3][1] - path[0][1];
            let light = ((-0.52 * dy - 0.61 * dx) / dx.hypot(dy).max(1e-9)).max(0.);
            let v = 0.17 + 0.63 * light;
            s.f = Arc::new(vec![[v, v * 0.99, v * 0.96, 1.]]);
        }
        return;
    }
    if matches!(part, "2" | "6" | "9" | "16" | "17") {
        let v = 0.48 + 0.48 * studio::reflection(nx, 0.45, 0.14);
        if c[3] > 0. {
            // Plane across the thickness of a sawn edge.
            let [x0, x1] = s.g.map(|p| p[0]);
            s.g = [[x0.min(x1), 0.], [x0.max(x1), 0.]];
            s.f = Arc::new(vec![
                [0.80, 0.81, 0.78, 1.],
                [0.52, 0.54, 0.52, 1.],
                [0.23, 0.25, 0.25, 1.],
            ]);
        }
        for edge in Arc::make_mut(&mut s.s) {
            edge[..3].copy_from_slice(&[v, v * 1.015, v * 1.025]);
        }
        return;
    }
    if !matches!(
        part,
        "0" | "1" | "7" | "8" | "10" | "13" | "14" | "19" | "20" | "25"
    ) {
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
            [0.08, 0.33, 0.30, 1.],
            [0.24, 0.55, 0.46, 1.],
            [0.52, 0.74, 0.63, 1.],
            [0.26, 0.60, 0.51, 1.],
            [0.11, 0.40, 0.34, 1.],
            [0.06, 0.25, 0.24, 1.],
        ]);
        return;
    }

    if part == "0" && s.f.len() == 2 && s.g[0][1] == s.g[1][1] {
        s.texture = tin_texture(s.g);
    }
    let metal = matches!(part, "0" | "1" | "8" | "14");
    let wall = s.f.len() == 2 && s.g[0][1] == s.g[1][1];
    let interior = wall && s.g[1][0] < s.g[0][0];
    let stops = Arc::make_mut(&mut s.f);
    let last = stops.len() - 1;
    for (i, color) in stops.iter_mut().enumerate() {
        let t = if last == 0 {
            0.5
        } else {
            i as f64 / last as f64
        };
        let nx = normal_x(mix(s.g[0][0], s.g[1][0], t));
        let nz = (1. - nx * nx).sqrt();
        // The inside of the far wall faces into the cavity. It sees less of
        // the studio and the reflected strip runs around the opposite normal.
        let normal = if interior { -nx } else { nx };
        let ny = if wall { 0. } else { 0.45 };
        let fill = studio::diffuse(normal, ny, nz);
        if metal {
            let shine = studio::reflection(normal, ny, 0.09);
            let sheet = if wall { 0.17 } else { 0.31 };
            let mut v = sheet + 0.29 * fill + 0.62 * shine;
            if interior {
                v = 0.06 + 0.77 * v;
            }
            if part == "8" {
                v *= 0.70;
            }
            color[..3].copy_from_slice(&[
                (v * 0.99).min(1.),
                v.min(1.),
                (0.018 + 0.99 * v).min(1.),
            ]);
        } else {
            let shine = studio::reflection(normal, ny, 0.21);
            let gloss = if part == "25" { 0.09 } else { 0.23 } * shine;
            let tint = if part == "25" {
                [1.05, 0.98, 0.84]
            } else {
                [1.; 3]
            };
            for (v, tint) in color[..3].iter_mut().zip(tint) {
                *v = (*v * (0.64 + 0.44 * fill) * tint + gloss).min(1.);
            }
        }
    }
    if matched_outline {
        if wall && metal && s.w > 0. {
            s.w = s.w.max(1.05);
        }
        s.s = s.f.clone();
    }
    if part == "1" && wall {
        folded_edge(s);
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
    if id == "/0/68" {
        let mut tray = (*s).clone();
        tray.cacheable = false;
        tray.f = Arc::new(tray_colors(p.flame_fraction));
        tray.s = tray.f.clone();
        return Some(Arc::new(tray));
    }
    if let Some(temps) = p.gas_temperatures {
        match group(id) {
            // Suspended air markers from the animated cutaway tracks.
            "33" | "34" => return Some(s),
            part @ ("11" | "12") => {
                let hot = part == "11";
                let temperature = temps[usize::from(!hot)];
                let strength = ((temperature - 275.) / 120.).clamp(0., 1.);
                let mut mist = (*s).clone();
                // The source is a projected vertical strip. Attach its inner
                // edge to the independently moving wool; the wall end stays put.
                let path = Arc::make_mut(&mut mist.p)
                    .first_mut()
                    .filter(|p| p.len() == 16)?;
                for (edge, segment) in path.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    for (i, point) in segment.iter_mut().enumerate() {
                        let t = i as f64 / 3.;
                        let upper = [0., t, 1., 1. - t][edge];
                        point[1] += p.wool_offset * if hot { upper } else { 1. - upper };
                    }
                }
                let x = path[0][0];
                let mut edges = [
                    [x, (path[0][1] + path[4][1]) * 0.5],
                    [x, (path[8][1] + path[12][1]) * 0.5],
                ];
                if !hot {
                    edges.reverse();
                }
                mist.g = edges;
                let rgb = if hot {
                    [1., 0.24, 0.20]
                } else {
                    [0.18, 0.56, 1.]
                };
                mist.f = [0.70 + 0.10 * strength, 0.60, 0.43, 0.18]
                    .map(|a| [rgb[0], rgb[1], rgb[2], a])
                    .to_vec()
                    .into();
                mist.w = 0.;
                mist.bounds = None;
                mist.cacheable = false;
                return Some(Arc::new(mist));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extinguishing_the_wick_removes_the_local_reflection_from_the_tray() {
        let assets = VectorAssets::bundled().unwrap();
        let tray = assets.objects.iter().find(|t| t.id == "/0/68").unwrap();
        assert!(!tray.background);
        let sample = |flame_fraction| {
            apply(
                &tray.id,
                assets.shapes[tray.samples[0] as usize].clone(),
                Pose {
                    flame_fraction,
                    ..Pose::default()
                },
            )
            .unwrap()
        };
        let lit = sample(1.);
        let dark = sample(0.);
        assert!(Arc::ptr_eq(&lit.p, &dark.p));
        let middle = lit.f.len() / 2;
        let red = lit.f[middle][0] - dark.f[middle][0];
        let blue = lit.f[middle][2] - dark.f[middle][2];
        assert!(red > 0.2 && blue < red / 2.);
        assert!((lit.f[0][0] - dark.f[0][0]).abs() < 0.001);
    }
}
