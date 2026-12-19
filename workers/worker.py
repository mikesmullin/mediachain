"""Persistent inference worker. File descriptor zero is a full-duplex Unix socket."""

import argparse
import gc
import json
import socket
import subprocess
import sys
import tempfile
import traceback
from pathlib import Path


class Ace:
    def __init__(self, root):
        from acemusic.backend import add_model_arguments, worker_commands
        from acemusic.pipeline import Pipeline

        parser = argparse.ArgumentParser()
        add_model_arguments(parser)
        args = parser.parse_args(
            ["--models", root, "--backend", "pytorch", "--lm-backend", "nanovllm"]
        )
        self.work = tempfile.TemporaryDirectory()
        self.pipe = Pipeline(worker_commands(args), Path(self.work.name) / "logs")

    def __call__(self, a, out):
        from acemusic.audio_output import committed_pcm, write_wav
        from acemusic.options import validate_options
        from acemusic.session import Session

        options = validate_options(
            {
                "caption": a["prompt"],
                "lyrics": a.get("lyrics", ""),
                "duration": a["seconds"],
                "seed": a["seed"],
                "music": True,
                "cfg_scale": 1,
                "fixed_window": True,
                "streaming": False,
            }
        )
        with tempfile.TemporaryDirectory(dir=self.work.name) as d:
            session = Session(Path(d), options)
            self.pipe.run(session)
            if session.status != "complete":
                errors = [e["message"] for e in session.events if e["event"] == "error"]
                raise RuntimeError(errors or session.status)
            write_wav(committed_pcm(session.pcm), Path(out))

    def close(self):
        self.pipe.close()
        self.work.cleanup()


def load(name, root):
    if name == "ace":
        return Ace(root)
    if name == "vfx":
        from effects import run

        return run
    if name == "drama":
        from drama import Drama

        return Drama(root)
    from diffusion import diffusion

    return diffusion(name, root)


def main():
    channel = socket.socket(fileno=0)
    model = handle = None
    lines = channel.makefile("rb")
    for line in lines:
        try:
            r = json.loads(line)
            op = r["op"]
            if op == "stats":
                data = subprocess.check_output(
                    [
                        "nvidia-smi",
                        "--query-gpu=memory.free",
                        "--format=csv,noheader,nounits",
                        "-i",
                        "0",
                    ]
                )
                result = {"free_mib": int(data), "handle": handle}
            elif op == "load" and model is None:
                model = load(r["name"], r["path"])
                result = handle = {"slot": 0, "generation": r["generation"]}
            elif model is None or r.get("handle") != handle:
                raise ValueError("stale model handle")
            elif op == "run":
                model(r["inputs"], r["output"])
                result = True
            elif op == "free":
                if hasattr(model, "close"):
                    model.close()
                model = handle = None
                gc.collect()
                result = True
            else:
                raise ValueError("unknown operation")
            response = {"result": result}
        except Exception as e:  # noqa: BLE001 - report vendor failures across the socket
            traceback.print_exc(file=sys.stderr)
            response = {"error": str(e)}
        channel.sendall((json.dumps(response) + "\n").encode())

    if hasattr(model, "close"):
        model.close()


if __name__ == "__main__":
    main()
