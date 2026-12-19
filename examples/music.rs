// cargo run --example music
use serde_json::json;

fn main() -> anyhow::Result<()> {
    let score = "Instrumental electronic miniature, 112 BPM, D major. Pizzicato strings, warm analog bass, bright marimba ostinato and a tiny clockwork percussion groove. Playful and precise. Open with two clear bell notes, build a syncopated melody, then resolve with a clean final chord. No vocals.";
    engine::example(json!({
        "score": {"class_type":"Text","inputs":{"value":score}},
        "take": {"class_type":"Seed","inputs":{"value":314159}},
        "track": {"class_type":"ace","inputs":{
            "prompt":["score",0], "seed":["take",0], "lyrics":"[Instrumental]", "seconds":24
        }},
        "export": {"class_type":"Save","inputs":{"source":["track",0],"file":"clockwork.wav"}}
    }))
}
