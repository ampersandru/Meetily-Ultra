"""Verify a native Ultra bundle before publishing and emit a named release asset."""
import hashlib, json, os, pathlib, plistlib, shutil, subprocess, sys, tempfile
ROOT = pathlib.Path(__file__).resolve().parents[2]
CONFIG = json.loads((ROOT/'frontend/src-tauri/tauri.conf.json').read_text())
VERSION = CONFIG['version']
PLATFORM, TARGET = sys.argv[1:3]
VARIANT = sys.argv[3] if len(sys.argv)>3 else 'cpu'
PROFILE = pathlib.Path(os.environ.get('CARGO_TARGET_DIR', ROOT/'target'))/TARGET/'release'
DIST = ROOT/'dist-ultra'; DIST.mkdir(exist_ok=True)
SKIP_CUDA_EXECUTION = '--skip-cuda-execution' in sys.argv[4:]
if SKIP_CUDA_EXECUTION and not (PLATFORM == 'windows' and VARIANT == 'cuda' and os.environ.get('GITHUB_ACTIONS') == 'true'):
    raise RuntimeError('Execution skip is restricted to hosted Windows CUDA verification')
def run(*args, **kwargs): return subprocess.check_output(args, **kwargs)
def require(condition, message):
    if not condition: raise RuntimeError(message)
def smoke(sidecars):
    suffix = '.exe' if PLATFORM == 'windows' else ''
    require(b'meetily-server' in run(str(sidecars/('meetily-server'+suffix)),'--version'), 'Server sidecar smoke failed')
    require(b'ffmpeg version' in run(str(sidecars/('ffmpeg'+suffix)),'-version'), 'FFmpeg smoke failed')
    # Reject cached pre-EmbeddingGemma-2 native libraries, even when ping works.
    require(b'gemma-embedding2' in (sidecars/('llama-helper'+suffix)).read_bytes(), 'Stale llama-helper: gemma-embedding2 architecture is missing')
    if SKIP_CUDA_EXECUTION:
        print('GPU-less hosted verification: CUDA sidecar execution not performed.')
        return
    result = run(str(sidecars/('llama-helper'+suffix)),input=b'{"type":"ping"}\n{"type":"shutdown"}\n').decode()
    messages = [json.loads(line) for line in result.splitlines() if line.startswith('{')]
    require(any(x.get('type')=='pong' for x in messages), 'llama-helper did not respond')
if PLATFORM == 'windows':
    run('node', str(ROOT/'.github/verify-portable-ggml.cjs'), str(PROFILE))
    installers = list((PROFILE/'bundle/nsis').glob(f'{CONFIG["productName"]}_{VERSION}_x64-setup.exe'))
    require(len(installers) == 1, 'Expected exactly one installer for this version')
    installer = installers[0]
    if VARIANT == 'cuda':
        from importlib.util import spec_from_file_location, module_from_spec
        spec = spec_from_file_location('cuda_architectures', ROOT/'frontend/scripts/verify-cuda-architectures.py')
        arch = module_from_spec(spec); spec.loader.exec_module(arch)
        tool = pathlib.Path(os.environ['CUDA_PATH'])/'bin/cuobjdump.exe'
        arch.verify(ROOT, PROFILE, tool, DIST/'cuda-architectures.json')
    seven = shutil.which('7z') or 'C:/Program Files/7-Zip/7z.exe'
    require(pathlib.Path(seven).is_file(), '7-Zip is required for installer verification')
    run(seven,'t',str(installer))
    with tempfile.TemporaryDirectory(prefix='ultra-payload-') as folder:
        run(seven,'x',str(installer),'-o'+folder,'-y','meetily-ultra.exe','ffmpeg.exe','llama-helper.exe','meetily-server.exe','server-web/*','runtime-deps/*','binaries/onnxruntime/*','cohere-helper/*','resources/youtube/*')
        stage = pathlib.Path(folder)
        packaged = (stage/'meetily-ultra.exe').read_bytes().replace(b'__TAURI_BUNDLE_TYPE_VAR_NSS',b'__TAURI_BUNDLE_TYPE_VAR_UNK')
        require(packaged == (PROFILE/'meetily-ultra.exe').read_bytes(), 'Wrong packaged application')
        for name in ['ffmpeg','llama-helper','meetily-server']:
            require((stage/(name+'.exe')).read_bytes() == (ROOT/f'frontend/src-tauri/binaries/{name}-{TARGET}.exe').read_bytes(), 'Wrong sidecar '+name)
        for name in ['onnxruntime.dll','onnxruntime_providers_shared.dll','DirectML.dll']:
            source=(ROOT/'frontend/src-tauri/binaries/onnxruntime'/name).read_bytes()
            for rel in ['binaries/onnxruntime','runtime-deps']:
                require((stage/rel/name).read_bytes()==source,'Wrong packaged runtime '+name)
        require((stage/'runtime-deps/vc_redist.x64.exe').stat().st_size>1_000_000,'Missing Visual C++ runtime installer')
        if os.environ.get('VCToolsVersion'):
            runtime=str(stage/'runtime-deps/vc_redist.x64.exe').replace("'", "''")
            actual=run('powershell.exe','-NoProfile','-NonInteractive','-Command',"(Get-Item -LiteralPath '"+runtime+"').VersionInfo.ProductVersion").decode().strip()
            def version_parts(text): return tuple(int(x) for x in text.split('.'))
            require(version_parts(actual)>=version_parts(os.environ['VCToolsVersion']), 'Packaged Visual C++ runtime is older than the compiler')

        os.environ['PATH']=str(stage/'binaries/onnxruntime')+os.pathsep+os.environ['PATH']
        if VARIANT == 'cuda':
            for name in ['cudart64_13.dll','cublas64_13.dll','cublasLt64_13.dll']:
                require((stage/'runtime-deps'/name).read_bytes()==(ROOT/'frontend/src-tauri/runtime-deps'/name).read_bytes(), 'Wrong CUDA runtime '+name)
            os.environ['PATH']=str(stage/'runtime-deps')+os.pathsep+os.environ['PATH']
        youtube_node=stage/'resources/youtube/node.exe'
        require(hashlib.sha256(youtube_node.read_bytes()).hexdigest()=='48d1892809ac34d21aed7b21b3fbf6d6a4273b34a6637215e02f2d8fcefcb38e','Missing or incorrect YouTube JavaScript runtime')
        require(run(str(youtube_node),'--version').strip()==b'v24.24.0','YouTube runtime smoke failed')
        smoke(stage)
        helper=stage/'cohere-helper/cohere-helper.exe'
        require(helper.read_bytes()==(ROOT/'frontend/src-tauri/cohere-helper/cohere-helper.exe').read_bytes(), 'Wrong Cohere helper')
        if SKIP_CUDA_EXECUTION:
            require(b'protocol 1' in helper.read_bytes(), 'Missing Cohere helper protocol identity')
        else:
            require(b'protocol 1' in run(str(helper),'--version'), 'Cohere helper smoke failed')
    suffix='-cuda' if VARIANT=='cuda' else ''
    output=DIST/f'Meetily-Ultra_{VERSION}_windows-x64{suffix}-setup.exe'
    shutil.copy2(installer,output)
