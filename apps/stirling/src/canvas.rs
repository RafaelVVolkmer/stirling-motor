//! Paint the depth-sorted Ranim surfaces with Canvas2D gradients and cubic paths.
use crate::scene::{Color, Frame, Shape, css_color};
use std::collections::HashMap;
use std::sync::Arc;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{CanvasGradient, CanvasRenderingContext2d, HtmlCanvasElement, Path2d};

#[derive(Clone, Copy)]
enum Surface {
    Frame,
    Background,
    Raster([f64; 2]),
}

enum Paint {
    Solid(String),
    Gradient(CanvasGradient),
}
struct PreparedPath {
    path: Path2d,
    fill: Option<Paint>,
    stroke: Option<Paint>,
    texture: Option<Paint>,
    // Own the identity: temporary frame addresses must never alias cached paths.
    _geometry: Arc<Vec<Vec<crate::scene::Point>>>,
}

// Cache only consecutive surfaces with the same rigid placement. A moving
// surface always splits a run, so compositing never changes depth order.
struct RasterRun {
    shapes: Vec<Arc<Shape>>,
    canvas: HtmlCanvasElement,
    origin: [f64; 2],
}

const RASTER_BYTES: usize = 32 * 1024 * 1024;
const RASTER_ENTRIES: usize = 2048;
const MIN_RASTER_SHAPES: usize = 4;

pub(crate) struct CanvasBackend {
    ctx: CanvasRenderingContext2d,
    pub(crate) scale: f64,
    paths: HashMap<usize, PreparedPath>,
    background: Option<(Arc<Vec<Arc<Shape>>>, HtmlCanvasElement)>,
    rasters: HashMap<(usize, usize), RasterRun>,
    raster_order: HashMap<usize, usize>,
    raster_bytes: usize,
}

impl CanvasBackend {
    pub(crate) fn raster_cache_usage(&self) -> (usize, usize) {
        (self.raster_bytes, self.rasters.len())
    }

    pub(crate) fn new(canvas: HtmlCanvasElement, scale: f64) -> Result<Self, JsValue> {
        Self::with_size(canvas, (1600. * scale) as u32, (700. * scale) as u32, scale)
    }

    fn with_size(
        canvas: HtmlCanvasElement,
        width: u32,
        height: u32,
        scale: f64,
    ) -> Result<Self, JsValue> {
        canvas.set_width(width);
        canvas.set_height(height);
        let ctx: CanvasRenderingContext2d = canvas
            .get_context("2d")?
            .ok_or_else(|| JsValue::from_str("Canvas2D indisponível"))?
            .dyn_into()?;
        ctx.set_line_join("round");
        ctx.set_line_cap("round");
        Ok(Self {
            ctx,
            scale,
            paths: HashMap::new(),
            background: None,
            rasters: HashMap::new(),
            raster_order: HashMap::new(),
            raster_bytes: 0,
        })
    }

    fn paint(&self, colors: &[Color], axis: [crate::scene::Point; 2]) -> Result<Paint, JsValue> {
        if colors.len() == 1 {
            return Ok(Paint::Solid(css_color(colors[0])));
        }
        let g = self
            .ctx
            .create_linear_gradient(axis[0][0], axis[0][1], axis[1][0], axis[1][1]);
        for (i, &c) in colors.iter().enumerate() {
            g.add_color_stop((i as f64 / (colors.len() - 1) as f64) as f32, &css_color(c))?;
        }
        Ok(Paint::Gradient(g))
    }

    fn prepare(&self, shape: &Shape) -> Result<PreparedPath, JsValue> {
        let path = Path2d::new()?;
        for points in shape.p.iter() {
            if points.is_empty() {
                continue;
            }
            path.move_to(points[0][0], points[0][1]);
            for c in points.as_chunks::<4>().0 {
                path.bezier_curve_to(c[1][0], c[1][1], c[2][0], c[2][1], c[3][0], c[3][1]);
            }
            let last = points.last().unwrap();
            if (points[0][0] - last[0]).abs() + (points[0][1] - last[1]).abs() < 1e-6 {
                path.close_path();
            }
        }
        let visible = |colors: &[Color]| colors.iter().any(|c| c[3] > 0.0001);
        Ok(PreparedPath {
            path,
            fill: if visible(&shape.f) {
                Some(self.paint(&shape.f, shape.g)?)
            } else {
                None
            },
            stroke: if shape.w > 0. && visible(&shape.s) {
                Some(self.paint(&shape.s, shape.g)?)
            } else {
                None
            },
            texture: self.texture(shape)?,
            _geometry: shape.p.clone(),
        })
    }

    fn texture(&self, shape: &Shape) -> Result<Option<Paint>, JsValue> {
        shape
            .texture
            .as_ref()
            .map(|t| self.paint(t.colors, t.axis))
            .transpose()
    }

    fn fill(&self, fill: &Paint, path: Option<&Path2d>) {
        match fill {
            Paint::Solid(c) => self.ctx.set_fill_style_str(c),
            Paint::Gradient(g) => self.ctx.set_fill_style_canvas_gradient(g),
        }
        if let Some(path) = path {
            self.ctx.fill_with_path_2d(path);
        } else {
            self.ctx.fill();
        }
    }

