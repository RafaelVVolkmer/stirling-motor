//! Shared interaction geometry. Fixed parts are stored once, not in 121 frames.
use serde::{Deserialize, de::Error};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Deserialize)]
#[cfg_attr(test, derive(PartialEq))]
pub struct PartMeta {
    pub key: String,
    pub label: String,
    pub label_box: [f64; 4],
    pub label_anchor: [f64; 2],
    pub label_font_size: f64,
    pub priority: i32,
    pub hit_width: f64,
    #[serde(rename = "static")]
    pub fixed: bool,
}
#[derive(Clone, Deserialize)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Polyline {
    pub closed: bool,
    pub points: Vec<[f64; 2]>,
}
#[derive(Clone, Deserialize)]
#[cfg_attr(test, derive(PartialEq))]
pub struct PartFrame {
    pub outline: Vec<Polyline>,
    pub hit: Vec<Polyline>,
    #[serde(default)]
    pub leader: Vec<[f64; 2]>,
}
#[derive(Clone, Deserialize)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Frame {
    pub parts: BTreeMap<String, PartFrame>,
}
#[derive(Clone, Deserialize)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Interaction {
    pub parts: Vec<PartMeta>,
    pub frames: Vec<Frame>,
    #[serde(default)]
    pub fixed_parts: BTreeMap<String, PartFrame>,
    #[serde(default)]
    pub exterior_parts: BTreeMap<String, PartFrame>,
    #[serde(default)]
    pub red_window: Vec<[f64; 2]>,
}
impl Interaction {
    /// Load the compiled hit geometry for the lesson.
    pub fn bundled() -> Result<Self, String> {
        crate::scene::packed::interaction()
    }
    pub fn from_json(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        let data: Self = serde_json::from_slice(bytes)?;
        if data.parts.len() != 14
            || data.frames.len() < 2
            || data
                .parts
                .iter()
                .map(|p| &p.key)
                .collect::<BTreeSet<_>>()
                .len()
                != 14
        {
            return Err(serde_json::Error::custom("Mapa de peças incompleto"));
        }
        for (index, _) in data.frames.iter().enumerate() {
            for meta in &data.parts {
                if data.part(index, &meta.key).is_none() {
                    return Err(serde_json::Error::custom("Amostra de peça ausente"));
                }
            }
        }
        Ok(data)
    }
    pub fn part(&self, index: usize, key: &str) -> Option<&PartFrame> {
        self.frames
            .get(index)?
            .parts
            .get(key)
            .or_else(|| self.fixed_parts.get(key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compiled_map_matches_every_source_geometry_and_label() {
        let source = Interaction::from_json(&crate::scene::bundled_interaction().unwrap()).unwrap();
        assert!(source == Interaction::bundled().unwrap());
    }
    #[test]
    fn compact_and_legacy_maps_resolve_identical_geometry() {
        let bytes = crate::scene::bundled_interaction().unwrap();
        let compact = Interaction::from_json(&bytes).unwrap();
        assert_eq!(compact.fixed_parts.len(), 6);
        for i in 0..compact.frames.len() {
            for meta in &compact.parts {
                assert!(compact.part(i, &meta.key).is_some());
                if meta.fixed {
                    assert!(!compact.frames[i].parts.contains_key(&meta.key));
                    assert!(std::ptr::eq(
                        compact.part(0, &meta.key).unwrap(),
                        compact.part(i, &meta.key).unwrap()
                    ));
                }
            }
        }
        let mut legacy: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let fixed = legacy
            .as_object_mut()
            .unwrap()
            .remove("fixed_parts")
            .unwrap();
        for frame in legacy["frames"].as_array_mut().unwrap() {
            frame["parts"]
                .as_object_mut()
                .unwrap()
                .extend(fixed.as_object().unwrap().clone());
        }
        let decoded = Interaction::from_json(&serde_json::to_vec(&legacy).unwrap()).unwrap();
        assert!(decoded.fixed_parts.is_empty());
        for i in 0..compact.frames.len() {
            for meta in &compact.parts {
                let a = compact.part(i, &meta.key).unwrap();
                let b = decoded.part(i, &meta.key).unwrap();
                assert_eq!(a.leader, b.leader);
                for (a, b) in a
                    .outline
                    .iter()
                    .chain(&a.hit)
                    .zip(b.outline.iter().chain(&b.hit))
                {
                    assert_eq!(a.closed, b.closed);
                    assert_eq!(a.points, b.points);
                }
            }
        }
    }
    #[test]
    fn lower_can_hit_and_highlight_follow_the_same_disconnected_boundaries() {
        let map = Interaction::from_json(&crate::scene::bundled_interaction().unwrap()).unwrap();
        let lower = map.part(0, "lower_shell").unwrap();
        let loops: Vec<_> = lower.outline.iter().filter(|p| p.closed).collect();
        assert!(loops.len() > 1);
        assert_eq!(loops.len(), lower.hit.len());
        for (outline, hit) in loops.into_iter().zip(&lower.hit) {
            assert_eq!(outline.points, hit.points);
            for (&a, &b) in outline
                .points
                .iter()
                .zip(outline.points.iter().cycle().skip(1))
            {
                // A long axial cut is vertical. A diagonal joining the back
                // rim to the front wall crosses the open area of the tin.
                assert!((a[1] - b[1]).abs() < 100. || (a[0] - b[0]).abs() < 1.);
            }
        }
    }

    #[test]
    fn missing_frames_and_parts_are_rejected_before_animation() {
        for bytes in [
            b"{}".as_slice(),
            b"null",
            b"[]",
            b"{\"parts\":[],\"frames\":[]}",
        ] {
            assert!(Interaction::from_json(bytes).is_err());
        }
        let mut data: serde_json::Value =
            serde_json::from_slice(&crate::scene::bundled_interaction().unwrap()).unwrap();
        data["frames"][0]["parts"].as_object_mut().unwrap().clear();
        assert!(Interaction::from_json(&serde_json::to_vec(&data).unwrap()).is_err());
    }
}
