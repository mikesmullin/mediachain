use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::{collections::BTreeMap, path::PathBuf, process::Command};
#[derive(Debug, Deserialize)]
pub struct Model {
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub revision: String,
    pub license: String,
    pub family: String,
    pub folder: String,
    pub vram_mib: u64,
    #[serde(default)]
    pub files: BTreeMap<String, u64>,
}
pub fn catalog() -> Result<BTreeMap<String, Model>> {
    Ok(toml::from_str(include_str!("../../../models.toml"))?)
}
impl Model {
    pub fn dir(&self) -> PathBuf {
        PathBuf::from(
            std::env::var_os("MEDIACHAIN_MODELS").unwrap_or_else(|| "/workspace/models".into()),
        )
        .join(&self.folder)
    }
    pub fn python(&self) -> PathBuf {
        PathBuf::from(".venvs")
            .join(&self.family)
            .join("bin/python")
    }
    pub fn missing(&self) -> Option<&str> {
        self.files
            .iter()
            .find(|(f, size)| self.dir().join(f).metadata().map(|m| m.len()).ok() != Some(**size))
            .map(|(s, _)| s.as_str())
    }
    pub fn fetch(&self) -> Result<()> {
        if self.repo.is_empty() {
            bail!("install the {} runtime with workers/setup.sh", self.family)
        }
        let status = Command::new("hf")
            .arg("download")
            .arg(&self.repo)
            .args(["--revision", &self.revision, "--local-dir"])
            .arg(self.dir())
            .args(self.files.keys())
            .status()
            .context("could not launch hf")?;
        ensure!(status.success(), "download failed for {}", self.repo);
        ensure!(
            self.missing().is_none(),
            "incomplete download: {:?}",
            self.missing()
        );
        Ok(())
    }
}
