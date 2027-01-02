# Optional TinyASR desktop/server transcription

The shared speech/tinyasr crate pins dkaraush/tinyasr to
82df8aaa266baacd80f54f80459028dd24e55b31. It uses the same verified
TelegramMessenger/TinyASR pack as Android (revision
688bb321efd4609a4ff1378647faba0a6ce4e48e). The initial pack supports en/ru/uk,
not automatic language detection. Compressed archives have fixed SHA-256 hashes
and bounded download/decompression sizes. Model files stay outside source control.

This is CPU inference; no CUDA, ONNX Runtime library or external process is
required. Two worker threads are selected. Native models are held by the
recording/batch provider and released after it drops; there is no permanently
resident TinyASR global model cache. Downloads do not change live/post defaults.
Desktop download ownership is detached from WebView lifetime and serialized.

Desktop Transcription Settings exposes separate optional TinyASR cards for live
and post-call, through tinyasr_ready/tinyasr_download and the existing saved
provider/model contract. Live inference uses the existing bounded transcription
worker. Post-call retranscription and file/YouTube imports explicitly dispatch
TinyASR, preserving chunk-relative word timing and adding recording offsets once.
Missing/unsupported models or languages fail explicitly and never select Whisper.

The server AI model editor offers Built-in TinyASR (server CPU) for STT only.
The first selected queued job downloads the optional pack. The durable job owns
preparation and inference; the server inference permit limits concurrency.
Live STT uses the same provider. The provider URL/key are not used for inference.
Options allow only a supported language. Server source audio is normalized to
16kHz mono PCM16 before decoding, with a conservative 512 MB normalized-audio cap;
a capped normalization fails rather than reporting a truncated meeting as complete.
The normal transcript/speaker/annotation projection and revision checks are reused.
Model memory is released after processing. Idle-runtime subprocess controls do
not apply to this scoped CPU provider.

Docker includes the shared crate and license in its build context. Desktop and
container payloads retain Apache-2.0 attribution. Source/lockfile changes require
a new desktop build and server image; Android's TinyASR model already exists.

Qualification: shared Rust unit tests, server provider contract tests, isolated
frontend download/discovery tests and desktop/server compile checks. A synthetic
16kHz English WAV was decoded with the actual shared engine and verified pack.
Windows was checked with Rust 1.98.1; Linux/macOS packaging and sustained desktop
capture remain acceptance work. No private recording/model binary is committed.

## Record-start readiness and consistent selection cards

The record-start hook explicitly invokes tinyasr_prepare_model for TinyASR.
Previously its non-Parakeet branch incorrectly tested Whisper readiness and
blocked recording when Whisper was absent. The new command validates the selected
TinyASR model and language on a blocking worker, without substituting another
engine. Capture's independent VAD runtime requirement still applies.

TranscriptionCardHeader owns the common icon/title, capability badges,
description and selection state for Parakeet, Whisper, TinyASR and Cohere in
both live and post-call settings. Engine-specific controls appear within that
card. TinyASR download remains separate from activation.

Qualification: five isolated recording-start tests (including TinyASR with no
Whisper and explicit preparation failure), two TinyASR model-card tests, four
Cohere card tests and three download/settings tests passed. Windows native
compile checking and the Next production build passed. Sustained TinyASR capture
on the rebuilt installed application remains a manual acceptance check.
