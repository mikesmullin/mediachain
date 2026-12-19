use crate::models::Model;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::{
        fd::OwnedFd,
        unix::{net::UnixStream, process::CommandExt},
    },
    path::Path,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

struct Worker {
    child: Child,
    _lease: std::fs::File,
    socket: BufReader<UnixStream>,
    name: String,
    handle: Value,
}
impl Drop for Worker {
    fn drop(&mut self) {
        // The worker is its own process group, including any inference helpers it starts.
        unsafe {
            libc::killpg(self.child.id() as i32, libc::SIGKILL);
        }
        let _ = self.child.wait();
    }
}
// Separate CLI processes and the daemon share this advisory lock within the workspace.
fn lease() -> Result<std::fs::File> {
    let file = std::fs::File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(".mediachain/gpu.lock")?;
    file.try_lock().context("another mediachain process holds the GPU. Submit through its queue or wait for idle eviction")?;
    Ok(file)
}
impl Worker {
    fn call(&mut self, msg: Value, cancel: &AtomicBool) -> Result<Value> {
        let socket = self.socket.get_mut();
        serde_json::to_writer(&mut *socket, &msg)?;
        socket.write_all(b"\n")?;
        let mut response = Vec::new();
        let start = Instant::now();
        loop {
            ensure!(!cancel.load(Ordering::Relaxed), "cancelled");
            ensure!(
                start.elapsed() < Duration::from_secs(3600),
                "worker timed out"
            );
            match self.socket.read_until(b'\n', &mut response) {
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Ok(0) => bail!("{} worker disconnected", self.name),
                Err(e) => return Err(e.into()),
                _ => break,
            }
        }
        let v: Value = serde_json::from_slice(&response)?;
        if let Some(e) = v.get("error") {
            bail!("{}: {e}", self.name)
        }
        Ok(v["result"].clone())
    }
    fn spawn(model: &Model, name: &str, generation: u64, cancel: &AtomicBool) -> Result<Self> {
        if let Some(f) = model.missing() {
            bail!("missing or incomplete {f}. Run mediachain models fetch {name}")
        }
        let guard = lease()?;
        let (parent, child) = UnixStream::pair()?;
        parent.set_read_timeout(Some(Duration::from_millis(250)))?;
        let mut command = Command::new(model.python());
        command
            .arg("workers/worker.py")
            .process_group(0)
            .stdin(Stdio::from(OwnedFd::from(child)))
            .env("HF_HUB_OFFLINE", "1")
            .env_remove("GEMINI_API_KEY")
            .env_remove("HF_TOKEN");
        let child = command
            .spawn()
            .with_context(|| format!("run workers/setup.sh {}", model.family))?;
        let mut worker = Worker {
            child,
            _lease: guard,
            socket: BufReader::new(parent),
            name: name.into(),
            handle: Value::Null,
        };
        let stats = worker.call(json!({"op":"stats"}), cancel)?;
        let free = stats["free_mib"]
            .as_u64()
            .context("no GPU memory reading")?;
        ensure!(
            free >= model.vram_mib,
            "{free} MiB free, {name} requires an estimated {} MiB",
            model.vram_mib
        );
        worker.handle = worker.call(
            json!({"op":"load","name":name,"path":model.dir(),"generation":generation}),
            cancel,
        )?;
        Ok(worker)
    }
}
// The serial executor owns the only mutable lease. Retain exactly one idle model.
#[derive(Default)]
pub struct Supervisor {
    active: Option<Worker>,
    generation: u64,
}
impl Supervisor {
    pub fn run(
        &mut self,
        name: &str,
        model: &Model,
        inputs: &Value,
        out: &Path,
        cancel: &AtomicBool,
    ) -> Result<()> {
        if model.family == "tela" {
            self.active.take();
            return tela(name, model, inputs, out, cancel);
        }
        let mut worker = match self.active.take() {
            Some(w) if w.name == name => w,
            old => {
                if let Some(mut w) = old {
                    let _ = w.call(json!({"op":"free","handle":w.handle}), cancel);
                }
                self.generation += 1;
                Worker::spawn(model, name, self.generation, cancel)?
            }
        };
        worker.call(
            json!({"op":"run","handle":worker.handle,"inputs":inputs,"output":out}),
            cancel,
        )?;
        self.active = Some(worker);
        Ok(())
    }
}

