# mediachain

A Rust CLI and localhost job queue for typed media graphs. Run commands from the workspace root on Linux. The four Rust examples below each build a graph and execute it. Each can run first.

| Command | What the flow does | Output in `outputs/` |
| --- | --- | --- |
| `cargo run --example image` | Qwen Image draws the factory. Rust places the art, labels and feedback path in a technical figure, then calls librsvg. | [factory-of-factories.png](outputs/factory-of-factories.png) |
| `cargo run --example music` | ACE Music generates an instrumental cue from a description, seed and duration. | [clockwork.wav](outputs/clockwork.wav) |
| `cargo run --example model` | Rust builds a factory and a miniature copy, exports a binary glTF scene, then reads it back for a preview. | [factory.glb](outputs/factory.glb) and [factory-preview.png](outputs/factory-preview.png) |
| `cargo run --example video` | The Rust renderer moves the camera and miniature factory in 3D. FFmpeg combines the 12-second shot with the opening of the ACE track. | [assembly.mp4](outputs/assembly.mp4) |

https://github.com/user-attachments/assets/612b1ee5-77d5-4167-8030-ff571f1aedf4

![A parent factory creates a service pipeline and a tooling pipeline. The tooling pipeline builds and tests the parent’s own source, then deploys an update back to it.](outputs/factory-of-factories.png)

Edit [image.rs](examples/image.rs), [music.rs](examples/music.rs), [model.rs](examples/model.rs) or [video.rs](examples/video.rs) to change a flow. The video and music examples use identical score inputs, so a second run reuses the same track. Each example accepts `--json` to print its graph without running it.

For a generative video, run `cargo run --example video -- --h3`. This option renders two keyframes from the GLB and sends them to the quantized H3 video model. The result is a [three-second shot with generated sound](outputs/h3-video.mp4). It requires the Tela runtime and `mediachain models fetch h3-video`. The default video uses ACE Music and needs no video weights.

## Setup on a fresh machine

Use Rust 2024, Cargo, FFmpeg with FFprobe, `rsvg-convert` and DejaVu Sans. The model example only needs Rust. Inference uses GPU 0, the NVIDIA driver and `nvidia-smi`. Install Git, `uv` and the Hugging Face CLI (`hf`) to set up workers and download models.

```sh
cargo build --locked
export PATH="$PWD/target/debug:$PATH"
mediachain models list
workers/setup.sh ace
workers/setup.sh diffusers
mediachain models fetch ace
mediachain models fetch qwen-image
```

These two checkpoints total about 47 GB. The default storage root is `/workspace/models`. Set `MEDIACHAIN_MODELS` to change it for both download and execution. [models.toml](models.toml) pins revisions and file sizes. The CLI checks presence and size, and Hugging Face handles downloads. Rebuild after editing the manifest. Check the model licences before using outputs outside local testing.

## CLI and graph format

```sh
cargo run --quiet --example video -- --json > /tmp/video.json
mediachain validate /tmp/video.json
mediachain run /tmp/video.json
mediachain run workflows/qwen-image.json
```

Graph keys are node IDs. Use the ComfyUI API JSON shape with mediachain's own node names. Each link is a two-element array holding an ID and output slot zero. Literals are strings, booleans or non-negative integers. A tiny working graph follows.

```json
{
  "plant": {"class_type":"Factory", "inputs":{"paint":"#ef5b31"}},
  "result": {"class_type":"Save", "inputs":{"source":["plant",0], "file":"example.glb"}}
}
```

The [node registry](crates/engine/src/graph.rs) defines required and optional sockets. Validation checks every component, including disconnected nodes. Execution follows dependencies of `Save` nodes in topological order. Load nodes accept a basename under `inputs/`. Save nodes write by basename under `outputs/` and replace that file on a successful save.

| Nodes | Purpose |
| --- | --- |
| `Text`, `Seed`, `Switch` | Supply reusable values or choose a text value using a boolean |
| `LoadImage`, `LoadAudio`, `LoadVideo` | Read a local PNG, WAV or MP4 |
| `Factory`, `Render`, `Orbit` | Construct and render this example's GLB layout with its named moving parts |
| `Diagram`, `Mux`, `Save` | Compose the software factory figure, add music to a video, or publish a file |
| Model IDs | Run an inference adapter as shown in [workflows](workflows/) |

Media files are cached in `.mediachain/` under BLAKE3 keys derived from node type, implementation version, literals, upstream keys and model revision. Load keys include file contents. Worker code also participates in inference keys. Changing a seed invalidates the generation node and its dependents. A model's encode, sample and decode steps are one operation. The run report lists executed and cached media nodes. Changing a destination only repeats the save.

## Local API

Start `mediachain serve` and use a second shell in the repository. The port defaults to 7823 and can be changed with `--port` on both `serve` and `jobs`.

```sh
curl -sS -H 'Content-Type: application/json' --data-binary @workflows/ace.json http://127.0.0.1:7823/jobs
mediachain jobs
curl -sS http://127.0.0.1:7823/jobs/1
curl -sS http://127.0.0.1:7823/jobs/1/result
curl -sS -X DELETE http://127.0.0.1:7823/jobs/1
```

