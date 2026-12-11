"""Attach a verified hosted CUDA installer to a source-compatible existing release."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

def gh(*args):
    return subprocess.check_output(['gh', *args], text=True)

def attach(repo, tag, folder):
    release = json.loads(gh('api', f'repos/{repo}/releases/tags/{tag}'))
    version = tag.removeprefix('v')
    name = f'Meetily-Ultra_{version}_windows-x64-cuda-setup.exe'
    installer = folder / name
    report = json.loads((folder / 'cuda-architectures.json').read_text())
    required = {'75', '80', '86', '89', '120'}
    if set(report['required']) != required or any(not required <= set(found) for found in report['binaries'].values()):
        raise RuntimeError('Incomplete CUDA architecture coverage')
    if len(report['binaries']) != 3:
        raise RuntimeError('Expected architecture evidence for all three engines')
    with installer.open('rb') as file:
        checksum = hashlib.file_digest(file, 'sha256').hexdigest()
    if (folder / (name + '.sha256')).read_text().split()[0] != checksum:
        raise RuntimeError('CUDA installer checksum mismatch')
    assets = {item['name']: item for item in release['assets']}
    # Validate the existing manifest before replacing it; baseline assets are kept.
    with tempfile.TemporaryDirectory() as temp:
        gh('release', 'download', tag, '--repo', repo, '--pattern', 'SHA256SUMS.txt', '--dir', temp)
        manifest = (Path(temp) / 'SHA256SUMS.txt').read_bytes()
    if 'sha256:' + hashlib.sha256(manifest).hexdigest() != assets['SHA256SUMS.txt']['digest']:
        raise RuntimeError('Existing release checksum manifest does not match GitHub digest')
    sums = {}
    for line in manifest.decode().splitlines():
        digest, filename = line.split(maxsplit=1)
        filename = filename.strip().lstrip('*')
        if assets[filename].get('digest') != 'sha256:' + digest:
            raise RuntimeError('Existing release asset digest mismatch: ' + filename)
        sums[filename] = digest
    if name in assets:
        if assets[name].get('digest') != 'sha256:' + checksum:
            raise RuntimeError('A different CUDA installer already exists; refusing to overwrite it')
    else:
        gh('release', 'upload', tag, str(installer), '--repo', repo)
    current = json.loads(gh('api', f'repos/{repo}/releases/tags/{tag}'))
    uploaded = next(item for item in current['assets'] if item['name'] == name)
    if uploaded.get('digest') != 'sha256:' + checksum:
        raise RuntimeError('Uploaded CUDA digest mismatch')
    sums[name] = checksum
    manifest_path = folder / 'SHA256SUMS.txt'
    manifest_path.write_text(''.join(f'{value}  {key}\n' for key, value in sorted(sums.items())), newline='\n')
    gh('release', 'upload', tag, str(manifest_path), '--repo', repo, '--clobber')
    updated = json.loads(gh('api', f'repos/{repo}/releases/tags/{tag}'))
    uploaded_manifest = next(item for item in updated['assets'] if item['name'] == 'SHA256SUMS.txt')
    if uploaded_manifest.get('digest') != 'sha256:' + hashlib.sha256(manifest_path.read_bytes()).hexdigest():
        raise RuntimeError('Updated release manifest digest mismatch')
    old = '**Windows CUDA is pending full SM75/80/86/89/120 verification. The RTX 5080-only local test installer is not included as the general CUDA release.**'
    note = '**Windows CUDA is available for SM75/80/86/89/120 (RTX 20/30/40/50 and Ampere SM80). The hosted build verified all three engine binaries and installer contents; physical GPU inference was not run on the hosted runner. Requires a CUDA 13-compatible NVIDIA driver.**'
    body = updated['body'].replace(old, note) if old in updated['body'] else updated['body'] + '\n\n' + note
    body = body.replace('Downloads available: Windows x64 CPU setup, macOS Apple Silicon DMG and Intel DMG.',
                        'Downloads available: Windows x64 CPU setup, Windows NVIDIA CUDA setup, macOS Apple Silicon DMG and Intel DMG.')
    body = body.replace('covers all three installers.', 'covers all four installers.')
    payload = folder / 'release-notes-update.json'
    payload.write_text(json.dumps({'body': body}))
    gh('api', '--method', 'PATCH', f'repos/{repo}/releases/{updated["id"]}', '--input', str(payload))
    print('Attached verified multi-architecture CUDA installer:', updated['html_url'])

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--repo', required=True)
    parser.add_argument('--tag', required=True)
    parser.add_argument('--folder', type=Path, required=True)
    args = parser.parse_args()
    attach(args.repo, args.tag, args.folder)
