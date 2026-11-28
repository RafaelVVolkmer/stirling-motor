//! Pack the maintained decimal JSON at compile time. Neighbouring angles of a
//! track usually have the same topology and many identical coordinate deltas.
#[path = "src/scene/prediction.rs"]
mod prediction;
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use prediction::{Prediction, SCALE};
use serde::Deserialize;
use serde_json::Value;
use std::{
    env, fs,
    io::{Read, Write},
    path::Path,
};

#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
    prediction: Prediction,
}
impl Writer {
    fn uint(&mut self, mut n: u32) {
        while n >= 128 {
            self.bytes.push((n as u8) | 128);
            n >>= 7;
        }
        self.bytes.push(n as u8);
    }
    fn size(&mut self, n: usize) {
        self.uint(n.try_into().unwrap());
    }
    fn blob(&mut self, data: &[u8]) {
        self.size(data.len());
        self.bytes.extend_from_slice(data);
    }
    fn numbers(&mut self, data: impl IntoIterator<Item = f64>) {
        for v in data {
            let scaled = (v * SCALE).round() as i32;
            let (previous, prior_displacement) = self.prediction.next();
            let change = scaled.wrapping_sub(*previous);
            let delta = change.wrapping_sub(*prior_displacement);
            *previous = scaled;
            *prior_displacement = change;
            let code = ((delta << 1) ^ (delta >> 31)) as u32;
            if (f64::from(scaled) / SCALE).to_bits() == v.to_bits() && code != u32::MAX {
                self.uint(code);
            } else {
                self.uint(u32::MAX);
                self.bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    fn points(&mut self, points: &[[f64; 2]]) {
        self.size(points.len());
        self.numbers(points.iter().flatten().copied());
    }
    fn shape(&mut self, s: &Surface) {
        self.prediction.begin_sample();
        self.size(s.p.len());
        for path in &s.p {
            self.points(path);
        }
        for colors in [&s.f, &s.s] {
            self.size(colors.len());
            self.numbers(colors.iter().flatten().copied());
        }
        self.numbers(s.g.iter().flatten().copied());
        self.numbers([s.w, s.z]);
    }
    fn finish(self, name: &str) {
        let file =
            fs::File::create(Path::new(&env::var_os("OUT_DIR").unwrap()).join(name)).unwrap();
        let mut gzip = GzEncoder::new(file, Compression::best());
        gzip.write_all(&self.bytes).unwrap();
        gzip.finish().unwrap();
    }
}

#[derive(Deserialize)]
struct Track {
    id: String,
    samples: Vec<i32>,
}
#[derive(Deserialize)]
struct Surface {
    p: Vec<Vec<[f64; 2]>>,
    f: Vec<[f64; 4]>,
    s: Vec<[f64; 4]>,
    g: [[f64; 2]; 2],
    w: f64,
    z: f64,
}
#[derive(Deserialize)]
struct Scene {
    angle_step: f64,
    objects: Vec<Track>,
    shapes: Vec<Surface>,
}

fn vectors() {
    let scene: Scene = load("assets/motor.vectors.json.gz");
    let mut out = Writer::default();
    out.bytes.extend_from_slice(&scene.angle_step.to_le_bytes());
    out.size(scene.shapes.len());
    out.size(scene.objects.len());
    let mut written = vec![false; scene.shapes.len()];
    for track in &scene.objects {
        out.blob(track.id.as_bytes());
        out.size(track.samples.len());
        out.prediction.begin_track();
        for run in track.samples.chunk_by(|a, b| a == b) {
            out.size(run.len());
            let index = run[0];
            out.uint(u32::try_from(index + 1).unwrap());
            if index < 0 || std::mem::replace(&mut written[index as usize], true) {
                continue;
            }
            out.shape(&scene.shapes[index as usize]);
        }
    }
    out.prediction.begin_track();
    for (shape, stored) in scene.shapes.iter().zip(written) {
        if !stored {
            out.shape(shape);
        }
    }
    out.finish("vectors.bin.gz");
}

#[derive(Deserialize, PartialEq)]
struct Line {
    closed: bool,
    points: Vec<[f64; 2]>,
}
#[derive(Deserialize)]
struct Part {
    hit: Vec<Line>,
    outline: Vec<Line>,
    leader: Vec<[f64; 2]>,
}
#[derive(Deserialize)]
struct Frame {
    parts: std::collections::BTreeMap<String, Part>,
}
#[derive(Deserialize)]
struct Map {
    frames: Vec<Frame>,
    #[serde(flatten)]
    metadata: serde_json::Map<String, Value>,
}

fn interaction() {
    let mut map: Map = load("assets/interaction.json.gz");
    let mut out = Writer::default();
    map.metadata.insert("frames".into(), Value::Array(vec![]));
    out.blob(&serde_json::to_vec(&map.metadata).unwrap());
    out.size(map.frames.len());
    let keys: std::collections::BTreeSet<_> =
        map.frames.iter().flat_map(|f| f.parts.keys()).collect();
    out.size(keys.len());
    for key in keys {
        out.blob(key.as_bytes());
        out.prediction.begin_track();
        for frame in &map.frames {
            let part = frame.parts.get(key);
            out.bytes.push(u8::from(part.is_some()));
            let Some(p) = part else { continue };
            out.prediction.begin_sample();
            out.points(&p.leader);
            let same = p.hit == p.outline
                && p.hit.iter().zip(&p.outline).all(|(a, b)| {
                    a.points
                        .iter()
                        .flatten()
                        .zip(b.points.iter().flatten())
                        .all(|(x, y)| x.to_bits() == y.to_bits())
                });
            out.bytes.push(u8::from(same));
            for lines in std::iter::once(&p.outline).chain((!same).then_some(&p.hit)) {
                out.size(lines.len());
                for l in lines {
                    out.bytes.push(u8::from(l.closed));
                    out.points(&l.points);
                }
            }
        }
    }
    out.finish("interaction.bin.gz");
}
fn load<T: serde::de::DeserializeOwned>(path: &str) -> T {
    println!("cargo:rerun-if-changed={path}");
    let mut data = Vec::new();
    GzDecoder::new(fs::File::open(path).unwrap())
        .read_to_end(&mut data)
        .unwrap();
    serde_json::from_slice(&data).unwrap()
}
fn main() {
    println!("cargo:rerun-if-changed=src/scene/prediction.rs");
    vectors();
    interaction();
}