Use the ID returned on submission. Results contain workspace paths and cache information. A cancellation stops queued jobs, interrupts a running inference worker, or takes effect between native operations and batches of rendered frames. History lives in memory for the last 512 submissions. The service is for trusted local clients and has no authentication. Keep it on loopback. The Gemini node can incur charges and sends the prompt to Google.

The executor serializes jobs. An advisory lock prevents another instance in this workspace from loading a second model at the same time. The daemon keeps one Python worker resident, releases it when changing models and evicts it after 60 idle seconds. The worker uses a Unix socket with JSON lines and generation-checked handles. Tensors stay in the worker. The GPU check compares free memory with a per-model estimate. The engine leaves external processes, including `basalt`, alone. Other GPU users can still cause allocation failures during a job.

## Supported models

Run `mediachain models list` to see download state and disk size for each entry in [models.toml](models.toml).

| Model ID | Modality | Family | Checkpoint | License | VRAM |
| --- | --- | --- | --- | --- | --- |
| `qwen-image` | Image | `diffusers` | [Qwen/Qwen-Image-2.1](https://huggingface.co/Qwen/Qwen-Image-2.1) | Qwen research | 20 GB |
| `flux` | Image | `diffusers` | [black-forest-labs/flux-3-image-klein](https://huggingface.co/black-forest-labs/flux-3-image-klein) | BFL • gated | 24 GB |
| `ideogram` | Image | `diffusers` | [ideogram-ai/Ideogram-4.6-dev-fp8](https://huggingface.co/ideogram-ai/Ideogram-4.6-dev-fp8) | non-commercial • gated | 24 GB |
| `h3-image` | Image | `tela` | [sfumato-ai/MiniMax-H3-INT4](https://huggingface.co/sfumato-ai/MiniMax-H3-INT4) | MiniMax H3 community | 20 GB |
| `ace` | Audio | `ace` | [ACE-Music/ACE-Music-V1-Flash](https://huggingface.co/ACE-Music/ACE-Music-V1-Flash) | ACE community | 14 GB |
| `music3` | Audio | `diffusers` | [MiniMaxAI/MiniMax-Music3](https://huggingface.co/MiniMaxAI/MiniMax-Music3) | MiniMax Music | 23 GB |
| `drama` | Speech | `drama` | [fishaudio/drama-3-int4](https://huggingface.co/fishaudio/drama-3-int4) | Fish Audio | 28 GB |
| `ltx` | Video | `diffusers` | [Lightricks/LTX-2.5-Diffusers](https://huggingface.co/Lightricks/LTX-2.5-Diffusers) | LTX • gated | 26 GB |
| `wan` | Video | `diffusers` | [Wan-AI/Wan2.2-Animate-2-14B-Distilled-Diffusers](https://huggingface.co/Wan-AI/Wan2.2-Animate-2-14B-Distilled-Diffusers) | Apache-2.0 | 24 GB |
| `h3-video` | Video | `tela` | [sfumato-ai/MiniMax-H3-INT4](https://huggingface.co/sfumato-ai/MiniMax-H3-INT4) | MiniMax H3 community | 20 GB |
| `vfx` | Video effects | `vfx` | NVIDIA VFX SDK (no checkpoint) | NVIDIA VFX SDK | 3 GB |
| `gemini` | Image | Cloud | Google Gemini (requires `GEMINI_API_KEY`) | Google terms | — |

The `h3-image` and `h3-video` entries share the INT4 text encoder and use the `h3-image-vae` and `h3-video-vae` support files, which `mediachain models fetch` installs automatically. `gemini` is a cloud node and is not in [models.toml](models.toml).

## Additional runtimes

Use `workers/setup.sh FAMILY`, then `mediachain models fetch ID` for the desired model. Each family has its own environment. The setup script pins the source revisions of the model packages.

| Family | Model IDs | Details |
| --- | --- | --- |
| `diffusers` | `qwen-image`, `flux`, `ideogram`, `music3`, `wan`, `ltx` | Qwen uses CPU offload. Flux accepts an expanded caption directly. Wan expects a still and a driving clip. |
| `ace` | `ace` | Uses ACE's PyTorch audio backend and NanoVLLM language model. |
| `tela` | `h3-image`, `h3-video` | Native CUDA build with CMake, Ninja and a compatible C++ compiler. Each invocation launches Tela. Fetch also installs the VAE files. The INT4 text encoder is shared. |
| `drama` | `drama` | Runs SGLang Omni locally for speech. First use compiles CUDA kernels and can take several minutes. Install the CUDA toolkit, a compatible C++ compiler and Ninja. |
| `vfx` | `vfx` | Setup installs NVIDIA VFX. No checkpoint download. Run the HDR, interpolation and upscaling graphs in `workflows/`. |
| Cloud | `gemini` | Supply `GEMINI_API_KEY` in the process environment. The graph stores only the prompt. |

For gated weights, request access to [FLUX](https://huggingface.co/black-forest-labs/flux-3-image-klein), [Ideogram](https://huggingface.co/ideogram-ai/Ideogram-4.6-dev-fp8) or [LTX](https://huggingface.co/Lightricks/LTX-2.5-Diffusers) and authenticate the CLI with the approved account.

## Checks

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
uvx ruff check workers
```

The Rust test suite uses `python3` for the worker protocol test and runs without a GPU or model files. See [verification notes](VERIFICATION.md) for hardware runs and remaining limitations.
