// cargo run --example model
use serde_json::json;

fn main() -> anyhow::Result<()> {
    engine::example(json!({
        "plant": {"class_type":"Factory","inputs":{"paint":"#ef5b31"}},
        "export": {"class_type":"Save","inputs":{"source":["plant",0],"file":"factory.glb"}},
        "camera": {"class_type":"Render","inputs":{"model":["plant",0]}},
        "preview": {"class_type":"Save","inputs":{"source":["camera",0],"file":"factory-preview.png"}}
    }))
}
