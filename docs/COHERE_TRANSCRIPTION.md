# Cohere Transcribe 2 / Nano (experimental source integration)

## Scope and selection

`provider = cohere` accepts twelve pinned model IDs from
`frontend/src-tauri/src/cohere/models.json`: Nano (450M) and full (2B), each with
Q4_K_M, Q5_K_M, Q6_K, Q8_0, F16 and BF16. Q8_0 is the initial UI choice because
upstream recommends it for word timing. This does not change an existing live
or post-call default. Downloads alone never activate a model.

Transcription Settings shows the two families and quantization selectors in both
live and post-call sections. Each section saves its own existing configuration.
Shared discovery in `useTranscriptionModels.ts` exposes installed Cohere models
in the retranscription and audio/YouTube import selectors. Imports without an
explicit model override resolve the saved Cohere choice. A missing chosen
quantization requires an explicit selection instead of defaulting to another model. Automatic post-call
processing resolves the exact saved Cohere model and fails if it is missing;
it does not substitute another model or engine.

## Runtime and data flow

The optional C++ `frontend/cohere-helper` executable embeds transcribe.cpp at
`fcdf11ce393741db1bf7a84c9d3b6d74c6684866` (0.6.0), including its bundled ggml.
An earlier model-card reference to `4a4e08f9` predates `cohere_v2` support and was
rejected by an actual model load; do not use that revision. A separate process
avoids linking its ggml symbols into Whisper/llama's process. No Python inference,
network transcription service, or user-installed runtime is required.

`cohere/mod.rs` owns the process. Startup verifies model SHA-256 off the async
worker, then waits at most 180 seconds for the protocol-1 ready response.
One async mutex serializes model access; at most four request permits exist.
Requests contain an ASCII language/timing/sample-count header followed by
little-endian float32 **16 kHz mono**, at most 30 seconds. Responses are one JSON
line, capped at 2 MiB. Inference times out after 120 seconds. Errors/timeouts or
cancelled futures drop/kill that process so a partially written request cannot
be reused. Model state is reused across requests and released by existing idle,
manual, batch, and recording-stop cleanup. The capture callback never runs ASR.

Live `TranscriptionEngine::Provider` consumes the existing independently sourced
VAD chunks. The Record button preflights Cohere explicitly rather than entering
the legacy non-Parakeet Whisper path. Native startup rejects unsupported language
hints before capture; language selectors offer the fourteen languages and auto.
Post-call and import use the same provider for existing silence-split
segments (25-second target). Helper words have chunk-relative **milliseconds**;
the live/batch adapter adds recording-relative start seconds converted to ms
exactly once. Invalid word intervals fail instead of silently fabricating times.
ASR never changes source/speaker identity; diarization and voice profiles retain
their existing ownership. A model channel is not a person's identity.

The helper uses verbatim output. Ultra's Clean Transcript remains a reversible
display projection. Cohere has no vocabulary prompting; settings explain this,
and the meeting retranscription vocabulary editor is disabled for Cohere.
Unsupported language hints fail explicitly (14 supported languages plus auto).

Live output is completed speech chunks, not native streaming. Parakeet remains
the only engine with provisional near-live snapshots; Cohere does not promise
that caption cadence. Existing short-chunk settings still apply to Cohere final
turns. Neither Cohere model performs speaker diarization or speech translation.

## Downloads and lifecycle

Catalog URLs pin Hugging Face revisions, byte counts and SHA-256 for the supplied
handy-computer GGUF builds. Native downloads use one mutex, a separate partial
file, incremental hashing, and a 60-second network inactivity timeout. Only a
verified complete file is renamed into `models/cohere/`. Failure removes the
partial and leaves the selected defaults alone. Native status/events survive
Settings navigation; the component subscribes before reading the status snapshot.
The app must remain open. No weights, recordings or diagnostic output are tracked.

## Build and packaging

Run `python frontend/scripts/build-cohere-helper.py` in the platform C++ build
environment before a native Tauri build. Add `--cuda` for NVIDIA builds or
`--target aarch64-apple-darwin` / `--target x86_64-apple-darwin` for Mac packaging.
The script pins upstream source, uses portable CPU flags, embeds Metal shaders,
and stages the helper plus MIT/third-party notices into the Tauri resource folder.
`--source` accepts a local checkout only if its HEAD equals the pinned revision.

Ultra release scripts call this automatically. Windows CUDA packaging adds the
app's own `runtime-deps` directory to the child's DLL search path; its build
defaults to SM75/80/86/89/120. Mac dependency closure and ad-hoc signing include
the nested helper. The Ultra release verifier checks its identity and launch,
and its architecture on macOS. The historical ActuallyFree universal packager
is not the Ultra release entry point; see `ULTRA_RELEASE.md`.

Tauri's Windows/macOS configurations replace the base `bundle.resources` array.
Both platform overrides must explicitly include `cohere-helper/*`; the packaging
regression test checks all three lists. A Windows installer extraction caught
this omission before delivery. The corrected 5080 test package reuses the
SHA-256-verified SM120 helper and uses zlib for faster local test packaging.

## Qualification and remaining limits

- Windows CPU helper built against the pinned 0.6.0 source and loaded both Q8
  checkpoints after their pinned checksums were verified.
- Both Q8 models also passed the same persistent-process smoke on Windows
  CUDA 13.3 with an RTX 5080 (local SM120 build). Each response reported `CUDA0`;
  this confirms the model used CUDA rather than a CPU fallback. Other GPU
  architectures and macOS inference remain unqualified.
- Both models transcribed upstream's public `samples/jfk.wav` (11 seconds),
  with and without word timing, twice through one persistent process. The smoke
  checked nonempty expected speech and in-range word intervals; this is not WER,
  caption-latency, memory, or noisy/overlapping meeting qualification.
- Reproduce opt-in model inference with `frontend/scripts/test-cohere-helper.py`
  using `--helper`, `--model`, `--wav`, optional `--expect`, and `--backend cpu|cuda`. Use nonprivate
  16 kHz mono PCM16 audio up to 30 seconds. No audio fixture runs by default.
- The Windows native suite passed 426 tests (13 opt-in tests ignored).
  Native synthetic tests cover catalog identity/quant coverage and timestamp
  validation/offsets. Frontend tests cover quantized download/selection, missing
  runtime, native progress restoration, independent post-call dispatch, and
  missing-Cohere no-fallback behavior. All 47 isolated frontend files passed.
- Other quantizations are cataloged, not accuracy-qualified locally. Physical
  live capture with Cohere, sustained concurrent diarization, Mac inference and
  installer upgrade qualification remain separate checks. CPU smoke totals are
  not GPU latency measurements. No installer has been installed or release
  published for this feature.

Model sources: https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf
and https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf.
