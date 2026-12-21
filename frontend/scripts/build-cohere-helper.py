#!/usr/bin/env python3
"""Build the pinned, isolated Cohere runtime; run inside the platform C++ build environment."""
import argparse
import os
import pathlib
import shutil
import subprocess
import sys

parser = argparse.ArgumentParser()
parser.add_argument('--cuda', action='store_true')
parser.add_argument('--target', default='')
parser.add_argument('--source', help='Optional local checkout of the pinned transcribe.cpp revision')
parser.add_argument('--skip-version-check', action='store_true', help='GPU-less GitHub CUDA build only; inspect the binary statically instead')
args = parser.parse_args()
if args.skip_version_check and not (args.cuda and sys.platform == 'win32' and os.environ.get('GITHUB_ACTIONS') == 'true'):
    raise SystemExit('Skipping helper execution is restricted to hosted Windows CUDA builds')
repo = pathlib.Path(__file__).resolve().parents[2]
variant = 'cuda' if args.cuda else 'cpu-metal'
# An isolated checkout can share Cargo's target cache without sharing CMake's
# absolute source path. A dedicated build directory preserves the old cache.
build_override = os.environ.get('COHERE_BUILD_DIR')
build = pathlib.Path(build_override).resolve() if build_override else repo / 'target' / f'cohere-{args.target or sys.platform}-{variant}'
output = repo / 'frontend/src-tauri/cohere-helper'
# Reuse a previously supplied checkout consistently on incremental builds;
# otherwise CMake keeps using it while license staging looks in _deps instead.
cache = build / 'CMakeCache.txt'
if not args.source and cache.is_file():
    for line in cache.read_text(encoding='utf-8').splitlines():
        if line.startswith('FETCHCONTENT_SOURCE_DIR_TRANSCRIBE:'):
            override = line.partition('=')[2].strip()
            if override:
                args.source = override
            break
command = ['cmake', '-S', str(repo / 'frontend/cohere-helper'), '-B', str(build),
           '-DCMAKE_BUILD_TYPE=Release', f'-DTRANSCRIBE_CUDA={"ON" if args.cuda else "OFF"}',
           '-DTRANSCRIBE_X86_CONSERVATIVE=ON']
if sys.platform == 'win32':
    command += ['-G', 'Ninja']
    command += ['-DCMAKE_PROJECT_INCLUDE=' + (repo / '.github/force-portable-ggml.cmake').as_posix()]
if args.cuda:
    command += ['-DCMAKE_CUDA_ARCHITECTURES=' + os.environ.get('CMAKE_CUDA_ARCHITECTURES', '75;80;86;89;120')]
if args.target:
    if 'apple-darwin' in args.target:
        command += [f'-DCMAKE_OSX_ARCHITECTURES={"arm64" if args.target.startswith("aarch64") else "x86_64"}',
                    '-DCMAKE_OSX_DEPLOYMENT_TARGET=14.2']
if args.source:
    source = pathlib.Path(args.source).resolve()
    revision = subprocess.check_output(['git', '-C', str(source), 'rev-parse', 'HEAD'], text=True).strip()
    if revision != 'fcdf11ce393741db1bf7a84c9d3b6d74c6684866':
        raise SystemExit('Local transcribe.cpp checkout does not match pinned revision')
    subprocess.run(['git', '-C', str(source), 'diff', '--exit-code', 'HEAD', '--'], check=True)
    command += [f'-DFETCHCONTENT_SOURCE_DIR_TRANSCRIBE={source}']
subprocess.run(command, check=True)
jobs = int(os.environ.get('COHERE_BUILD_JOBS', '4'))
if not 1 <= jobs <= 16:
    raise SystemExit('COHERE_BUILD_JOBS must be between 1 and 16')
subprocess.run(['cmake', '--build', str(build), '--config', 'Release', '--target', 'cohere-helper', '-j', str(jobs)], check=True)
output.mkdir(parents=True, exist_ok=True)
binary = 'cohere-helper.exe' if sys.platform == 'win32' else 'cohere-helper'
matches = list(build.glob('**/' + binary))
if len(matches) != 1:
    raise SystemExit(f'Expected one Cohere helper, found {len(matches)}')
shutil.copy2(matches[0], output / binary)
shutil.copy2(repo / 'frontend/cohere-helper/NOTICE.md', output / 'NOTICE.md')
source = pathlib.Path(args.source).resolve() if args.source else build / '_deps/transcribe-src'
for name in ['LICENSE', 'THIRD-PARTY-LICENSES.md']:
    shutil.copy2(source / name, output / name)
if not args.skip_version_check:
    subprocess.run([str(output / binary), '--version'], check=True)
else:
    print('Hosted CUDA build: helper execution requires a separate physical GPU qualification.')
print(f'Cohere helper staged at {output}')
