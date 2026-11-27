use super::*;
use ranim_core::animation::Eval;
use ranim_core::components::rgba::Rgba;
use ranim_core::components::width::Width;
use ranim_core::core_item::{
    CoreItem,
    vitem::{Basis2d, VItem},
};
use ranim_core::glam::{DVec3, Vec4};
use ranim_core::utils::bezier::PathBuilder;
use ranim_core::{Extract, RanimScene, SealedRanimScene};
use std::any::Any;
impl Extract for Frame {
    type Target = CoreItem;
    fn extract_into(&self, output: &mut Vec<CoreItem>) {
        // Standard Ranim core items are available to alternative renderers.
        // Canvas2D uses the richer material data directly, preserving gradients.
        for shape in self.all_shapes() {
            for path in shape.p.iter() {
                if path.len() < 4 {
                    continue;
                }
                let mut builder = PathBuilder::new();
                let v = |p: Point| DVec3::new(p[0], p[1] + shape.offset_y, shape.z * 0.00001);
                builder.move_to(v(path[0]));
                for cubic in path.as_chunks::<4>().0 {
                    builder.cubic_to(v(cubic[1]), v(cubic[2]), v(cubic[3]));
                }
                let pts = builder.vpoints().to_vec();
                let n = pts.len().div_ceil(2);
                let color = |c: Color| {
                    Rgba(Vec4::new(
                        c[0] as f32,
                        c[1] as f32,
                        c[2] as f32,
                        c[3] as f32,
                    ))
                };
                output.push(CoreItem::VItem(VItem {
                    origin: pts[0].as_vec3(),
                    basis: Basis2d::default(),
                    points: pts.into_iter().map(|p| p.as_vec3().extend(0.)).collect(),
                    fill_rgbas: vec![color(shape.f[0]); n],
                    stroke_rgbas: vec![color(shape.s[0]); n],
                    stroke_widths: vec![Width(shape.w as f32); n],
                }));
            }
        }
    }
}

struct Rotation {
    assets: Arc<VectorAssets>,
}
impl Eval<Frame> for Rotation {
    fn eval_alpha(&self, alpha: f64) -> Frame {
        self.assets
            .evaluate_pose(alpha * 360.0, Some(Pose::reference()))
    }
}

pub struct EngineScene {
    scene: SealedRanimScene,
    assets: Arc<VectorAssets>,
}
impl EngineScene {
    pub fn new(assets: VectorAssets) -> Self {
        let assets = Arc::new(assets);
        let mut scene = RanimScene::new();
        let id = scene.insert_empty();
        scene.timeline_mut(id).play(
            Rotation {
                assets: assets.clone(),
            }
            .into_animation_cell()
            .with_duration(8.0),
        );
        Self {
            scene: scene.seal(),
            assets,
        }
    }
    pub fn bundled() -> Result<Self, String> {
        Ok(Self::new(VectorAssets::bundled()?))
    }
    pub fn frame(&self, angle_deg: f64) -> Frame {
        let seconds = angle_deg.rem_euclid(360.) / 360. * 8.;
        let (_, item) = self
            .scene
            .timelines_iter()
            .next()
            .unwrap()
            .eval_at_sec(seconds)
            .unwrap();
        let any: &dyn Any = &*item.0;
        any.downcast_ref::<Frame>()
            .expect("Ranim deve retornar um Frame da cena Stirling")
            .clone()
    }
    pub fn physical_frame(&self, degrees: f64, pose: crate::Pose) -> Frame {
        if pose == Pose::reference() {
            self.frame(degrees)
        } else {
            self.assets.evaluate_pose(degrees, Some(pose))
        }
    }
    pub fn exterior_view(&self) -> Result<VectorAssets, String> {
        self.assets.exterior_view()
    }
    pub fn ranim_scene(&self) -> &SealedRanimScene {
        &self.scene
    }
}
