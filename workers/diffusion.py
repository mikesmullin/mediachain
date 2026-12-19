"""Adapters for local Diffusers checkpoints."""


def diffusion(name, root):
    import diffusers as df
    import torch

    dtype = torch.bfloat16
    if name in ("qwen-image", "ideogram", "ltx"):
        cls = getattr(
            df,
            {
                "qwen-image": "QwenImage21Pipeline",
                "ideogram": "Ideogram46Pipeline",
                "ltx": "LTX2Pipeline",
            }[name],
        )
        pipe = cls.from_pretrained(root, dtype=dtype, local_files_only=True)
        if name == "ltx":
            pipe.enable_sequential_cpu_offload()
        else:
            pipe.enable_model_cpu_offload()
    elif name == "flux":
        blocks = df.ModularPipeline.from_pretrained(root).blocks
        blocks.sub_blocks.pop("prompt_upsampler")
        pipe = blocks.init_pipeline(root)
        pipe.load_components(dtype={"vae": torch.float32, "default": dtype})
        pipe.to("cuda")
    elif name == "music3":
        manager = df.ComponentsManager()
        manager.enable_auto_cpu_offload(device="cuda")
        pipe = df.ModularPipeline.from_pretrained(root, components_manager=manager)
        pipe.load_components(dtype=dtype)
    elif name == "wan":
        pipe = df.ModularPipeline.from_pretrained(root)
        pipe.load_components(dtype=dtype)
        pipe.transformer.enable_group_offload(
            onload_device=torch.device("cuda"),
            offload_device=torch.device("cpu"),
            offload_type="block_level",
            num_blocks_per_group=1,
        )
        for component in (pipe.text_encoder, pipe.image_encoder, pipe.vae):
            component.to("cuda")
        pipe.transformer.compile_repeated_blocks(fullgraph=False)
    else:
        raise ValueError(name)

    @torch.inference_mode()
    def run(a, out):
        opts = {
            "prompt": a["prompt"],
            "generator": torch.Generator("cuda").manual_seed(a["seed"]),
        }
        opts.update({k: a[k] for k in ("width", "height") if k in a})
        if "steps" in a:
            opts["num_inference_steps"] = a["steps"]
        if name == "music3":
            import soundfile

            audio = pipe(
                **opts,
                lyrics=a.get("lyrics", ""),
                audio_duration=float(a["seconds"]),
                output_type="np",
                output="audios",
            )[0]
            soundfile.write(out, audio.T, pipe.sampling_rate)
        elif name == "wan":
            from diffusers.utils import export_to_video, load_image, load_video

            frames, fps = load_video(a["driving"], return_fps=True)
            videos = pipe(
                **opts,
                image=load_image(a["image"]),
                driving_video=frames[: a.get("frames", 25)],
                driving_video_fps=fps,
                segment_frame_length=25,
                height=384,
                width=384,
                output="videos",
            )
            export_to_video(videos[0], out, fps=24)
        elif name == "ltx":
            from diffusers.pipelines.ltx2.utils import (
                DEFAULT_NEGATIVE_PROMPT,
                DISTILLED_SIGMA_VALUES,
            )
            from diffusers.utils import encode_video

            opts.setdefault("width", 960)
            opts.setdefault("height", 544)
            frames, audio = pipe(
                **opts,
                negative_prompt=DEFAULT_NEGATIVE_PROMPT,
                num_frames=a.get("frames", 121),
                frame_rate=24.0,
                sigmas=DISTILLED_SIGMA_VALUES,
                guidance_scale=1.0,
                audio_guidance_scale=1.0,
                stg_scale=0.0,
                audio_stg_scale=0.0,
                modality_scale=1.0,
                audio_modality_scale=1.0,
                output_type="np",
                return_dict=False,
            )
            encode_video(
                frames[0],
                fps=24,
                output_path=out,
                audio=audio[0].float().cpu(),
                audio_sample_rate=pipe.vocoder.config.output_sampling_rate,
            )
        elif name == "flux":
            pipe(**opts, output="images")[0].save(out)
        else:
            pipe(**opts).images[0].save(out)

    return run
