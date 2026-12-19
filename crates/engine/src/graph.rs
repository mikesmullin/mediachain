use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

pub type Graph = BTreeMap<String, Node>;
#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub class_type: String,
    pub inputs: BTreeMap<String, Value>,
}
#[derive(PartialEq, Eq, Copy, Clone, Debug)]
pub enum Kind {
    Text,
    Number,
    Bool,
    Image,
    Audio,
    Video,
    Mesh,
    Output,
    Media,
}
use Kind::*;
impl Kind {
    pub fn extension(self) -> &'static str {
        match self {
            Image => "png",
            Audio => "wav",
            Video => "mp4",
            Mesh => "glb",
            _ => "",
        }
    }
}
pub struct Schema {
    pub output: Kind,
    pub required: &'static [(&'static str, Kind)],
    pub optional: &'static [(&'static str, Kind)],
}
pub fn schema(name: &str) -> Result<Schema> {
    let (output, required, optional): (Kind, &'static [_], &'static [_]) = match name {
        "Text" => (Text, &[("value", Text)], &[]),
        "Seed" => (Number, &[("value", Number)], &[]),
        "Switch" => (
            Text,
            &[("condition", Bool), ("yes", Text), ("no", Text)],
            &[],
        ),
        "LoadImage" => (Image, &[("file", Text)], &[]),
        "LoadVideo" => (Video, &[("file", Text)], &[]),
        "LoadAudio" => (Audio, &[("file", Text)], &[]),
        "Factory" => (Mesh, &[("paint", Text)], &[]),
        "Orbit" => (
            Video,
            &[("model", Mesh), ("seconds", Number)],
            &[("width", Number), ("fps", Number)],
        ),
        "Render" => (Image, &[("model", Mesh)], &[("percent", Number)]),
        "Diagram" => (Image, &[("art", Image), ("title", Text)], &[]),
        "Mux" => (Video, &[("video", Video), ("music", Audio)], &[]),
        "Save" => (Output, &[("source", Media), ("file", Text)], &[]),
        "flux" | "qwen-image" | "ideogram" | "h3-image" => (
            Image,
            &[("prompt", Text), ("seed", Number)],
            &[("width", Number), ("height", Number), ("steps", Number)],
        ),
        "gemini" => (Image, &[("prompt", Text)], &[]),
        "ace" | "music3" => (
            Audio,
            &[("prompt", Text), ("seed", Number), ("seconds", Number)],
            &[("lyrics", Text)],
        ),
        "drama" => (Audio, &[("prompt", Text)], &[]),
        "ltx" => (
            Video,
            &[("prompt", Text), ("seed", Number)],
            &[("frames", Number), ("width", Number), ("height", Number)],
        ),
        "wan" => (
            Video,
            &[
                ("prompt", Text),
                ("seed", Number),
                ("image", Image),
                ("driving", Video),
            ],
            &[("frames", Number)],
        ),
        "h3-video" => (
            Video,
            &[("prompt", Text), ("seed", Number), ("image", Image)],
            &[("last", Image)],
        ),
        "vfx" => (Video, &[("video", Video), ("effect", Text)], &[]),
        _ => bail!("unknown node type {name}"),
    };
    Ok(Schema {
        output,
        required,
        optional,
    })
}
pub fn link(v: &Value) -> Result<Option<&str>> {
    let Some(parts) = v.as_array() else {
        return Ok(None);
    };
    ensure!(
        parts.len() == 2 && parts[1].as_u64() == Some(0),
        "expected [node_id, 0]"
    );
    Ok(Some(
        parts[0].as_str().context("expected a string node ID")?,
    ))
}

fn visit<'a>(
    id: &'a str,
    graph: &'a Graph,
    order: &mut Vec<&'a str>,
    done: &mut HashMap<&'a str, Kind>,
    stack: &mut HashSet<&'a str>,
) -> Result<Kind> {
    if let Some(k) = done.get(id) {
        return Ok(*k);
    }
    ensure!(stack.len() < 128, "graph depth limit exceeded");
    ensure!(stack.insert(id), "cycle at {id}");
    let node = graph
        .get(id)
        .with_context(|| format!("missing node {id}"))?;
    let spec = schema(&node.class_type)?;
    for (name, _) in spec.required {
        ensure!(node.inputs.contains_key(*name), "{id} missing {name}")
    }
    for (key, v) in &node.inputs {
        let (_, kind) = spec
            .required
            .iter()
            .chain(spec.optional)
            .find(|(s, _)| s == key)
            .with_context(|| format!("{id} unknown input {key}"))?;
        let got = if let Some(up) = link(v)? {
            visit(up, graph, order, done, stack)?
        } else if v.is_string() {
            Text
        } else if v.is_boolean() {
            Bool
        } else if v.is_u64() {
            Number
        } else {
            bail!("{id}.{key} invalid literal")
        };
        ensure!(
            got == *kind || (*kind == Media && matches!(got, Image | Video | Audio | Mesh)),
            "{id}.{key} needs {kind:?}, got {got:?}"
        );
    }
    order.push(id);
    done.insert(id, spec.output);
    stack.remove(id);
    Ok(spec.output)
}
pub fn validate(graph: &Graph) -> Result<Vec<&str>> {
    let (mut order, mut done, mut stack) = Default::default();
    for (id, node) in graph {
        if node.class_type == "Save" {
            visit(id, graph, &mut order, &mut done, &mut stack)?;
        }
    }
    ensure!(!order.is_empty(), "workflow requires a Save node");
    let n = order.len();
    // Validate disconnected components without scheduling inference for them.
    for id in graph.keys() {
        visit(id, graph, &mut order, &mut done, &mut stack)?;
    }
    order.truncate(n);
    Ok(order)
}
