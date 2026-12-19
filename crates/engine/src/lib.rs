mod diagram;
mod graph;
pub mod models;
mod studio;
mod worker;
use anyhow::{Context, Result, ensure};
use base64::Engine as _;
pub use graph::{Graph, Node, validate};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub struct Engine {
    worker: worker::Supervisor,
}
#[derive(Default, serde::Serialize)]
pub struct Report {
    pub outputs: Vec<PathBuf>,
    pub ran: Vec<String>,
    pub cached: Vec<String>,
}

fn basename(name: &str) -> Result<&str> {
    ensure!(
        !name.is_empty()
            && !name.starts_with('.')
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)),
        "invalid filename {name:?}"
    );
    Ok(name)
}
fn as_text(v: &Value) -> Result<&str> {
    v.as_str().context("expected text")
}
fn gemini(prompt: &str, path: &Path) -> Result<()> {
    let key = std::env::var("GEMINI_API_KEY").context("set GEMINI_API_KEY for gemini")?;
    let mut r=ureq::post("https://generativelanguage.googleapis.com/v1beta/interactions")
        .header("x-goog-api-key",&key).header("Api-Revision","2026-05-20")
        .send_json(json!({"model":"gemini-nano-banana-3","input":[{"type":"text","text":prompt}],"store":false}))?;
    let body: Value = r
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_json()?;
    fn data(v: &Value) -> Option<&str> {
        match v {
            Value::Object(m)
                if v["type"] == "image"
                    || v["mime_type"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("image/")) =>
            {
                m.get("data")?.as_str()
            }
            Value::Object(m) => m.values().find_map(data),
            Value::Array(a) => a.iter().find_map(data),
            _ => None,
        }
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data(&body).context("Gemini returned no image")?)?;
    let mut input = tempfile::NamedTempFile::new()?;
    input.write_all(&bytes)?;
    ensure!(
        Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-i"])
            .arg(input.path())
            .arg(path)
            .status()?
            .success(),
        "Gemini returned an invalid image"
    );
    Ok(())
}
fn mux(video: &str, music: &str, out: &Path) -> Result<()> {
    let d = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
            video,
        ])
        .output()?;
    let duration = std::str::from_utf8(&d.stdout)?.trim().parse::<f64>()?;
    let filter = format!("apad,afade=t=out:st={}:d=1", (duration - 1.).max(0.));
    ensure!(
        Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-i",
                video,
                "-i",
                music,
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-af",
                &filter,
                "-c:v",
                "copy",
                "-c:a",
                "aac",
                "-b:a",
                "256k",
                "-shortest",
                "-movflags",
                "+faststart"
            ])
            .arg(out)
            .status()?
            .success(),
        "mux failed"
    );
    Ok(())
}
impl Engine {
    pub fn run(&mut self, g: &Graph, cancel: &AtomicBool) -> Result<Report> {
        self.run_in(g, cancel, Path::new("."))
    }
    fn run_in(&mut self, g: &Graph, cancel: &AtomicBool, root: &Path) -> Result<Report> {
        let order = validate(g)?;
        let models = models::catalog()?;
        let mut values = BTreeMap::<&str, (Value, String)>::new();
        let mut result = Report::default();
        let cache = root.join(".mediachain");
        let output = root.join("outputs");
        fs::create_dir_all(&cache)?;
        fs::create_dir_all(&output)?;
        for id in order {
            ensure!(!cancel.load(Ordering::Relaxed), "cancelled");
            let node = &g[id];
            let op = node.class_type.as_str();
            let kind = graph::schema(op)?.output;
            let mut args = json!({});
            let mut deps = json!({});
            for (k, v) in &node.inputs {
                if let Some(src) = graph::link(v)? {
                    let (value, key) = &values[src];
                    args[k] = value.clone();
                    deps[k] = json!({"upstream":key});
                } else {
                    args[k] = v.clone();
                    deps[k] = v.clone();
                }
            }
            let mut hash = blake3::Hasher::new();
            hash.update(&serde_json::to_vec(&("v2", op, deps))?);
            if let Some(model) = models.get(op) {
                if model.family == "diffusers" {
                    hash.update(include_bytes!("../../../workers/diffusion.py"));
                }
                hash.update(model.revision.as_bytes());
                hash.update(include_bytes!("../../../workers/worker.py"));
                match op {
                    "vfx" => {
                        hash.update(include_bytes!("../../../workers/effects.py"));
                    }
                    "drama" => {
                        hash.update(include_bytes!("../../../workers/drama.py"));
                    }
                    "h3-image" | "h3-video" => {
                        hash.update(models[&format!("{op}-vae")].revision.as_bytes());
                    }
                    _ => {}
                }
            }
            let value = match op {
                "Text" | "Seed" => args["value"].clone(),
                "Switch" => args[if args["condition"] == true {
                    "yes"
                } else {
                    "no"
                }]
                .clone(),
                "LoadImage" | "LoadAudio" | "LoadVideo" => {
                    let f = root.join("inputs").join(basename(as_text(&args["file"])?)?);
                    ensure!(
                        f.is_file() && !f.is_symlink(),
                        "input file unavailable: {}",
                        f.display()
                    );
                    ensure!(
                        f.extension().and_then(|s| s.to_str()) == Some(kind.extension()),
                        "wrong input extension"
                    );
                    hash.update_reader(fs::File::open(&f)?)?;
                    json!(f)
                }
                "Save" => {
                    let src = Path::new(as_text(&args["source"])?);
                    let dst = output.join(basename(as_text(&args["file"])?)?);
                    ensure!(
                        src.extension() == dst.extension(),
                        "output extension must match {}",
                        src.display()
                    );
                    ensure!(
                        !result.outputs.contains(&dst),
                        "duplicate output {}",
                        dst.display()
                    );
                    let mut tmp = tempfile::NamedTempFile::new_in(&output)?;
                    std::io::copy(&mut fs::File::open(src)?, &mut tmp)?;
                    tmp.persist(&dst)?;
                    result.outputs.push(dst);
                    continue;
                }
                _ => {
                    let ext = kind.extension();
                    let path = cache.join(format!("{}.{ext}", hash.finalize()));
                    if path.metadata().is_ok_and(|m| m.len() > 0) {
                        result.cached.push(id.to_owned());
                    } else {
                        eprintln!("[{id}] {op}");
                        let tmp = tempfile::Builder::new()
                            .suffix(&format!(".{ext}"))
                            .tempfile_in(&cache)?;
                        let out = tmp.path();
                        match op {
                            "Factory" => studio::factory(as_text(&args["paint"])?, out),
                            "Render" | "Orbit" => studio::render(&args, op == "Orbit", out, cancel),
                            "Diagram" => {
                                diagram::draw(as_text(&args["art"])?, as_text(&args["title"])?, out)
                            }
                            "Mux" => mux(as_text(&args["video"])?, as_text(&args["music"])?, out),
                            "gemini" => gemini(as_text(&args["prompt"])?, out),
                            _ => self.worker.run(
                                op,
                                models.get(op).context("no manifest entry")?,
                                &args,
                                out,
                                cancel,
                            ),
                        }
                        .with_context(|| format!("node {id} ({op})"))?;
                        ensure!(out.metadata()?.len() > 0, "empty output from {id}");
                        ensure!(!cancel.load(Ordering::Relaxed), "cancelled");
                        tmp.persist(&path)?;
                        result.ran.push(id.to_owned());
                    }
                    json!(path)
                }
            };
            values.insert(id, (value, hash.finalize().to_string()));
        }
        Ok(result)
    }
}
pub fn example(workflow: Value) -> Result<()> {
    let graph: Graph = serde_json::from_value(workflow)?;
    validate(&graph)?;
    if std::env::args().any(|s| s == "--json") {
        println!("{}", serde_json::to_string_pretty(&graph)?);
    } else {
        println!(
            "{}",
            serde_json::to_string_pretty(&Engine::default().run(&graph, &AtomicBool::new(false))?)?
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn graph() -> Value {
        json!({
            "color":{"class_type":"Text","inputs":{"value":"#ee6633"}},
            "mesh":{"class_type":"Factory","inputs":{"paint":["color",0]}},
            "export":{"class_type":"Save","inputs":{"source":["mesh",0],"file":"model.glb"}},
            "unused":{"class_type":"qwen-image","inputs":{"prompt":"test","seed":1}}
        })
    }
    fn invalid(g: Value) -> String {
        let g: Graph = serde_json::from_value(g).unwrap();
        validate(&g).unwrap_err().to_string()
    }
    #[test]
    fn validation() {
        let mut g = graph();
        assert_eq!(
            validate(&serde_json::from_value(g.clone()).unwrap()).unwrap(),
            ["color", "mesh", "export"]
        );
        g["mesh"]["inputs"]["paint"] = json!(["color", 1]);
        assert!(invalid(g.clone()).contains("expected"));
        g["mesh"]["inputs"]["paint"] = json!(["missing", 0]);
        assert!(invalid(g.clone()).contains("missing node"));
        g["mesh"]["inputs"]["paint"] = json!(1);
        assert!(invalid(g.clone()).contains("needs Text"));
        g["mesh"]["inputs"]["paint"] = json!(["mesh", 0]);
        assert!(invalid(g.clone()).contains("cycle"));
        g["mesh"]["class_type"] = json!("Mystery");
        assert!(invalid(g).contains("unknown node"));
    }
    #[test]
    fn cache_and_outputs() -> Result<()> {
        let root = tempfile::tempdir()?;
        let mut engine = Engine::default();
        let mut run = |g: Value| {
            engine.run_in(
                &serde_json::from_value(g)?,
                &AtomicBool::new(false),
                root.path(),
            )
        };
        let mut g = graph();
        let first = run(g.clone())?;
        assert_eq!(first.ran, ["mesh"]);
        gltf::Gltf::open(&first.outputs[0])?;
        fs::remove_file(&first.outputs[0])?;
        g["unused"]["inputs"]["seed"] = json!(35);
        assert_eq!(run(g.clone())?.cached, ["mesh"]);
        assert!(first.outputs[0].exists());
        g["color"]["inputs"]["value"] = json!("3355aa");
        assert_eq!(run(g.clone())?.ran, ["mesh"]);
        g["export"]["inputs"]["file"] = json!("../escape.glb");
        assert!(run(g).is_err());
        Ok(())
    }
    #[test]
    fn input_content_and_cancel() -> Result<()> {
        let root = tempfile::tempdir()?;
        fs::create_dir(root.path().join("inputs"))?;
        let g: Graph = serde_json::from_value(json!({
            "a":{"class_type":"LoadImage","inputs":{"file":"input.png"}},
            "b":{"class_type":"Save","inputs":{"source":["a",0],"file":"test.png"}}
        }))?;
        let mut e = Engine::default();
        assert!(e.run_in(&g, &AtomicBool::new(true), root.path()).is_err());
        for value in [b"AAA", b"BBB"] {
            fs::write(root.path().join("inputs/input.png"), value)?;
            let r = e.run_in(&g, &AtomicBool::new(false), root.path())?;
            assert_eq!(fs::read(&r.outputs[0])?, value);
        }
        Ok(())
    }
    #[test]
    fn bundled_graphs() -> Result<()> {
        for entry in fs::read_dir("../../workflows")? {
            let path = entry?.path();
            if path.extension().is_some_and(|x| x == "json") {
                validate(&serde_json::from_slice(&fs::read(path)?)?)?;
            }
        }
        Ok(())
    }
}
