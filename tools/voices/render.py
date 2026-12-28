"""Render Quick-RTS campaign and order lines with Kokoro v1.0 and FFmpeg."""
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

import numpy as np
import onnxruntime as ort
from kokoro_onnx import Kokoro

models = Path(sys.argv[1])
options = ort.SessionOptions()
options.intra_op_num_threads = 4
session = ort.InferenceSession(str(models / 'kokoro-v1.0.onnx'), options,
                               providers=['CPUExecutionProvider'])
cast = Kokoro.from_session(session, str(models / 'voices-v1.0.bin'))
folder = Path('app/assets/voices')
folder.mkdir(exist_ok=True)
clips = {}
actors = {'Scout Lyric': 'af_nova', 'Commander Vance': 'am_michael',
          'Chief Rowan': 'bf_emma', 'Archon Kael': 'bm_george',
          'Brood-Seer': 'af_kore', 'Convoy Lead': 'am_eric'}
crew = {'commander': actors['Commander Vance'], 'worker': 'am_puck',
        'infantry': 'am_fenrir', 'scout': actors['Scout Lyric'],
        'tech_weapon': 'af_bella', 'tank': 'am_onyx', 'paladin': 'bm_daniel',
        'howitzer': 'am_onyx'}


def normalize(line):
    return re.sub(r'(\d+)s\b', r'\1 seconds', line).replace('&', 'and')


# Campaign dialogue is recorded in short beats. Give the actors different rhythms,
# leaving silence before the payoff instead of speeding up a whole paragraph.
campaign_cast = {
    'Brood-Seer': ('af_kore', 1.05, 0.84, 190),
    'Commander Vance': ('am_michael', 1.08, 0.94, 115),
    'Scout Lyric': ('af_nova', 1.14, 1.04, 60),
    'Chief Rowan': ('bf_emma', 1.02, 0.96, 175),
    'Convoy Lead': ('am_eric', 0.99, 0.96, 145),
    'Archon Kael': ('bm_george', 1.03, 0.92, 210),
}


def record(line, speaker='af_heart', unit='', pitch=1, direction=None):
    key = unit + '|' + line if unit else normalize(line)
    text = normalize(line).replace('—', ', ').replace('Aether', 'Ether')
    text = re.sub(r'\(([^)]+)\)', r', \1', text)
    # Dispatch stays clear. Handsets have a tighter band and short, brisk reads.
    speed = 1.09 if unit else 0.96 if pitch < 1 else 1.01
    band = 'highpass=f=210,lowpass=f=5100' if unit else 'highpass=f=85,lowpass=f=9800'
    if direction:
        speaker, speed, pitch, pause = campaign_cast[direction]
        if direction == 'Brood-Seer':
            band = 'highpass=f=90,lowpass=f=8800,aecho=0.88:0.86:41|79:0.15|0.09'
        elif direction == 'Convoy Lead':
            band = 'highpass=f=170,lowpass=f=5200'
        elif direction == 'Archon Kael':
            band = 'highpass=f=100,lowpass=f=7600,aecho=0.85:0.82:62:0.15'
    filters = (f'asetrate={round(24000*pitch)},aresample=24000,{band},'
               'acompressor=threshold=0.12:ratio=3:attack=6:release=80,'
               'loudnorm=I=-18:TP=-2:LRA=7,apad=pad_dur=0.07')
    signature = f'kokoro-1/{key}/{text}/{speaker}/{speed}/{filters}'
    if direction:
        signature += f'/iron-pass-v1/{pause}'
    name = hashlib.sha256(signature.encode()).hexdigest()[:14]
    clips[key] = name
    path = folder / (name + '.mp3')
    if path.exists():
        return
    parts = re.split(r'(?<=[.!?]) +', text) if direction else [text]
    takes = []
    for i, part in enumerate(parts):
        pace = speed
        if direction and i:
            beat = pause
            if part.startswith(('Residents', 'Make that', 'It turns', 'Surgically', 'Oh.')):
                beat += 240
                pace *= 0.90
            takes.append(np.zeros(round(24000 * beat / 1000), dtype=np.float32))
        take, rate = cast.create(part, voice=speaker, speed=pace,
                                 lang='en-gb' if speaker.startswith('b') else 'en-us')
        takes.append(take)
    audio = np.concatenate(takes)
    tmp = path.with_suffix('.tmp.mp3')
    subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', '-f', 'f32le',
                    '-ar', str(rate), '-ac', '1', '-i', 'pipe:0', '-af', filters,
                    '-ar', '24000', '-b:a', '80k', str(tmp)],
                   input=np.asarray(audio, dtype='<f4').tobytes(), check=True)
    tmp.replace(path)
    print(name, line, flush=True)


for path in sorted(Path('native/content/missions').glob('mission_*.json')):
    mission = json.loads(path.read_text())
    def perform(line, who):
        record(line, direction=who)

    # Each paragraph is a separate radio take, including the field orders.
    speakers = ['Scout Lyric', 'Commander Vance', 'Chief Rowan']
    for i, paragraph in enumerate(mission['briefing'].split('\n\n')):
        perform(paragraph.strip(), speakers[i % len(speakers)])
    initial = []
    for obj in mission['objectives']:
        label = obj['label']
        reason = mission.get('world', {}).get('stakes', {}).get(label)
        if reason:
            perform(reason, 'Commander Vance')
        reaction = mission.get('world', {}).get('reactions', {}).get(label)
        if reaction:
            who, line = reaction[1:].split('] ', 1)
            perform(line, who)
        for key in ('radio', 'veteran_radio'):
            radio = obj.get('operation', {}).get(key)
            if radio:
                who, line = radio[1:].split('] ', 1)
                perform(line, who)
        if obj.get('after'):
            record('New objective. ' + label + '.')
        else:
            initial.append(label)
        record('Objective complete. ' + label + '.')
    record('Orders. ' + '. '.join(initial) + '.')
    for event in mission['triggers']:
        message = event.get('text') or event.get('label', '')
        if message.startswith('['):
            who, line = message[1:].split('] ', 1)
            perform(line, who)
        elif event.get('label'):
            record(event['label'])
for line in ['Victory.', 'Victory. All objectives complete.', 'Convoy lost. Mission failed.',
             'Defeat. Mission failed.']:
    record(line)
for unit in json.loads(Path('native/content/units.json').read_text())['units']:
    role = unit['id'].removeprefix('vanguard_')
    if role not in crew:
        continue
    for kind, lines in unit['barks'].items():
        if kind == 'select':
            continue
        for line in lines:
            record(line, crew[role], unit['id'])
Path('app/lib/src/audio/voice_clips.dart').write_text(
    '// Generated by tools/voices/render.py.\nconst voiceClips = <String, String>{\n' +
    ''.join(f'  {json.dumps(key, ensure_ascii=False)}: "{name}",\n'
            for key, name in sorted(clips.items())) + '};\n')
subprocess.run(['dart', 'format', '-l', '90', 'app/lib/src/audio/voice_clips.dart'], check=True)
