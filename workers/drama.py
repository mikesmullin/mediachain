"""Run one local SGLang Omni instance under the worker's process group."""

import json
import socket
import subprocess
import sys
import time
import urllib.request
from pathlib import Path


class Drama:
    def __init__(self, root):
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        self.url = f"http://127.0.0.1:{port}"
        binary = Path(sys.executable).with_name("sgl-omni")
        self.server = subprocess.Popen(
            [
                str(binary),
                "serve",
                "--model-path",
                root,
                "--host",
                "127.0.0.1",
                "--port",
                str(port),
                "--tts_engine.gpu_memory_fraction",
                "0.76",
                "--vocoder.factory.codec_path",
                root,
                "--vocoder.gpu_memory_fraction",
                "0.14",
                "--preprocessing.total_reserve_bytes",
                "2GiB",
                "--tts_engine.factory.max_new_tokens",
                "384",
                "--tts_engine.factory.max_running_requests",
                "1",
                "--tts_engine.engine.cuda_graph_backend_prefill",
                "disabled",
                "--tts_engine.engine.cuda_graph_backend_decode",
                "disabled",
                "--tts_engine.factory.first_frame_cuda_graphs",
                "false",
                "--preprocessing.factory.reference_encode_graph_max_seconds",
                "0",
                "--vocoder.factory.window_cuda_graphs",
                "false",
            ]
        )
        for _ in range(600):
            if self.server.poll() is not None:
                raise RuntimeError(f"sgl-omni exited {self.server.returncode}")
            try:
                with urllib.request.urlopen(
                    self.url + "/health", timeout=2
                ) as response:
                    if response.status == 200:
                        return
            except OSError:
                pass
            time.sleep(1)
        raise TimeoutError("Drama startup timed out")

    def __call__(self, a, out):
        request = urllib.request.Request(
            self.url + "/v1/audio/speech",
            data=json.dumps({"input": a["prompt"], "response_format": "wav"}).encode(),
            headers={"Content-Type": "application/json"},
        )
        # FlashInfer and SGLang compile kernels on the first speech request.
        with urllib.request.urlopen(request, timeout=1800) as response:
            Path(out).write_bytes(response.read())

    def close(self):
        self.server.terminate()
