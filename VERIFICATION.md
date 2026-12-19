# Local verification

Tested on an RTX 5090 with NVIDIA driver 620.85.02, 62 GiB host RAM, Rust 1.99.1 and Python 3.12.12. Hardware runs used the local files in `/workspace/models`. The ready-to-run examples live in [examples](examples/).

| Example | Observed output | Check |
| --- | --- | --- |
| Image | 2160 × 1320 PNG | Inspected the Qwen artwork, the two branches and the update arrow. A fresh run reproduced the file byte for byte. |
| Music | 24 seconds, stereo, 48 kHz, 24-bit PCM | Listened through the track. FFmpeg measured a peak of −0.4 dB. A second generation matched the first. |
| Model | GLB with 13,732 triangles | The Khronos glTF validator returned zero errors and zero warnings. Inspected the preview rendered from the exported file. |
| Video | 1280 × 720 H.264 with stereo AAC, 288 frames, 12 seconds | Inspected the camera move and checked the audio and video streams with FFprobe. The renderer animates the GLB. ACE generates the music. |

## Execution checks

- `cargo test --workspace` covers typed inputs, unknown nodes, invalid references, cycles, ordering, disconnected nodes, cached outputs, path checks, cancellation, worker reuse, stale handles, crashes and every bundled JSON graph.
- The local API ran ACE, released its GPU worker and completed Qwen generation in the same session. A queued job was cancelled. A competing CLI process failed to acquire the GPU lock while a worker was active.
- Changing only the music seed in the video graph reran the track and mux nodes. The plant and camera shot were cache hits.
- The first Qwen run encountered GPU contention with an external process. The retry completed after memory became available. The engine cannot reserve memory against unrelated GPU clients.

## Additional model checks

The stand-alone graphs in [workflows](workflows/) exercise individual adapters. They have separate outputs from the four primary examples.

| Integration | Result |
| --- | --- |
| Qwen Image 2.1 | Generated and inspected a separate 1024 × 1024 PNG through the API. |
| ACE Music V1 Flash | Generated a second cue through the API. |
| NVIDIA VFX | Inspected outputs for 2× upscaling, frame interpolation and HDR. FFprobe reported 1920 × 1080, 48 fps and 10-bit HEVC with BT.2020 primaries and SMPTE 2084 transfer respectively. |
| FLUX 3 Image Klein, Ideogram 4.6 and LTX 2.5 | The authenticated Hugging Face CLI returned access denied for all three. Their workflows validate, but inference remains untested. |
| Gemini Nano Banana 3 | No `GEMINI_API_KEY` was available. No cloud request was sent. |
| MiniMax H3 Image | Loaded the shared INT4 text encoder and W4A8 image checkpoint. Inspected the 1024 × 1024 image. Tela reported 12.50 GiB peak VRAM. The lowest sampled system memory available during the first render was about 54 GiB. |
| MiniMax H3 video | Rendered a 73-frame, 768 × 768 clip with generated 32 kHz audio. Inspected six frames and listened to the audio. Anchoring both endpoints kept the belt in place. Tela reported 16.63 GiB peak VRAM. Lowest sampled system memory available was 49 GiB. |
| MiniMax Music 3 | Generated a 20.02-second 44.1 kHz stereo WAV through Diffusers with CPU offload. Checked the audio stream and listened to a sample. Peak total device usage was 26,359 MiB. |
| Fish Audio Drama 3 INT4 | Generated and listened to [4.92 seconds of narration](outputs/drama.wav) at 44.1 kHz mono. SGLang Omni loaded the local codec. First-use kernel compilation exceeded the original five-minute request timeout. The longer timeout worked and a rerun hit the cache. Peak total device usage was 30,455 MiB. |
| Wan Animate 2 distilled | Generated 25 frames at 384 × 384 using the GLB preview and an orbit clip. Peak total device usage reached 20,113 MiB. The background and toy distort in several frames, so prefer the H3 workflow for this scene. |
