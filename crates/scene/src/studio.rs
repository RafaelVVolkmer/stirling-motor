//! Fixed-camera studio lighting in screen coordinates (positive y is up).
pub(crate) fn lobe(offset: f64, width: f64) -> f64 {
    (-(offset / width).powi(2)).exp()
}

/// Two reflected area lights, separated by the dark studio behind the camera.
/// Rough coatings spread the reflection across a wider range of surface normals.
pub(crate) fn reflection(nx: f64, ny: f64, roughness: f64) -> f64 {
    let key = lobe(nx + 0.52 - 0.23 * ny, 0.23 + roughness);
    let rim = lobe(nx - 0.83, 0.105 + 0.5 * roughness);
    (0.83 * key + 0.45 * rim) * (0.9 + 0.1 * ny)
}

pub(crate) fn diffuse(nx: f64, ny: f64, nz: f64) -> f64 {
    (0.22 + 0.78 * (-0.52 * nx + 0.61 * ny + 0.60 * nz).max(0.)).min(1.)
}
