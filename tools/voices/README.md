# Quick RTS field voices

Campaign and unit lines are rendered offline using [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M)
and the [Kokoro ONNX v1.0 files](https://github.com/thewh1teagle/kokoro-onnx/releases/tag/model-files-v1.0).
Only the resulting MP3 performances are bundled. The game does not download
models or send dialogue to a speech service. Custom lines without a matching
clip use the platform speech fallback when available.

Dispatch uses Heart. Each named character and unit role has a voice assignment
in [the renderer](render.py). Vance and Lyric retain their voices when receiving
orders. Unit replies use faster delivery and a narrower radio band. Dispatch
and story transmissions keep more high frequencies. All voices pass through
compression and loudness normalization.

## Regeneration

Install FFmpeg and Dart. Download `kokoro-v1.0.onnx` and `voices-v1.0.bin` from
the linked release into the same directory outside the project. From the repo
root, run the following commands with Python 3.12.

```sh
python3.12 -m venv /tmp/quick-rts-voices
/tmp/quick-rts-voices/bin/pip install kokoro-onnx==0.6.1
/tmp/quick-rts-voices/bin/python tools/voices/render.py /path/to/model-directory
```

The script caches clips by voice, line, delivery and filters. It regenerates
the Dart lookup table after synthesis completes. When retiring a cast, remove
only the old generated MP3s no longer referenced by the table.

All ten chapters use the offline Kokoro cast with per-character speed, pitch, pauses
between short beats and radio filters in `campaign_cast` and `record`. Keep the
speaker tag in a trigger's `text` or wave `label` in the form `[Scout Lyric] Line`.
The renderer strips the tag for the clip lookup. A warning on a wave label
plays when the assault actually launches. A separate timed line could announce
a wave the player prevented.
