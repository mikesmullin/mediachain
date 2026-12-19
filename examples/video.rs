// cargo run --example video
// Identical inputs reuse the model and score from the other examples, in either run order.
use serde_json::json;

fn main() -> anyhow::Result<()> {
    // Optional image-to-video inference, with both endpoints rendered from the same GLB.
    if std::env::args().any(|arg| arg == "--h3") {
        let direction = "A continuous studio shot of a handmade miniature industrial diorama. The main building is perfectly stationary. A little toy replica with two red striped chimneys rides out of the dark doorway on the short conveyor, gliding in a straight line to a gentle stop at the edge of the platform. The camera slowly lowers. The teal roofs, ivory walls, two striped chimneys, black control box and orange railings are rigid painted wood. Soft mechanical clicks and a single bell chime as the little factory stops.";
        return engine::example(json!({
            "plant": {"class_type":"Factory","inputs":{"paint":"#ef5b31"}},
            "start": {"class_type":"Render","inputs":{"model":["plant",0],"percent":6}},
            "still": {"class_type":"Render","inputs":{"model":["plant",0]}},
            "generate": {"class_type":"h3-video","inputs":{
                "image":["start",0],"last":["still",0],"seed":19,"prompt":direction
            }},
            "save": {"class_type":"Save","inputs":{"source":["generate",0],"file":"h3-video.mp4"}}
        }));
    }
    let score = "Instrumental electronic miniature, 112 BPM, D major. Pizzicato strings, warm analog bass, bright marimba ostinato and a tiny clockwork percussion groove. Playful and precise. Open with two clear bell notes, build a syncopated melody, then resolve with a clean final chord. No vocals.";
    engine::example(json!({
        "plant": {"class_type":"Factory","inputs":{"paint":"#ef5b31"}},
        "shot": {"class_type":"Orbit","inputs":{"model":["plant",0],"seconds":12,"width":1280,"fps":24}},
        "score": {"class_type":"Text","inputs":{"value":score}},
        "take": {"class_type":"Seed","inputs":{"value":314159}},
        "track": {"class_type":"ace","inputs":{
            "prompt":["score",0], "seed":["take",0], "lyrics":"[Instrumental]", "seconds":24
        }},
        "film": {"class_type":"Mux","inputs":{"video":["shot",0],"music":["track",0]}},
        "export": {"class_type":"Save","inputs":{"source":["film",0],"file":"assembly.mp4"}}
    }))
}
