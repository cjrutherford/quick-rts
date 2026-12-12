# Quick RTS field voices

The bundled MP3 files are synthetic performances of Quick RTS campaign and
unit text. The clips use the [Piper LibriTTS-R medium model](https://huggingface.co/rhasspy/piper-voices/tree/main/en/en_US/libritts_r/medium).
Its [model card](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/libritts_r/medium/MODEL_CARD)
credits [LibriTTS-R](https://www.openslr.org/141/) by Yuma Koizumi and colleagues
([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)). The original
speech dataset and model weights are not distributed with the game. The
renderer assigns speakers by role and applies speech synthesis, pitch changes,
filtering, compression and loudness normalization.

To regenerate, install piper-tts and FFmpeg, then download the model and its
matching .onnx.json sidecar into the same directory. Run from the repo root.

```sh
python3 tools/voices/render.py /path/to/en_US-libritts_r-medium.onnx
```

The script caches audio by line, speaker and pitch. If you change the filters,
move the existing voices directory aside before rendering. The client loads
one clip at a time and uses system speech for custom lines.