else:
    app=PROFILE/'bundle/macos/Meetily Ultra.app'
    info=plistlib.loads((app/'Contents/Info.plist').read_bytes())
    require(info['CFBundleIdentifier']=='com.ampersandru.meetily-ultra','Wrong app ID')
    require(info['CFBundleShortVersionString']==VERSION,'Wrong app version')
    require(info.get('NSMicrophoneUsageDescription') and info.get('NSAudioCaptureUsageDescription'),'Missing capture permissions')
    require(info.get('LSMinimumSystemVersion')=='14.2','Wrong macOS deployment target')
    architecture='arm64' if TARGET.startswith('aarch64') else 'x86_64'
    for executable in ['meetily-ultra','ffmpeg','llama-helper','meetily-server']:
        file=app/'Contents/MacOS'/executable
        require(architecture in run('lipo','-archs',str(file)).decode(),'Wrong architecture '+executable)
        build_info=run('xcrun','vtool','-arch',architecture,'-show-build',str(file)).decode()
        import re
        minimum=re.search(r'\bminos\s+([0-9.]+)',build_info)
        if minimum is None:
            # Older Intel sidecars use the pre-10.14 Mach-O load command.
            legacy=run('otool','-arch',architecture,'-l',str(file)).decode()
            minimum=re.search(r'cmd LC_VERSION_MIN_MACOSX\s+cmdsize \d+\s+version ([0-9.]+)',legacy)
        require(minimum is not None,'Missing Mach-O deployment target '+executable)
        parts=tuple(int(x) for x in minimum.group(1).split('.'))
        require((parts+(0,0))[:3] <= (14,2,0),'Binary requires newer macOS: '+executable)

    for rel in ['templates/standard_meeting.json','resources/diarization/segmentation-3.0-fp16.onnx','resources/diarization/wespeaker-resnet34-LM.onnx','resources/diarization/xvec_transform.npz','icon.icns','server-web/server.html']:
        require((app/'Contents/Resources'/rel).exists(),'Missing bundled resource '+rel)
    run('codesign','--verify','--deep','--strict',str(app))
    helper=app/'Contents/Resources/cohere-helper/cohere-helper'
    require(helper.is_file(), 'Missing Cohere helper')
    require(architecture in run('lipo','-archs',str(helper)).decode(), 'Wrong Cohere helper architecture')
    require(b'protocol 1' in run(str(helper),'--version'), 'Cohere helper smoke failed')
    smoke(app/'Contents/MacOS')
    installer=next((PROFILE/'bundle/dmg').glob('*.dmg'))
    run('hdiutil','verify',str(installer))
    arch='arm64' if TARGET.startswith('aarch64') else 'x64'
    output=DIST/f'Meetily-Ultra_{VERSION}_macos-{arch}.dmg'
    shutil.copy2(installer,output)
checksum=hashlib.sha256(output.read_bytes()).hexdigest()
output.with_name(output.name+'.sha256').write_text(f'{checksum}  {output.name}\n')
print(json.dumps({'asset':str(output),'sha256':checksum,'bytes':output.stat().st_size}))
