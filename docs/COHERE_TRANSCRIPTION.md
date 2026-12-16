# Cohere Transcribe 2 / Nano (experimental source integration)

## Scope and selection

`provider = cohere` accepts twelve pinned model IDs from
`frontend/src-tauri/src/cohere/models.json`: Nano (450M) and full (2B), each with
Q4_K_M, Q5_K_M, Q6_K, Q8_0, F16 and BF16. Q8_0 is the initial UI choice because
upstream recommends it for word timing. This does not change an existing live
or post-call default. Downloads alone never activate a model.

Transcription Settings uses a selectable Cohere engine card in both live and
post-call sections. Nano/full and quantization controls appear only when that
engine is selected; the exact family/quant is the saved selection. Optional model
downloads also exposes both families and quantizations, without activating them.
Selected models cannot be uninstalled until live/post-call selections change. Each section saves its own existing configuration.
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
segments (25-second target). Cohere batch VAD uses a 25-second cap rather
than inheriting the six-second live cap. Retranscription splits those windows at
existing same-meeting remote-speaker changes and retains anonymous labels as well
as names by temporal overlap. Microphone provenance remains `You`. These are
existing meeting assignments, never identity inferred from an ASR model number.
A transcript already overwritten with `Guest` requires a separate speaker pass;
ASR cannot recover lost labels by itself. Helper words have chunk-relative **milliseconds**;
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

## Runtime visibility and diagnostics

Local AI reads native saved live/effective post-call selections and compares the
exact model ID with the loaded engine. Cohere has an independent status snapshot,
so reading its status does not wait for inference. Its backend is unknown until a
helper response reports it; a CUDA-enabled Whisper build is not evidence of a
Cohere CUDA inference. Loading Cohere frees the other STT engines under the
existing lifecycle lease. Loading a different Cohere model during an active
recording is rejected, so imports cannot evict that call's STT engine. Session destruction clears loaded state and retains
last-inference information.

`data/cohere-inference.jsonl` records model ID, observed backend, audio duration,
elapsed time, timestamp and success only. It contains no speech/audio or raw
helper errors and resets after two MiB; file writes are best effort. Writes run off the capture/async worker.
Historical builds had no durable ordinary ASR log, so saved preferences alone
cannot establish which model produced an old transcript.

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
- The Windows CUDA native suite passed 428 tests (14 opt-in tests ignored).
  Native synthetic tests cover catalog identity/quant coverage and timestamp
  validation/offsets. Frontend tests cover quantized download/selection, missing
  runtime, native progress restoration, independent post-call dispatch, and
  missing-Cohere no-fallback behavior. All 49 isolated frontend files passed (48 in the full isolated runner, plus the two new Local AI tests in their own process).
- Other quantizations are cataloged, not accuracy-qualified locally. Physical
  live capture with Cohere, sustained concurrent diarization, Mac inference and
  installer upgrade qualification remain separate checks. CPU smoke totals are
  not GPU latency measurements. No installer has been installed or release
  published for this feature.

Model sources: https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf
and https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf.

December follow-up qualification: installed Q8 weights/helper matched the pinned
checksums. A private five-minute recording was read without changing its database;
native decode/VAD replay checked all 13 resulting windows against their exact positions in the 332-second PCM timeline. Direct GPU replays
of both models recovered a phrase absent from the saved export, but some repeated
song-title words remained inaccurate, particularly with Nano. This is diagnostic
coverage, not a WER result or a guarantee that Cohere outperforms Whisper. Private
fixtures/output are excluded from Git. Public synthetic regressions cover scoped
batch caps, cancellation, speaker-boundary splitting, and exact sample retention;
frontend tests cover engine-card selection, downloads and truthful runtime status.

## Word-timestamp display spacing

