# Third-party notices

Meetily Ultra retains the original Meetily and ActuallyFree copyright and MIT license notices in LICENSE.md. Components and downloaded models retain their own licenses; the application license does not relicense them.

- Original Meetily: https://github.com/Zackriya-Solutions/meetily
- ActuallyFree: https://github.com/TylerBuza/Meetily-ActuallyFree
- FFmpeg: https://ffmpeg.org/legal.html . Build-time sidecars come from https://github.com/Zackriya-Solutions/ffmpeg-binaries ; consult the binary's `ffmpeg -L` output for its applicable LGPL/GPL configuration and that repository for corresponding build/source information.
- ONNX Runtime: MIT, https://github.com/microsoft/onnxruntime . Runtime license text is included with the Windows package.
- DirectML: Microsoft license text is included with the Windows package.
- OpenSSL: Apache-2.0, https://github.com/openssl/openssl/blob/master/LICENSE.txt . macOS release packaging includes the license when libraries are bundled.
- llama.cpp: MIT, https://github.com/ggml-org/llama.cpp
- Whisper: MIT, https://github.com/ggml-org/whisper.cpp
- Silero VAD: MIT, https://github.com/snakers4/silero-vad
- Model-specific notices accompany bundled diarization resources and provider downloads. Existing upstream asset origins are retained; Ultra does not claim to own or relicense these models.

## Optional Cohere transcription

transcribe.cpp (MIT), including ggml and its upstream component notices, is built
as an isolated optional helper at fcdf11ce393741db1bf7a84c9d3b6d74c6684866.
Source: https://github.com/handy-computer/transcribe.cpp
The helper resource folder includes the upstream LICENSE and THIRD-PARTY-LICENSES.md.
Cohere Transcribe 2 and Nano weights are Apache-2.0, distributed separately as
handy-computer GGUF downloads. See docs/COHERE_TRANSCRIPTION.md for provenance.

## Optional OCR

OCR models by Robert Knight (robertknight/ocrs-models), downloaded unmodified under CC BY-SA 4.0 from the pinned baras-app/ocr-models mirror. Full license and attribution ship in frontend/src-tauri/resources/ocr and accompany downloaded models. The ocrs/RTen engine is MIT OR Apache-2.0. Frame deduplication design follows ampersandru/VectorDash (MIT).

## Document indexing

- pdf-extract 0.12.1: MIT as declared by its Cargo package; source revision
  47b792ba04c5f3b6e478072b2efb8e1a2a06ec7e at https://github.com/jrmuizel/pdf-extract.
- quick-xml 0.39.4: MIT, https://github.com/tafia/quick-xml. Its license text is
  bundled under resources/document-indexing.
- Document passage/location recipes are independently adapted from VectorDash's
  documented retrieval design; no VectorDash Python runtime is bundled.
