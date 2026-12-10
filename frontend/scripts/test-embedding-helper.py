"""Opt-in real-GGUF smoke test. Uses synthetic text, never saved meetings."""
import argparse
import json
import math
import re
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--helper', required=True)
parser.add_argument('--model', required=True)
parser.add_argument('--expect-cuda', action='store_true')
args = parser.parse_args()
request = {
    'type': 'embed', 'model_path': args.model, 'context_size': 2048,
    'texts': [
        'task: search result | query: When is the project deadline?',
        'title: Planning | text: The project deadline is next Friday.',
        'title: Recipes | text: Bake the chocolate cake at 180 degrees.',
    ],
}
payload = '\n'.join(json.dumps(row) for row in [request, request, {'type': 'shutdown'}]) + '\n'
result = subprocess.run([args.helper], input=payload.encode(), capture_output=True, timeout=180, check=True)
rows = [json.loads(line) for line in result.stdout.splitlines()]
assert len(rows) == 3 and rows[-1]['type'] == 'goodbye', 'Unexpected helper protocol'
for row in rows[:2]:
    assert row['type'] == 'embeddings' and not row.get('error'), row.get('error')
    vectors = row['embeddings']
    assert row['dimensions'] == 768 and len(vectors) == 3, 'Wrong projected embedding width/count'
    for vector in vectors:
        assert len(vector) == 768 and all(math.isfinite(value) for value in vector)
        assert abs(sum(value * value for value in vector) - 1) < 0.001, 'Vector is not normalized'
    related = sum(a * b for a, b in zip(vectors[0], vectors[1]))
    unrelated = sum(a * b for a, b in zip(vectors[0], vectors[2]))
    assert related > unrelated, (related, unrelated)
assert all(abs(a-b) < 1e-5 for first, second in zip(rows[0]['embeddings'], rows[1]['embeddings']) for a,b in zip(first,second)), 'Session reuse changed embeddings'
if args.expect_cuda:
    stderr = result.stderr.decode('utf-8', 'replace')
    assert re.search(r'CUDA\d+.*model buffer size', stderr), 'Model was not placed on CUDA'
    assert re.search(r'offloaded [1-9]\d*/\d+ layers to GPU', stderr), 'No GPU layers were offloaded'
print('PASS: EmbeddingGemma 2; 768 finite normalized dimensions; retrieval ranking; persistent reuse' + ('; CUDA offload' if args.expect_cuda else ''))
