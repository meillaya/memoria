# Pinned model artifacts (mirrored from crates/memoria-core/models.toml).
# `kind = "file"` installs `<id>.bin`; `kind = "parakeet-onnx"` unpacks the
# ONNX files under `<id>/`.
{
  "whisper-large-v3-turbo-q5_0" = {
    kind = "file";
    url = "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin";
    hash = "sha256-OUIhcJzVrR9AxG5gMcphvOiJMebgiMGIKUxtWlX/p+I=";
    license = "MIT";
  };
  "whisper-tiny-en" = {
    kind = "file";
    url = "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-tiny.en.bin";
    hash = "sha256-kh5M+Ghv3Zk9zQgaXaW2w2W/3hFi5ysI11rHUomSCx8=";
    license = "MIT";
  };
  "parakeet-tdt-v3-int8" = {
    kind = "parakeet-onnx";
    url = "https://github.com/Kieirra/murmure-model/releases/download/1.0.0/parakeet-tdt-0.6b-v3-int8.zip";
    hash = "sha256-xdAZfguYVS2LiMVp29lxUZm2j20N4XBFuW6FQdT3XAM=";
    license = "CC-BY-4.0";
  };
}
