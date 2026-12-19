// cargo run --example image
use serde_json::json;

fn main() -> anyhow::Result<()> {
    let prompt = "This is an RGBA image with transparency. A precise isometric editorial illustration of a single small automated software factory, a compact ivory industrial building with a teal sawtooth roof, two striped orange smokestacks, navy shaded walls and a short conveyor belt delivering one small glowing turquoise cube. On the facade a large dark blue sign with a single white </> code symbol. 3/4 view from above, facing right. Entire object visible with generous margin. Crisp ink outlines and clean flat vector shapes, minimal shading. No scenery, no other objects, no words or captions. The image has alpha channel and the background is transparent.";
    engine::example(json!({
        "caption": {"class_type":"Text","inputs":{"value":prompt}},
        "art": {"class_type":"qwen-image","inputs":{
            "prompt":["caption",0],"width":1536,"height":1536,"steps":40,"seed":936
        }},
        "figure": {"class_type":"Diagram","inputs":{"art":["art",0],"title":"A factory of factories"}},
        "export": {"class_type":"Save","inputs":{"source":["figure",0],"file":"factory-of-factories.png"}}
    }))
}