fn tela(name: &str, model: &Model, a: &Value, out: &Path, cancel: &AtomicBool) -> Result<()> {
    let catalog = crate::models::catalog()?;
    let vae = &catalog[&format!("{name}-vae")];
    if let Some(f) = model.missing().or_else(|| vae.missing()) {
        bail!("missing {f}. Run mediachain models fetch {name}")
    }
    let _guard = lease()?;
    let stats = Command::new("nvidia-smi")
        .args([
            "--query-gpu=memory.free",
            "--format=csv,noheader,nounits",
            "-i",
            "0",
        ])
        .output()?;
    ensure!(
        String::from_utf8(stats.stdout)?.trim().parse::<u64>()? >= model.vram_mib,
        "insufficient free VRAM"
    );
    let dir = model.dir().canonicalize()?;
    let prompt = a["prompt"].as_str().context("missing prompt")?;
    ensure!(!prompt.starts_with('@'), "file prompts are disabled");
    // Tela appends a sequence number when its destination already exists.
    let work = tempfile::tempdir_in(out.parent().context("output directory")?)?;
    let render = work.path().join(if name == "h3-image" {
        "frame.png"
    } else {
        "clip.mp4"
    });
    let mut cmd = Command::new(".venvs/tela/bin/tela");
    cmd.arg("render")
        .arg("--models")
        .arg(&dir)
        .args([
            "--offline",
            "--metadata",
            "none",
            "--quant",
            "dit=w4a8",
            "--quant",
            "text=w4a8",
            "--prompt",
            prompt,
            "--seed",
            &a["seed"].to_string(),
            "-o",
        ])
        .arg(&render)
        .env_remove("HF_TOKEN")
        .env_remove("GEMINI_API_KEY")
        .arg("--checkpoint")
        .arg(
            dir.join(
                model
                    .files
                    .keys()
                    .find(|s| s.starts_with("dit/"))
                    .context("no checkpoint")?,
            ),
        );
    if name == "h3-image" {
        cmd.args([
            "--lora",
            "none",
            "--image-vae",
            "auto",
            "--size",
            &format!(
                "{}x{}",
                a["width"].as_u64().unwrap_or(1024),
                a["height"].as_u64().unwrap_or(1024)
            ),
        ]);
        if let Some(n) = a["steps"].as_u64() {
            cmd.args(["--steps", &n.to_string()]);
        }
    } else {
        cmd.args([
            "--first-frame",
            a["image"].as_str().context("first frame")?,
            "--frames",
            "73",
            "--audio",
            "generate",
            "--quant",
            "vae-video-dec=int8",
            "--lora",
            "minimax_h3_fl2v_turbo_8step_v1.0_comfyui_bf16.safetensors:1.0:branch",
            "--sampler",
            "euler",
            "--cfg",
            "1.0",
            "--shift",
            "6/3",
            "--size",
            "768x768",
            "--knots",
            "1.0,0.976744,0.947368,0.909091,0.857143,0.782609,0.666667,0.461538,0.0",
        ]);
        if let Some(last) = a["last"].as_str() {
            cmd.args(["--last-frame", last]);
        }
    }
    let mut child = cmd
        .process_group(0)
        .spawn()
        .context("run workers/setup.sh tela")?;
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "tela exited with {status}");
            std::fs::rename(&render, out).context("Tela did not write the requested file")?;
            return Ok(());
        }
        if cancel.load(Ordering::Relaxed) {
            unsafe {
                libc::killpg(child.id() as i32, libc::SIGKILL);
            }
            child.wait()?;
            bail!("cancelled")
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Run the production protocol with a CPU-only loader. No models or CUDA imports.
    fn fixture() -> Result<Worker> {
        let (parent, child) = UnixStream::pair()?;
        parent.set_read_timeout(Some(Duration::from_millis(100)))?;
        let process = Command::new("python3")
            .current_dir("../../workers")
            .args([
                "-c",
                r#"
import os, worker
def load(name, root):
    def run(inputs, output):
        if inputs.get("crash"):
            os._exit(1)
        with open(output, "w") as f:
            f.write(inputs["prompt"])
    return run
worker.load = load
worker.main()
"#,
            ])
            .process_group(0)
            .stdin(Stdio::from(OwnedFd::from(child)))
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Worker {
            child: process,
            _lease: tempfile::tempfile()?,
            socket: BufReader::new(parent),
            name: "cpu".into(),
            handle: Value::Null,
        })
    }
    #[test]
    fn reuse_and_stale_handle() -> Result<()> {
        let mut w = fixture()?;
        let cancel = AtomicBool::new(false);
        let load =
            |generation: u64| json!({"op":"load","name":"mock","path":".","generation":generation});
        let old = w.call(load(1), &cancel)?;
        w.call(json!({"op":"free","handle":old}), &cancel)?;
        let current = w.call(load(2), &cancel)?;
        let stale = w
            .call(json!({"op":"free","handle":old}), &cancel)
            .unwrap_err();
        assert!(stale.to_string().contains("stale model handle"));
        let file = tempfile::NamedTempFile::new()?;
        for prompt in ["first", "second"] {
            w.call(json!({"op":"run","handle":current,"inputs":{"prompt":prompt},"output":file.path()}),&cancel)?;
            assert_eq!(std::fs::read_to_string(file.path())?, prompt);
        }
        let err = w
            .call(
                json!({"op":"run","handle":current,"inputs":{"crash":true},"output":file.path()}),
                &cancel,
            )
            .unwrap_err();
        assert!(err.to_string().contains("disconnected"));
        Ok(())
    }
}
