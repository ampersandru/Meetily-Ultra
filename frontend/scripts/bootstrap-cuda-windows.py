"""Install the pinned NVIDIA build components on an ephemeral Windows CI runner.

No display driver or GPU is required. Components come from NVIDIA's redistributable
manifest; each archive is checked before extraction into this script's owned SDK.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import subprocess
import time
import urllib.request
import zipfile

BASE = 'https://developer.download.nvidia.com/compute/cuda/redist/'
LOCK = Path(__file__).with_name('cuda-windows-13.0.2.json')
REQUIRED = ['bin/nvcc.exe', 'bin/cuobjdump.exe', 'bin/ptxas.exe',
            'nvvm/bin/cicc.exe', 'nvvm/libdevice/libdevice.10.bc',
            'include/cuda_runtime.h', 'include/cublas_v2.h', 'include/nvml.h',
            'include/crt/host_config.h', 'include/cccl/cuda/std/version',
            'lib/x64/cuda.lib', 'lib/x64/cudart_static.lib',
            'lib/x64/cublas.lib', 'bin/x64/cudart64_13.dll',
            'bin/x64/cublas64_13.dll', 'bin/x64/cublasLt64_13.dll']

def verify_archive(path, checksum):
    with path.open('rb') as file:
        actual = hashlib.file_digest(file, 'sha256').hexdigest()
    if actual != checksum:
        raise RuntimeError(f'CUDA archive SHA256 mismatch: {path.name}')

def extract_component(archive, destination):
    with zipfile.ZipFile(archive) as bundle:
        for member in bundle.infolist():
            name = PurePosixPath(member.filename)
            if name.is_absolute() or '..' in name.parts or '\\' in member.filename or ':' in member.filename:
                raise RuntimeError('Unsafe CUDA archive path')
            if (member.external_attr >> 16) & 0o170000 == 0o120000:
                raise RuntimeError('CUDA archive symlinks are not supported')
            # NVIDIA wraps each component in one archive-specific root folder.
            if len(name.parts) < 2:
                continue
            output = destination.joinpath(*name.parts[1:])
            if member.is_dir():
                output.mkdir(parents=True, exist_ok=True)
            else:
                output.parent.mkdir(parents=True, exist_ok=True)
                with bundle.open(member) as source, output.open('wb') as target:
                    shutil.copyfileobj(source, target)

def install(destination):
    spec = json.loads(LOCK.read_text())
    marker = destination / '.meetily-cuda-sdk.json'
    if destination.exists() and any(destination.iterdir()) and not marker.exists():
        raise RuntimeError('CUDA destination is not an owned SDK directory')
    destination.mkdir(parents=True, exist_ok=True)
    if marker.exists() and json.loads(marker.read_text()).get('version') != spec['version']:
        raise RuntimeError('Use a separate directory for a different CUDA SDK')
    marker.write_text(json.dumps({'version': spec['version'], 'state': 'installing'}))
    downloads = destination / '.archives'
    downloads.mkdir(exist_ok=True)
    for name, item in spec['components'].items():
        relative = PurePosixPath(item['relative_path'])
        if relative.is_absolute() or '..' in relative.parts or ':' in str(relative):
            raise RuntimeError('Invalid locked CUDA component URL')
        archive = downloads / relative.name
        print(f'Installing CUDA component {name}', flush=True)
        for attempt in range(3):
            try:
                with urllib.request.urlopen(BASE + str(relative), timeout=120) as response, archive.open('wb') as output:
                    shutil.copyfileobj(response, output, 1024 * 1024)
                verify_archive(archive, item['sha256'])
                break
            except Exception:
                if attempt == 2:
                    raise
                time.sleep(2 ** attempt)
        extract_component(archive, destination)
        archive.unlink()
    missing = [name for name in REQUIRED if not (destination / name).is_file()]
    if missing:
        raise RuntimeError('Incomplete CUDA SDK: ' + ', '.join(missing))
    subprocess.run([str(destination / 'bin/nvcc.exe'), '--version'], check=True)
    marker.write_text(json.dumps({'version': spec['version'], 'state': 'ready', 'components': spec['components']}, indent=2))
    if os.environ.get('GITHUB_ENV'):
        with open(os.environ['GITHUB_ENV'], 'a', encoding='utf-8') as file:
            file.write(f'CUDA_PATH={destination}\nCUDA_TOOLKIT_ROOT_DIR={destination}\n')
        with open(os.environ['GITHUB_PATH'], 'a', encoding='utf-8') as file:
            for path in ['bin', 'bin/x64', 'nvvm/bin/x64']:
                file.write(str(destination / path) + '\n')
    print('Pinned CUDA SDK ready:', destination, flush=True)

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--destination', type=Path, default=Path('C:/cuda'))
    install(parser.parse_args().destination.resolve())
