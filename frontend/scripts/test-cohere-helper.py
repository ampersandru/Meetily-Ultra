#!/usr/bin/env python3
"""Opt-in real-model protocol smoke test; supply a nonprivate 16 kHz mono PCM16 WAV."""
import argparse
import json
import pathlib
import struct
import subprocess
import time
import wave

p = argparse.ArgumentParser()
p.add_argument('--helper', required=True)
p.add_argument('--model', required=True)
p.add_argument('--wav', required=True)
p.add_argument('--expect', default='')
p.add_argument('--backend', default='', help='Require the actual compute backend, e.g. cpu or cuda')
args = p.parse_args()
with wave.open(args.wav, 'rb') as wav:
    assert (wav.getframerate(), wav.getnchannels(), wav.getsampwidth()) == (16000, 1, 2)
    count = wav.getnframes()
    assert 0 < count <= 30 * 16000
    samples = struct.unpack('<' + 'h' * count, wav.readframes(count))
audio = struct.pack('<' + 'f' * count, *[v / 32768 for v in samples])
# Two requests on one process verify model reuse and binary frame boundaries.
requests = b''.join(f'en {words} {count}\n'.encode() + audio for words in [0, 1])
t = time.monotonic()
result = subprocess.run([args.helper, str(pathlib.Path(args.model).resolve())], input=requests,
                        stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=240, check=True)
lines = [json.loads(line) for line in result.stdout.splitlines()]
assert len(lines) == 3 and lines[0].get('ready') == 1, lines
for words, output in zip([False, True], lines[1:]):
    assert 'error' not in output and output['text'].strip(), output
    assert args.expect.lower() in output['text'].lower(), output
    if args.backend:
        # The runtime reports device names (CPU, CUDA0, Metal), not just kinds.
        assert output.get('backend', '').lower().startswith(args.backend.lower()), output
    assert bool(output['words']) == words
    for w in output['words']:
        assert 0 <= w['start'] <= w['end'] <= count / 16 + 100, w
    print(json.dumps(output, ensure_ascii=False))
print(f'PASS: {pathlib.Path(args.model).name}; {count/16000:.2f}s audio; two warm-process requests; '
      f'{time.monotonic()-t:.2f}s total including model loading. Not a latency benchmark.')
