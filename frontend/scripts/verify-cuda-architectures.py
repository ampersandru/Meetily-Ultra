"""Verify compiled GPU coverage without executing CUDA binaries on a GPU-less runner."""
import argparse
import json
from pathlib import Path
import re
import subprocess

SUPPORTED = {'75', '80', '86', '89', '120'}

def parse_architectures(output):
    return set(re.findall(r'(?<![A-Za-z0-9])sm_(\d+)[a-z]?(?=[^\d]|$)', output))

def inspect(binary, tool):
    result = subprocess.run([str(tool), '--list-elf', str(binary)], text=True, capture_output=True, check=True, timeout=120)
    found = parse_architectures(result.stdout + result.stderr)
    missing = SUPPORTED - found
    if missing:
        raise RuntimeError(f'{binary.name} is missing CUDA SM targets: {sorted(missing)}')
    return sorted(found, key=int)

def verify(root, profile, tool, report=None):
    binaries = {
        'Whisper/application': profile / 'meetily-ultra.exe',
        'AI/embeddings': root / 'frontend/src-tauri/binaries/llama-helper-x86_64-pc-windows-msvc.exe',
        'Cohere': root / 'frontend/src-tauri/cohere-helper/cohere-helper.exe',
    }
    coverage = {name: inspect(path, tool) for name, path in binaries.items()}
    result = {'required': sorted(SUPPORTED, key=int), 'binaries': coverage, 'physicalGpuInferenceTested': False}
    if report:
        report.parent.mkdir(parents=True, exist_ok=True)
        report.write_text(json.dumps(result, indent=2))
    print(json.dumps(result, indent=2))
    return result

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, required=True)
    parser.add_argument('--profile', type=Path, required=True)
    parser.add_argument('--cuobjdump', type=Path, required=True)
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    verify(args.root, args.profile, args.cuobjdump, args.report)
