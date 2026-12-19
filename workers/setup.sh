#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
family=${1:?Choose ace, diffusers, vfx, drama or tela}
env=".venvs/$family"
install_packages() {
    uv venv --allow-existing --python 3.12 "$env"
    uv pip install --python "$env/bin/python" "$@"
}
case "$family" in
    ace) install_packages 'acemusic[pytorch] @ git+https://github.com/ACE-Music/ACE-Music-V1-Flash@7b525551f3419b2e106d848f5ed413a2f0b0c84a' torchvision ;;
    diffusers) install_packages 'diffusers @ git+https://github.com/huggingface/diffusers@0a0bdb377aa7716a1f5033faaa370c088f6903a8' torch torchvision transformers accelerate sentencepiece protobuf pillow soundfile scipy av imageio imageio-ffmpeg ftfy torchaudio einops ;;
    vfx) install_packages torch nvidia-vfx numpy ;;
    drama) install_packages --prerelease=allow --overrides workers/drama-overrides.txt 'sglang-omni[fishaudio] @ git+https://github.com/sgl-project/sglang-omni@448cb1428f6360cc92a46655fd6bf4612ddcb582' ;;
    tela)
        mkdir -p "$env/bin"
        # Use the CUDA-compatible host compiler installed alongside GCC 16 on this machine.
        if command -v g++-15 >/dev/null && command -v gcc-15 >/dev/null; then
            export CC="${CC:-gcc-15}" CXX="${CXX:-g++-15}"
            export CUDAHOSTCXX="${CUDAHOSTCXX:-$CXX}"
        fi
        if [ ! -d "$env/src" ]; then git clone --filter=blob:none https://github.com/sfumato-ai/tela "$env/src"; fi
        git -C "$env/src" checkout --detach 864dd152aafde587110d46b01aa614e7b7d041ae
        cmake -S "$env/src/native" -B "$env/build" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_CUDA_ARCHITECTURES=native
        cmake --build "$env/build" --target tela -j 5
        cp "$env/build/tela" "$env/bin/"
        ;;
    *) echo "Unknown worker family: $family" >&2; exit 1 ;;
esac
