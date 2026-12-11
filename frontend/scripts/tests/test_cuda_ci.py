import hashlib
import importlib.util
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

SCRIPTS = Path(__file__).resolve().parents[1]
def module(name, filename):
    spec = importlib.util.spec_from_file_location(name, SCRIPTS / filename)
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result

bootstrap = module('cuda_bootstrap', 'bootstrap-cuda-windows.py')
architectures = module('cuda_architectures', 'verify-cuda-architectures.py')
publication = module('cuda_publication', 'attach-cuda-release.py')

class CudaCiTests(unittest.TestCase):
    def test_locked_windows_components_cover_split_cuda13_toolchain(self):
        lock = json.loads(bootstrap.LOCK.read_text())
        self.assertEqual(lock['version'], '13.0.2')
        self.assertIn('include/nvml.h', bootstrap.REQUIRED)
        self.assertIn('#include <nvml.h>', (SCRIPTS/'cuda-toolchain-smoke.cu').read_text())
        self.assertEqual(set(lock['components']), {'cuda_nvcc','cuda_crt','cuda_cccl','cuda_cudart','cuda_cuobjdump','libcublas','libnvvm','libnvptxcompiler','cuda_nvml_dev'})
        for item in lock['components'].values():
            self.assertRegex(item['sha256'], r'^[0-9a-f]{64}$')
            self.assertIn('/windows-x86_64/', item['relative_path'])
            self.assertNotIn('..', item['relative_path'])

    def test_component_extraction_merges_only_under_owned_sdk(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            archive = root / 'component.zip'
            with zipfile.ZipFile(archive, 'w') as output:
                output.writestr('nvidia-component/include/cuda_runtime.h', 'header')
            bootstrap.extract_component(archive, root / 'sdk')
            self.assertEqual((root/'sdk/include/cuda_runtime.h').read_text(), 'header')
            with zipfile.ZipFile(archive, 'w') as output:
                output.writestr('nvidia-component/../../outside', 'bad')
            with self.assertRaisesRegex(RuntimeError, 'Unsafe'):
                bootstrap.extract_component(archive, root / 'sdk')
            self.assertFalse((root/'outside').exists())

    def test_archive_hash_mismatch_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            file = Path(temp)/'archive.zip'
            file.write_bytes(b'corrupt download')
            with self.assertRaisesRegex(RuntimeError, 'SHA256 mismatch'):
                bootstrap.verify_archive(file, '0'*64)
            bootstrap.verify_archive(file, hashlib.sha256(file.read_bytes()).hexdigest())

    def test_sm120_only_artifacts_cannot_pass_general_cuda_gate(self):
        result = type('Result', (), {'stdout':'ELF file 1: kernel_sm_120.cubin','stderr':''})()
        with patch.object(architectures.subprocess, 'run', return_value=result):
            with self.assertRaisesRegex(RuntimeError, 'missing CUDA SM'):
                architectures.inspect(Path('helper.exe'), Path('cuobjdump.exe'))

    def test_all_supported_sass_targets_and_architecture_suffixes(self):
        text = '\n'.join(f'ELF file {i}: kernel_sm_{value}.cubin' for i,value in enumerate(['75','80','86','89','120a']))
        result = type('Result', (), {'stdout':text,'stderr':''})()
        with patch.object(architectures.subprocess, 'run', return_value=result):
            self.assertEqual(architectures.inspect(Path('helper.exe'), Path('cuobjdump.exe')), ['75','80','86','89','120'])

    def test_publication_rejects_incomplete_engine_report(self):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            (folder/'cuda-architectures.json').write_text(json.dumps({'required':['120'],'binaries':{'Cohere':['120']}}))
            with patch.object(publication, 'gh', return_value=json.dumps({'assets':[]})) as client:
                with self.assertRaisesRegex(RuntimeError, 'Incomplete CUDA'):
                    publication.attach('owner/repo','v0.4.0',folder)
                self.assertFalse(any('upload' in call.args for call in client.call_args_list))

    def test_publication_checks_installer_before_any_upload(self):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            required = ['75','80','86','89','120']
            (folder/'cuda-architectures.json').write_text(json.dumps({'required':required,'binaries':{name:required for name in ['Whisper/application','AI/embeddings','Cohere']}}))
            filename = 'Meetily-Ultra_0.4.0_windows-x64-cuda-setup.exe'
            (folder/filename).write_bytes(b'installer')
            (folder/(filename+'.sha256')).write_text('0'*64+'  '+filename)
            with patch.object(publication, 'gh', return_value=json.dumps({'assets':[]})) as client:
                with self.assertRaisesRegex(RuntimeError, 'checksum mismatch'):
                    publication.attach('owner/repo','v0.4.0',folder)
                self.assertEqual(client.call_count,1)

if __name__ == '__main__':
    unittest.main()