    fn draw_paint(
        &self,
        shape: &Shape,
        fill: Option<&Paint>,
        stroke: Option<&Paint>,
        texture: Option<&Paint>,
        path: Option<&Path2d>,
    ) {
        if let Some(fill) = fill {
            self.fill(fill, path);
        }
        if let Some(stroke) = stroke {
            self.ctx.set_line_width(shape.w * 0.01);
            match stroke {
                Paint::Solid(c) => self.ctx.set_stroke_style_str(c),
                Paint::Gradient(g) => self.ctx.set_stroke_style_canvas_gradient(g),
            }
            if let Some(path) = path {
                self.ctx.stroke_with_path(path);
            } else {
                self.ctx.stroke();
            }
        }
        if let Some(texture) = texture {
            self.fill(texture, path);
        }
    }

    fn draw(&self, path: &PreparedPath, shape: &Shape) {
        self.draw_paint(
            shape,
            path.fill.as_ref(),
            path.stroke.as_ref(),
            path.texture.as_ref(),
            Some(&path.path),
        );
    }

    fn draw_dynamic(&self, shape: &Shape) -> Result<(), JsValue> {
        // A deforming surface has no reusable Path2D. Use the context's current
        // path instead of allocating ~800 short-lived JS/native objects/frame.
        self.ctx.begin_path();
        for points in shape.p.iter().filter(|p| !p.is_empty()) {
            self.ctx.move_to(points[0][0], points[0][1]);
            for c in points.as_chunks::<4>().0 {
                self.ctx
                    .bezier_curve_to(c[1][0], c[1][1], c[2][0], c[2][1], c[3][0], c[3][1]);
            }
            let last = points.last().unwrap();
            if (points[0][0] - last[0]).abs() + (points[0][1] - last[1]).abs() < 1e-6 {
                self.ctx.close_path();
            }
        }
        let visible = |colors: &[Color]| colors.iter().any(|c| c[3] > 0.0001);
        let fill = if visible(&shape.f) {
            Some(self.paint(&shape.f, shape.g)?)
        } else {
            None
        };
        let shared_stroke = shape.w > 0. && shape.s == shape.f;
        let stroke = if shape.w > 0. && !shared_stroke && visible(&shape.s) {
            Some(self.paint(&shape.s, shape.g)?)
        } else {
            None
        };
        self.draw_paint(
            shape,
            fill.as_ref(),
            if shared_stroke {
                fill.as_ref()
            } else {
                stroke.as_ref()
            },
            self.texture(shape)?.as_ref(),
            None,
        );
        Ok(())
    }

    fn draw_shapes(&mut self, shapes: &[Arc<Shape>]) -> Result<(), JsValue> {
        self.draw_vectors(shapes, Surface::Frame)
    }

    fn draw_vectors(&mut self, shapes: &[Arc<Shape>], surface: Surface) -> Result<(), JsValue> {
        let mut offset = f64::NAN;
        for shape in shapes {
            let (origin, placement) = match surface {
                Surface::Raster(origin) => (origin, 0.),
                Surface::Frame | Surface::Background => ([800., 360.], shape.offset_y),
            };
            if offset != placement {
                offset = placement;
                self.ctx.set_transform(
                    100. * self.scale,
                    0.,
                    0.,
                    -100. * self.scale,
                    origin[0] * self.scale,
                    (origin[1] - 100. * offset) * self.scale,
                )?;
            }
            // A layer retains its pixels. Paths built just to paint that layer have no second use.
            if matches!(surface, Surface::Frame) && shape.cacheable {
                let key = Arc::as_ptr(&shape.p) as usize;
                if !self.paths.contains_key(&key) {
                    let path = self.prepare(shape)?;
                    self.paths.insert(key, path);
                }
                self.draw(&self.paths[&key], shape);
            } else {
                self.draw_dynamic(shape)?;
            }
        }
        Ok(())
    }

    fn draw_cached(&mut self, shapes: &[Arc<Shape>]) -> Result<(), JsValue> {
        if self.raster_order.is_empty() {
            let mut groups = HashMap::<u64, usize>::new();
            for shape in shapes.iter().filter(|s| s.cacheable) {
                let index = groups.entry(shape.offset_y.to_bits()).or_default();
                self.raster_order
                    .insert(Arc::as_ptr(&shape.p) as usize, *index);
                *index += 1;
            }
        }
        let mut start = 0;
        let mut vector_start = 0;
        while start < shapes.len() {
            let mut end = start + 1;
            if shapes[start].cacheable {
                while end < shapes.len()
                    && shapes[end].cacheable
                    && shapes[end].offset_y == shapes[start].offset_y
                {
                    end += 1;
                }
            }
            // Aligned blocks retain their identities when other surfaces move
            // through a run. Caching whole variable runs would churn each frame.
            while start < end {
                let mut size = 1;
                if let Some(&index) = self
                    .raster_order
                    .get(&(Arc::as_ptr(&shapes[start].p) as usize))
                {
                    while size < 128 && index % (size * 2) == 0 && start + size * 2 <= end {
                        size *= 2;
                    }
                }
                let run = &shapes[start..start + size];
                if size >= MIN_RASTER_SHAPES {
                    if vector_start < start {
                        self.draw_shapes(&shapes[vector_start..start])?;
                    }
                    vector_start = if self.draw_raster(run)? {
                        start + size
                    } else {
                        start
                    };
                }
                start += size;
            }
        }
        if vector_start < shapes.len() {
            self.draw_shapes(&shapes[vector_start..])?;
        }
        Ok(())
    }

