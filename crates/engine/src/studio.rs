// Small, self-contained glTF studio. Units are metres, Y up, front faces +Z.
use anyhow::{Context, Result, ensure};
use glam::{Mat3, Vec3, vec3};
use rayon::prelude::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
};
type Tri = [Vec3; 3];
#[derive(Default)]
struct Part {
    name: String,
    color: u32,
    faces: Vec<Tri>,
}
impl Part {
    fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3) {
        self.faces.extend([[a, b, c], [a, c, d]]);
    }
    fn block(&mut self, center: Vec3, size: Vec3, rot: f32) {
        let r = Mat3::from_rotation_z(rot);
        let [x, y, z] = (r * Mat3::from_diagonal(size * 0.5))
            .to_cols_array_2d()
            .map(Vec3::from_array);
        for (n, u, v) in [(x, y, z), (y, z, x), (z, x, y)] {
            for s in [-1., 1.] {
                let p = center + n * s;
                self.quad(p - u - v * s, p + u - v * s, p + u + v * s, p - u + v * s);
            }
        }
    }
    fn cylinder(&mut self, center: Vec3, r: f32, h: f32, axis: Vec3) {
        let u = axis.any_orthonormal_vector() * r;
        let v = axis.cross(u);
        let p = center + axis * h * 0.5;
        let q = center - axis * h * 0.5;
        let edge = |i: i32| {
            let (s, c) = (i as f32 * std::f32::consts::TAU / 32.).sin_cos();
            u * c + v * s
        };
        for i in 0..32 {
            let (a, b) = (edge(i), edge(i + 1));
            self.quad(q + a, q + b, p + b, p + a);
            self.faces.extend([[p, p + a, p + b], [q, q + b, q + a]]);
        }
    }
}
struct Builder {
    parts: Vec<Part>,
    group: &'static str,
    origin: Vec3,
    scale: f32,
}
const NAVY: u32 = 0x183451;
const INK: u32 = 0x0d2338;
const IVORY: u32 = 0xfff4da;
const ICE: u32 = 0x96eadd;
const STEEL: u32 = 0x6891a6;
const GOLD: u32 = 0xffb63e;
impl Builder {
    fn part(&mut self, color: u32) -> &mut Part {
        if let Some(i) = self
            .parts
            .iter()
            .position(|p| p.name == self.group && p.color == color)
        {
            return &mut self.parts[i];
        }
        self.parts.push(Part {
            name: self.group.into(),
            color,
            ..Default::default()
        });
        self.parts.last_mut().unwrap()
    }
    fn slab(&mut self, c: u32, p: [f32; 3], s: [f32; 3], angle: f32) {
        let p = self.origin + Vec3::from(p) * self.scale;
        let size = Vec3::from(s) * self.scale;
        self.part(c).block(p, size, angle);
    }
    fn cube(&mut self, c: u32, p: [f32; 3], s: [f32; 3]) {
        self.slab(c, p, s, 0.)
    }
    fn tube(&mut self, c: u32, p: [f32; 3], r: f32, h: f32, d: Vec3) {
        let p = self.origin + Vec3::from(p) * self.scale;
        let s = self.scale;
        self.part(c).cylinder(p, r * s, h * s, d);
    }
    fn plant(&mut self, paint: u32) {
        self.cube(NAVY, [0., 0.12, 0.], [4.4, 0.24, 2.84]);
        self.cube(IVORY, [0., 1.16, 0.], [4.12, 1.94, 2.6]);
        self.cube(paint, [0., 0.43, 0.], [4.18, 0.39, 2.64]);
        for i in -1..=1 {
            let x = i as f32 * 1.38;
            self.cube(0x168b91, [x, 2.31, 0.], [1.32, 0.45, 2.58]);
            self.slab(NAVY, [x, 2.57, 0.], [1.56, 0.14, 2.86], 0.31);
            self.slab(0x28b5aa, [x, 2.65, 0.], [1.56, 0.05, 2.86], 0.31);
            for k in -2..=2 {
                self.slab(STEEL, [x, 2.7, k as f32 * 0.54], [1.55, 0.055, 0.04], 0.31);
            }
            for j in -1..=1 {
                let u = x + j as f32 * 0.35;
                self.cube(NAVY, [u, 1.77, 1.32], [0.36, 0.48, 0.1]);
                self.cube(ICE, [u, 1.77, 1.38], [0.27, 0.36, 0.04]);
            }
        }
        for (x, h) in [(-1.42, 4.31), (-0.64, 3.89)] {
            self.tube(paint, [x, h - 0.96, -0.75], 0.27, 1.92, Vec3::Y);
            for y in [h - 0.38, h - 0.94] {
                self.tube(IVORY, [x, y, -0.75], 0.275, 0.24, Vec3::Y)
            }
            self.tube(NAVY, [x, h, -0.75], 0.33, 0.14, Vec3::Y);
            self.tube(INK, [x, h + 0.073, -0.75], 0.22, 0.01, Vec3::Y);
        }
        self.cube(NAVY, [0., 0.85, 1.36], [1.44, 1.32, 0.2]);
        self.cube(INK, [0., 0.8, 1.49], [1.23, 1.21, 0.09]);
        self.cube(paint, [0., 1.48, 1.53], [1.6, 0.13, 0.42]);
        for sign in [-1., 1.] {
            for k in -2..=2 {
                let z = k as f32 * 0.47;
                self.cube(NAVY, [sign * 2.08, 1.37, z], [0.1, 1.1, 0.45]);
                self.cube(0x3296a7, [sign * 2.14, 1.38, z], [0.04, 0.94, 0.36]);
                self.cube(ICE, [sign * 2.17, 1.68, z], [0.04, 0.32, 0.36]);
            }
            self.cube(NAVY, [sign * 1.48, 1.04, 1.33], [0.94, 0.67, 0.12]);
            for dy in [-1., 1.] {
                self.slab(
                    ICE,
                    [sign * 1.48, 1.04 + dy * 0.09, 1.405],
                    [0.27, 0.075, 0.055],
                    -dy * sign * 0.74,
                );
            }
            self.tube(GOLD, [sign * 0.91, 1.19, 1.36], 0.086, 0.14, Vec3::Z);
        }
    }
}
pub fn factory(paint: &str, out: &Path) -> Result<()> {
    let color = u32::from_str_radix(paint.trim_start_matches('#'), 16)?;
    ensure!(color <= 0xffffff, "expected RGB color");
    let mut b = Builder {
        parts: vec![],
        group: "Platform",
        origin: Vec3::ZERO,
        scale: 1.,
    };
    b.cube(INK, [0., 0.15, 0.], [6.14, 0.3, 6.02]);
    b.cube(STEEL, [0., 0.34, 0.], [6.32, 0.14, 6.18]);
    b.cube(0xe4e8d9, [0., 0.46, 0.], [6.22, 0.13, 6.08]);
    for x in [-2.85, 2.85] {
        for z in [-2.76, 2.76] {
            b.tube(NAVY, [x, 0.53, z], 0.11, 0.05, Vec3::Y)
        }
    }
    b.group = "Assembly line";
    b.cube(NAVY, [0., 0.9, 1.37], [1.61, 0.47, 3.65]);
    for i in 0..16 {
        let z = i as f32 * 0.225 - 0.31;
        b.tube(STEEL, [0., 1.12, z], 0.105, 1.56, Vec3::X);
        for x in [-0.815, 0.815] {
            b.tube(ICE, [x, 0.96, z], 0.05, 0.06, Vec3::X);
        }
    }
    for x in [-0.82, 0.82] {
        b.cube(GOLD, [x, 1.19, 1.37], [0.065, 0.095, 3.66]);
    }
    for side in [-1., 1.] {
        for j in 0..7 {
            b.slab(
                NAVY,
                [side * 1.11, 0.534, j as f32 * 0.37 + 0.43],
                [0.24, 0.017, 0.15],
                0.,
            );
        }
        for z in [0.61, 1.63, 2.65] {
            b.tube(NAVY, [side * 2.6, 0.86, z], 0.065, 0.7, Vec3::Y);
        }
        b.cube(color, [side * 2.6, 1.21, 1.63], [0.09, 0.09, 2.14]);
        b.cube(color, [side * 2.6, 0.91, 1.63], [0.07, 0.07, 2.14]);
    }
    b.group = "Control cabinet";
    b.cube(NAVY, [-1.86, 1., 1.37], [0.86, 0.98, 0.8]);
    b.cube(color, [-1.86, 1.46, 1.37], [0.92, 0.14, 0.84]);
    b.cube(INK, [-1.86, 1.11, 1.78], [0.7, 0.43, 0.08]);
    for i in 0..3 {
        b.tube(
            [ICE, GOLD, color][i],
            [-2.08 + i as f32 * 0.22, 1.12, 1.84],
            0.063,
            0.09,
            Vec3::Z,
        );
    }
    b.tube(STEEL, [-2.1, 1.81, 1.15], 0.045, 0.64, Vec3::Y);
    for i in 0..3 {
        b.tube(
            [0x21ceaa, GOLD, color][i],
            [-2.1, 2.07 + i as f32 * 0.16, 1.15],
            0.12,
            0.14,
            Vec3::Y,
        );
    }
    b.group = "Builder";
    b.origin = vec3(0., 0.53, -1.26);
    b.plant(color);
    b.group = "Output factory";
    b.origin = vec3(0., 1.23, 2.);
    b.scale = 0.284;
    b.plant(color);
    write_glb(b.parts, out)
}
fn rgb(c: u32) -> Vec3 {
    vec3((c >> 16) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32) / 255.
}
fn write_glb(parts: Vec<Part>, out: &Path) -> Result<()> {
    let mut bytes = vec![];
    let (mut views, mut access, mut meshes, mut materials, mut nodes) =
        (vec![], vec![], vec![], vec![], vec![]);
    for (i, p) in parts.iter().enumerate() {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let offset = bytes.len();
        for &[a, b, c] in &p.faces {
            let n = (b - a).cross(c - a).normalize();
            for v in [a, b, c] {
                lo = lo.min(v);
                hi = hi.max(v);
                for f in [v, n].into_iter().flat_map(|v| v.to_array()) {
                    bytes.extend(f.to_le_bytes());
                }
            }
        }
        views.push(json!({"buffer":0,"byteOffset":offset,"byteLength":bytes.len()-offset,"byteStride":24,"target":34962}));
        let count = p.faces.len() * 3;
        access.push(json!({"bufferView":i,"componentType":5126,"count":count,"type":"VEC3","min":lo.to_array(),"max":hi.to_array()}));
        access.push(json!({"bufferView":i,"byteOffset":12,"componentType":5126,"count":count,"type":"VEC3"}));
        let albedo = rgb(p.color).powf(2.2).extend(1.).to_array();
        materials.push(json!({"name":format!("#{:06x}",p.color),"pbrMetallicRoughness":{"baseColorFactor":albedo,"metallicFactor":0.12,"roughnessFactor":0.54}}));
        meshes.push(
            json!({"primitives":[{"attributes":{"POSITION":2*i,"NORMAL":2*i+1},"material":i}]}),
        );
        nodes.push(json!({"name":format!("{} {:06x}",p.name,p.color),"mesh":i}));
    }
    let mut metadata = serde_json::to_vec(
        &json!({"asset":{"version":"2.0","generator":"mediachain"},"scene":0,
        "scenes":[{"nodes":(0..parts.len()).collect::<Vec<_>>()}],"nodes":nodes,"meshes":meshes,"materials":materials,
        "buffers":[{"byteLength":bytes.len()}],"bufferViews":views,"accessors":access}),
    )?;
    while metadata.len() % 4 != 0 {
        metadata.push(b' ');
    }
    let mut f = fs::File::create(out)?;
    for v in [
        0x46546c67u32,
        2,
        (28 + metadata.len() + bytes.len()) as u32,
        metadata.len() as u32,
        0x4e4f534a,
    ] {
        f.write_all(&v.to_le_bytes())?;
    }
    f.write_all(&metadata)?;
    f.write_all(&(bytes.len() as u32).to_le_bytes())?;
    f.write_all(b"BIN\0")?;
    f.write_all(&bytes)?;
    Ok(())
}
struct Face {
    tri: Tri,
    albedo: Vec3,
    moving: bool,
}
fn read_glb(path: &str) -> Result<Vec<Face>> {
    let file = gltf::Gltf::open(path)?;
    let mut faces = Vec::new();
    for node in file.nodes() {
        let moving = node.name().unwrap_or("").starts_with("Output factory");
        for primitive in node.mesh().context("expected mesh node")?.primitives() {
            let color = primitive
                .material()
                .pbr_metallic_roughness()
                .base_color_factor();
            let albedo = Vec3::from_slice(&color).powf(1. / 2.2);
            let reader = primitive.reader(|_| file.blob.as_deref());
            let points: Vec<_> = reader
                .read_positions()
                .context("missing positions")?
                .map(Vec3::from)
                .collect();
            for t in points.as_chunks::<3>().0 {
                faces.push(Face {
                    tri: [t[0], t[1], t[2]],
                    albedo,
                    moving,
                });
            }
        }
    }
    ensure!(!faces.is_empty(), "empty scene");
    Ok(faces)
}
fn view(yaw: f32, elevation: f32) -> Mat3 {
    let (s, c) = yaw.sin_cos();
    let (u, v) = elevation.sin_cos();
    Mat3::from_cols(
        vec3(c, 0., -s),
        vec3(s * u, -v, c * u),
        vec3(s * v, u, c * v),
    )
    .transpose()
}
fn raster([a, b, c]: Tri, w: usize, h: usize, z: &mut [f32], mut shade: impl FnMut(usize, Vec3)) {
    let lo = a.min(b).min(c).max(Vec3::ZERO);
    let hi = a.max(b).max(c).min(vec3(w as f32 - 1., h as f32 - 1., 0.));
    let (ab, ac) = (b - a, c - a);
    let det = ab.x * ac.y - ab.y * ac.x;
    if det >= -1e-6 {
        return;
    }
    let dx = vec3(ac.y, -ab.y, 0.) / det;
    let dy = vec3(-ac.x, ab.x, 0.) / det;
    for y in lo.y.ceil() as usize..=hi.y as usize {
        let row = dy * (y as f32 - a.y);
        for x in lo.x.ceil() as usize..=hi.x as usize {
            let uv = row + dx * (x as f32 - a.x);
            if uv.x < 0. || uv.y < 0. || uv.x + uv.y > 1. {
                continue;
            }
            let depth = a.z + uv.x * ab.z + uv.y * ac.z;
            let i = y * w + x;
            if depth > z[i] {
                z[i] = depth;
                shade(i, vec3(x as f32, y as f32, depth));
            }
        }
    }
}
fn frame(scene: &[Face], t: f32, w: usize, h: usize) -> Vec<u8> {
    let (w, h) = (2 * w, 2 * h);
    let phase = t * std::f32::consts::TAU;
    let camera = view(0.77 * phase.cos(), 0.46 + 0.15 * phase.sin());
    let light = view(-0.64, 0.97);
    let center = vec3(0., 2., 0.);
    let scale = h as f32 / (9.36 + 0.36 * phase.cos());
    let offset = vec3(w as f32 / 2., h as f32 / 2., 0.);
    let movement = Vec3::Z * (2.19 * t - 1.43);
    let geometry = |f: &Face| {
        f.tri
            .map(|p| p - center + if f.moving { movement } else { Vec3::ZERO })
    };
    const S: usize = 1536;
    let sun = |p| light * p * 141. + vec3(768., 768., 0.);
    let mut shadow = vec![f32::NEG_INFINITY; S * S];
    for f in scene {
        raster(geometry(f).map(sun), S, S, &mut shadow, |_, _| {});
    }
    let light_at = |p: Vec3| {
        let q = sun(p);
        if q.x < 5. || q.y < 5. || q.x > 1530. || q.y > 1530. {
            return 1.;
        }
        let i = q.y as usize * S + q.x as usize;
        let mut n = 0.;
        for j in [i - 2 * S, i, i + 2 * S] {
            for k in [j - 2, j, j + 2] {
                if shadow[k] > q.z + 3.2 {
                    n += 1.;
                }
            }
        }
        1. - 0.032 * n
    };
    let mut z = vec![f32::NEG_INFINITY; w * h];
    let mut pixels = vec![Vec3::ZERO; w * h];
    let depths = |p: Vec3| camera * p * scale + offset;
    let world = |p: Vec3| camera.transpose() * (p - offset) / scale;
    let mut draw = |[a, b, c]: Tri, base: Vec3, floor: bool| {
        let n = (b - a).cross(c - a).normalize();
        let f = 0.73 + 0.16 * n.y + 0.25 * (light * n).z.max(0.) + 0.065 * n.x;
        raster([a, b, c].map(depths), w, h, &mut z, |i, p| {
            let q = world(p);
            pixels[i] = if floor {
                let v = q.abs() - vec3(3.02, 0., 3.0);
                let d = v.x.max(0.).powi(2) + v.z.max(0.).powi(2);
                let vignette = (p - offset).truncate().length_squared() / (w * w) as f32;
                (base + Vec3::splat(14. - vignette * 94. - 50. / (1. + 4. * d))) * light_at(q)
            } else {
                base * f * light_at(q) + vec3(4., 6., 9.)
            };
        });
    };
    let floor = |x, z| vec3(x, -2., z);
    let (a, b, c, d) = (
        floor(-60., -60.),
        floor(-60., 60.),
        floor(60., 60.),
        floor(60., -60.),
    );
    draw([a, b, c], rgb(0xc6dbe2) * 255., true);
    draw([a, c, d], rgb(0xc6dbe2) * 255., true);
    for f in scene {
        draw(geometry(f), f.albedo * 255., false);
    }
    let mut out = Vec::with_capacity(w * h * 3 / 4);
    for y in (0..h).step_by(2) {
        for x in (0..w).step_by(2) {
            let i = y * w + x;
            let mut ao = 1.;
            if z[i].is_finite() && x >= 14 && x + 14 < w && y >= 14 && y + 14 < h {
                for step in [5, 13] {
                    for j in [i - step, i + step, i - step * w, i + step * w] {
                        let diff = z[j] - z[i];
                        if diff > step as f32 * 2.75 && diff < 0.8 * scale {
                            ao -= 0.041;
                        }
                    }
                }
            }
            let color =
                (pixels[i] + pixels[i + 1] + pixels[i + w] + pixels[i + w + 1]) * (ao * 0.25);
            out.extend(color.to_array().map(|v| v as u8));
        }
    }
    out
}
pub fn render(args: &Value, video: bool, out: &Path, cancel: &AtomicBool) -> Result<()> {
    let scene = read_glb(args["model"].as_str().context("model path")?)?;
    if !video {
        let percent = args["percent"].as_u64().unwrap_or(94);
        ensure!(percent <= 100, "shot position must be in 0..=100");
        let image = frame(&scene, percent as f32 / 100., 1100, 1100);
        let mut encoder = png::Encoder::new(fs::File::create(out)?, 1100, 1100);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header()?.write_image_data(&image)?;
        return Ok(());
    }
    let w = args["width"].as_u64().unwrap_or(1280) as usize;
    let h = w * 9 / 16;
    let fps = args["fps"].as_u64().unwrap_or(24);
    let seconds = args["seconds"].as_u64().context("seconds")?;
    ensure!(
        (320..=1920).contains(&w)
            && w.is_multiple_of(32)
            && (1..=60).contains(&fps)
            && (1..=120).contains(&seconds),
        "invalid video size, fps or duration"
    );
    let mut child = Command::new("ffmpeg")
        .args([
            "-y",
            "-v",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-s",
            &format!("{w}x{h}"),
            "-r",
            &fps.to_string(),
            "-i",
            "-",
            "-c:v",
            "libx264",
            "-threads",
            "6",
            "-crf",
            "16",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ])
        .arg(out)
        .stdin(Stdio::piped())
        .spawn()?;
    let stream = child.stdin.as_mut().context("video pipe")?;
    let count = fps * seconds;
    let result = (0..count).step_by(8).try_for_each(|start| -> Result<()> {
        ensure!(!cancel.load(Ordering::Relaxed), "cancelled");
        let frames: Vec<_> = (start..count.min(start + 8))
            .into_par_iter()
            .map(|i| frame(&scene, i as f32 / count as f32, w, h))
            .collect();
        for data in frames {
            stream.write_all(&data)?;
        }
        Ok(())
    });
    let status = child.wait()?;
    result?;
    ensure!(status.success(), "ffmpeg failed");
    Ok(())
}