`VirtualizedTranscriptView.tsx` uses `lib/timed-transcript-text.ts` to match timed
words to canonical turn text. Display spans take their spacing and punctuation
from that text, so Cohere's bare word tokens render like Whisper's space-prefixed
tokens. Original word IDs/times remain the click/highlight targets. This also
works after turns merge and for scripts without spaces. If timing tokens cannot
cover the canonical text, the row falls back to ordinary text rather than losing
speech or inventing word times. No stored transcript or timing is rewritten, so
existing meetings benefit immediately without another ASR pass.

The Local AI acceleration panel has a dedicated Cohere row showing its observed
backend (for example NVIDIA CUDA / CUDA0), active or last used after unload;
unknown backends stay unknown. Frontend regressions cover spaces, punctuation,
contractions, repeated words, unspaced scripts, incomplete timing fallback and
acceleration state. All 50 isolated frontend files passed. A read-only check of
the reported meeting matched all 15 timed rows and all 14 adjacent merged pairs
exactly to saved text. Private fixture data remains outside Git.

## Optional report-derived experiments

See [COHERE_LABS.md](COHERE_LABS.md) for the six default-off Labs controls,
helper protocol extension, reversible speaker projection, test commands and
qualification limits. These source changes require rebuilding the helper. No
Windows installer is built or published as part of this follow-up.

Edited-segment forced alignment is an explicit meeting editor operation owned by
`meeting_tools.rs`; see [TRANSCRIPT_WORKSPACE.md](TRANSCRIPT_WORKSPACE.md) for its
35-second bound, source text/timestamp preservation, lifecycle/CAS guards and the
public-fixture RTX 5080 qualification. It does not enable any Labs toggle globally.

## Hosted audio.cpp STT

The headless server's audio.cpp adapter is documented in
[SERVER_SHARED_UI.md](SERVER_SHARED_UI.md). Browser WebM/Opus must be normalized to
WAV before sending it to a WAV-only audio.cpp build. The selected `audio_cpp`
protocol uses its details endpoint and sample-rate-based timestamps, retaining
source offsets and labeling missing timing explicitly. This path does not compile
or select the desktop Cohere helper. Verification used synthetic generated speech
against a real configured Nano endpoint, not private meeting recordings.

## Live recovery and bounded queue (December 2026)
The serial worker owns recovery through `cohere/live.rs`, independently of any
WebView promise. A helper failure triggers one exact-model reload and one retry
of the retained audio chunk. After another failure, native status remains paused
and LiveTranscriptionStatus offers Restart transcription without ending capture.
A restart processes the held chunk before later speech; there is no model fallback.
The nonblocking dispatcher holds at most 64 pending chunks. Overflow is reported
as recording-relative gaps, never as successfully transcribed speech. Recovery
from files requires audio saving to have been enabled. Up to 32
recent ranges are shown; a bounded metadata-only live-transcription-gaps.jsonl
records gaps. The existing inference audit now includes bounded error details.
Live tails under 100 ms return AudioTooShort before touching the helper (including
the observed 85 ms failure). Other failures still use normal recovery.
Stop closes input, releases a worker waiting for manual recovery, and cancels
a recovery reload/retry in flight. Unprocessed speech is reported for recovery
from saved audio. Ordinary startup/inference retain their 180/120-second timeouts; queued audio does not survive exit.
Regression coverage includes queue overflow/order, restart/stop signaling, one
reload/one retry orchestration, the short-tail guard and persistent recorder UI.
The optional actual-helper fault test needs a pinned model and explicit private
16 kHz speech WAV; it kills the process, reloads the same model and checks speech.

Qualification for this change: 527 native CUDA-harness tests passed, 17 optional
tests skipped; 84 frontend test files passed in isolation and TypeScript passed.
The optional actual-helper fault test ran separately on an RTX 5080 with pinned
Nano Q8_0 and a private approximately four-second 16 kHz speech fixture. It killed
the helper, observed the closed-pipe error, reloaded the same model with a new
process ID, rejected the 85 ms tail without unloading, and transcribed speech
successfully on CUDA0. This establishes helper/provider recovery, not a complete
installed-app live capture fault replay. No private fixture/profile was committed.