    fn draw_raster(&mut self, shapes: &[Arc<Shape>]) -> Result<bool, JsValue> {
        let key = (Arc::as_ptr(&shapes[0].p) as usize, shapes.len());
        // Check the complete sequence as well as the key. Owning the surfaces
        // prevents allocator address reuse from producing a false cache hit.
        let hit = self.rasters.get(&key).is_some_and(|r| {
            r.shapes.len() == shapes.len()
                && r.shapes.iter().zip(shapes).all(|(a, b)| {
                    Arc::ptr_eq(&a.p, &b.p)
                        && Arc::ptr_eq(&a.f, &b.f)
                        && Arc::ptr_eq(&a.s, &b.s)
                        && a.w == b.w
                        && a.g == b.g
                })
        });
        if !hit {
            // Once full, retain the admitted blocks and draw misses as vectors.
            // Evicting during motion causes repeated rasterization and stalls.
            if self.rasters.contains_key(&key) || self.rasters.len() >= RASTER_ENTRIES {
                return Ok(false);
            }
            let mut min = [f64::INFINITY; 2];
            let mut max = [f64::NEG_INFINITY; 2];
            for shape in shapes {
                let b = crate::scene::shape_bounds(shape);
                min[0] = min[0].min(b[0]);
                min[1] = min[1].min(b[1] + 100. * shape.offset_y);
                max[0] = max[0].max(b[2]);
                max[1] = max[1].max(b[3] + 100. * shape.offset_y);
            }
            let origin = min.map(|v| (v * self.scale).floor());
            let width = ((max[0] * self.scale).ceil() - origin[0]) as u32;
            let height = ((max[1] * self.scale).ceil() - origin[1]) as u32;
            let Some(bytes) = (width as usize)
                .checked_mul(height as usize)
                .and_then(|n| n.checked_mul(4))
            else {
                return Ok(false);
            };
            if width == 0 || height == 0 || bytes > RASTER_BYTES {
                return Ok(false);
            }
            if self.raster_bytes + bytes > RASTER_BYTES {
                return Ok(false);
            }
            let canvas: HtmlCanvasElement = web_sys::window()
                .unwrap()
                .document()
                .unwrap()
                .create_element("canvas")?
                .dyn_into()?;
            let mut layer = Self::with_size(canvas.clone(), width, height, self.scale)?;
            layer.draw_vectors(
                shapes,
                Surface::Raster([800. - origin[0] / self.scale, 360. - origin[1] / self.scale]),
            )?;
            let raster = RasterRun {
                shapes: shapes.to_vec(),
                canvas,
                origin,
            };
            self.rasters.insert(key, raster);
            self.raster_bytes += bytes;
        }
        let raster = self.rasters.get(&key).unwrap();
        self.ctx.set_transform(1., 0., 0., 1., 0., 0.)?;
        self.ctx.draw_image_with_html_canvas_element(
            &raster.canvas,
            raster.origin[0],
            raster.origin[1] - 100. * self.scale * shapes[0].offset_y,
        )?;
        Ok(true)
    }

    pub(crate) fn render(&mut self, frame: &Frame) -> Result<(), JsValue> {
        if self
            .background
            .as_ref()
            .is_none_or(|(shapes, _)| !Arc::ptr_eq(shapes, &frame.background))
        {
            let canvas: HtmlCanvasElement = web_sys::window()
                .unwrap()
                .document()
                .unwrap()
                .create_element("canvas")?
                .dyn_into()?;
            let mut layer = Self::new(canvas.clone(), self.scale)?;
            layer.ctx.set_fill_style_str("#161616");
            layer
                .ctx
                .fill_rect(0., 0., 1600. * self.scale, 700. * self.scale);
            layer.draw_vectors(&frame.background, Surface::Background)?;
            self.background = Some((frame.background.clone(), canvas));
            self.paths.clear();
            self.rasters.clear();
            self.raster_order.clear();
            self.raster_bytes = 0;
        }
        self.ctx.set_transform(1., 0., 0., 1., 0., 0.)?;
        self.ctx.draw_image_with_html_canvas_element(
            &self.background.as_ref().unwrap().1,
            0.,
            0.,
        )?;
        let result = self.draw_cached(&frame.shapes);
        debug_assert!(self.raster_cache_usage().0 <= RASTER_BYTES);
        result
    }
}
