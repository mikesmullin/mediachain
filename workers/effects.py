"""Stream frames through NVIDIA VFX. The encoder retains the original audio stream."""

import json
import subprocess as sp
from fractions import Fraction

import numpy as np
import torch
from nvvfx import TrueHDR, VideoFrameGeneration, VideoSuperRes


def run(a, out):
    video = a["video"]
    meta = json.loads(
        sp.check_output(
            [
                "ffprobe",
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=width,height,avg_frame_rate",
                "-of",
                "json",
                video,
            ]
        )
    )["streams"][0]
    w, h = meta["width"], meta["height"]
    fps = Fraction(meta["avg_frame_rate"])
    codec = ["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16"]
    size, fmt = f"{w}x{h}", "rgb24"
    effect = a["effect"]
    if effect == "upscale":
        fx = VideoSuperRes(quality=VideoSuperRes.QualityLevel.HIGH)
        fx.output_width, fx.output_height = w * 2, h * 2
        fx.load()
        size = f"{w * 2}x{h * 2}"
    elif effect == "interpolate":
        fx = VideoFrameGeneration(VideoFrameGeneration.Mode.MEDIUM)
        fx.input_width, fx.input_height = w, h
        fx.load()
        fps *= 2
    elif effect == "hdr":
        fx = TrueHDR(luminance=1000)
        fmt = "rgb48le"
        codec = [
            "-vf",
            "scale=out_color_matrix=bt2020:out_range=tv,setparams=color_primaries=bt2020:color_trc=smpte2084:colorspace=bt2020nc",
            "-c:v",
            "libx265",
            "-pix_fmt",
            "yuv420p10le",
            "-tag:v",
            "hvc1",
            "-color_primaries",
            "bt2020",
            "-color_trc",
            "smpte2084",
            "-colorspace",
            "bt2020nc",
            "-x265-params",
            "log-level=error:pools=4:hdr10=1:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:repeat-headers=1",
        ]
    else:
        raise ValueError("effect must be upscale, interpolate or hdr")

    def output(image):
        return (
            image.clamp(0, 1)
            .mul(255)
            .round()
            .byte()
            .permute(1, 2, 0)
            .cpu()
            .numpy()
            .tobytes()
        )

    encode = [
        "ffmpeg",
        "-v",
        "error",
        "-y",
        "-f",
        "rawvideo",
        "-s",
        size,
        "-pix_fmt",
        fmt,
        "-r",
        str(fps),
        "-i",
        "-",
        "-i",
        video,
        "-map",
        "0:v",
        "-map",
        "1:a?",
        "-c:a",
        "copy",
        *codec,
        "-movflags",
        "+faststart",
        out,
    ]
    decode = [
        "ffmpeg",
        "-v",
        "error",
        "-noautorotate",
        "-i",
        video,
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-",
    ]
    with (
        sp.Popen(decode, stdout=sp.PIPE) as src,
        sp.Popen(encode, stdin=sp.PIPE) as dst,
    ):
        prev = None
        while buf := src.stdout.read(w * h * 3):
            frame = torch.from_numpy(
                np.frombuffer(bytearray(buf), np.uint8).reshape(h, w, 3)
            )
            frame = (
                frame.to("cuda", torch.float32).permute(2, 0, 1).contiguous().div_(255)
            )
            if effect == "interpolate":
                if prev is not None:
                    dst.stdin.write(
                        output(torch.from_dlpack(fx.run(prev, frame).image).clone())
                    )
                dst.stdin.write(buf)
                prev = frame
            else:
                result = torch.from_dlpack(fx.run(frame).image).clone()
                if effect == "hdr":
                    packed = result.to(torch.int64)
                    rgb = torch.stack(
                        [(packed >> n) & 1023 for n in (0, 10, 20)], dim=-1
                    )
                    dst.stdin.write((rgb << 6).cpu().numpy().astype("<u2").tobytes())
                else:
                    dst.stdin.write(output(result))
        if prev is not None:
            dst.stdin.write(output(prev))
        dst.stdin.close()
        if src.wait() or dst.wait():
            raise RuntimeError("VFX decode or encode failed")
