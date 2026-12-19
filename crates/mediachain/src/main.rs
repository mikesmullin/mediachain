use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use engine::{Engine, Graph, models};
use std::{fs, path::PathBuf, sync::atomic::AtomicBool};
mod api;

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    action: Action,
}
#[derive(Subcommand)]
enum Action {
    Run {
        workflow: PathBuf,
    },
    Validate {
        workflow: PathBuf,
    },
    Models {
        #[command(subcommand)]
        command: Models,
    },
    Serve {
        #[arg(long, default_value_t = 7823)]
        port: u16,
    },
    Jobs {
        #[arg(long, default_value_t = 7823)]
        port: u16,
    },
}
#[derive(Subcommand)]
enum Models {
    List,
    Fetch { name: String },
}
fn read(path: PathBuf) -> Result<Graph> {
    Ok(serde_json::from_slice(
        &fs::read(&path).with_context(|| path.display().to_string())?,
    )?)
}
fn main() -> Result<()> {
    match Cli::parse().action {
        Action::Run { workflow } => println!(
            "{}",
            serde_json::to_string_pretty(
                &Engine::default().run(&read(workflow)?, &AtomicBool::new(false))?
            )?
        ),
        Action::Validate { workflow } => println!("{:?}", engine::validate(&read(workflow)?)?),
        Action::Serve { port } => api::serve(port)?,
        Action::Jobs { port } => println!(
            "{}",
            ureq::get(format!("http://127.0.0.1:{port}/jobs"))
                .call()?
                .body_mut()
                .read_to_string()?
        ),
        Action::Models { command } => {
            let catalog = models::catalog()?;
            match command {
                Models::List => {
                    for (name, m) in catalog {
                        let state = if m.files.is_empty() {
                            if m.python().is_file() {
                                "installed"
                            } else {
                                "missing"
                            }
                        } else if m.missing().is_none() {
                            "complete"
                        } else if m.dir().exists() {
                            "incomplete"
                        } else {
                            "missing"
                        };
                        println!(
                            "{name:16} {state:11} {:6.2} GB   {:32} {}",
                            m.files.values().sum::<u64>() as f64 / 1e9,
                            m.license,
                            if m.files.is_empty() {
                                m.python()
                            } else {
                                m.dir()
                            }
                            .display()
                        );
                    }
                }
                Models::Fetch { name } => {
                    let Some(model) = catalog.get(&name) else {
                        bail!("unknown model {name}")
                    };
                    if let Some(vae) = catalog.get(&format!("{name}-vae")) {
                        vae.fetch()?;
                    }
                    model.fetch()?;
                }
            }
        }
    }
    Ok(())
}
