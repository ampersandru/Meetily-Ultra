# Cohere report-derived Labs experiments

## Scope and defaults

All six switches are **off by default**. `CohereLabsSettings.tsx` is mounted in
Labs and reads the native settings; it does not activate another ASR provider.
`cohere/labs.rs` owns `data/cohere-labs.json`, validates catalog IDs, serializes
updates and persists a temporary file/rename before changing in-memory state.
ASR jobs snapshot the settings at start, so navigation or a switch during a job
cannot remove its required native side effects. UI events refresh the local view;
there is no WebView-owned processing promise or localStorage source of truth.

| Native field | Behavior when enabled | Scope / remaining limits |
| --- | --- | --- |
| `wordSpeakerTurns` | Capture Cohere post-call word times and generate a reversible word/speaker display after Speakers runs | Original-language post-call view only. Bilingual/translated views retain canonical rows. Single confirmed names and microphone-labelled rows are protected. |
| `shortContext` | Join adjacent windows when either is under four seconds, with up to one second between them | Post-call/import Cohere only, within one source track and window cap. PCM is sliced from the original source including its gap. Existing speaker boundaries can keep some windows short; live audio is unchanged. |
| `postWordTimings` | Capture Cohere post-call/import timing even with highlighting off | Does not turn on the separate word-highlight/click-to-seek display preference. |
| `longContext` | Raise the post-call/import speech-window cap from 25 to 35 seconds | Cohere only. Existing VAD/quiet-point splitting remains; this is not a claim of exact reference-chunker equivalence or improved WER. More memory and longer cancellation latency are possible. |
| `smallBatches` | Submit up to two independent windows to one helper request | Cohere post-call/import only. Decoder batching; the pinned runtime still encodes per utterance. Output order and source offsets remain per window. At most two pending results, no unbounded prefetch. |
| `alignWhisper` | After Whisper decoding completes, time its exact text using a selected downloaded Cohere model | Post-call/import Whisper only, in Cohere's 14 supported languages. No text replacement or ASR decoder pass in the aligner. Incomplete alignment reports an error before transcript replacement. |

`alignmentModel` is an explicit pinned catalog ID (initially Nano Q8_0); model
selection/download remains separate. Missing model/runtime or unsupported language
fails explicitly. No model, engine or lower-quality alignment fallback occurs.
A smaller quant may change word timings; Q8 or higher remains recommended.

## Processing owners and units

`audio/retranscription.rs` and `audio/import.rs` own batch processing and retain
the existing STT lifecycle lease. They snapshot settings, run source-specific VAD,
optionally merge short windows using original **16 kHz mono PCM**, and build
bounded processable windows. The two-window result cache is indexed by original
window index: mic/system data and their speaker hints never merge. Each result's
chunk-relative **milliseconds** are offset to recording-relative milliseconds
exactly once. Existing cancellation checks run between windows; a helper request
still has a 120-second deadline, so long CPU windows/batches may time out.

For Whisper alignment, Whisper completes all decoding first. Only then does
Cohere load under the same lease and release Whisper memory. Progress reports the
alignment pass. The original PCM for each matching source/window is supplied with
the exact Whisper text. Alignment does not call the ASR decoder. Native code
requires the returned text to be byte-identical and all lexical words to have
valid timing coverage. Failure or cancellation occurs before the DB transcript
replacement transaction; an old meeting's canonical transcript is retained.

`cohere/mod.rs` owns the persistent helper, four bounded request permits, session
serialization and cancellation-safe child ownership. It retains the existing
kill-on-drop behavior across all I/O awaits. Batch success requires one result
per input; any error invalidates the request, not a silent partial success.

## Helper extension and packaging

The helper keeps legacy protocol-1 single-window requests and advertises
`{"ready":1,"experiments":1}`. New native code still accepts an older helper for
ordinary <=30-second single-window ASR. Alignment, multi-window batches and audio
above 30 seconds require `experiments=1`; otherwise they report a rebuild error.

Experimental request frames (ASCII header followed by exact binary payload):

- `batch language words n`, then `n` count-header/PCM records; `n` is one or two.
- `align language sampleCount utf8Bytes`, then exactly that many UTF-8 bytes and
  little-endian float32 PCM samples. Text is bounded to 64 KiB; PCM to 35 seconds.

The helper explicitly requests verbatim ASR. Batch replies carry an ordered
`results` array, each with its observed backend and chunk-relative word times.

`frontend/cohere-helper/CMakeLists.txt` generates a copy of the pinned
transcribe.cpp Cohere family translation unit and appends
`alignment-extension.cpp.inc`. The original checkout stays clean and the public
upstream ABI is unchanged. The helper-only entry point reuses `encode_piece`,
`align_piece` (CTC plus 10 ms boundary head) and result assembly without decoding.
The exact source pin owns this internal interface: a runtime upgrade requires
requalification. Existing public release scripts rebuild this helper; do not reuse
an old helper based solely on its filename. No Python inference runtime is added
to the shipped app.

## Reversible speaker display

After a successful selected-engine Speakers pass, `cohere/speaker_turns.rs`
projects recorded word intervals against the real diarization activity timeline.
It retains genuinely overlapping labels; it never infers microphone identity
from a model's speaker index. Single named rows and all `You`-labelled rows remain
canonical. A named combination can split only into names already on that row.
Missing timing/activity coverage falls back to the original row.

Projection files live at `data/word-speaker-turns/<SHA256(meetingId)>.json` and are
bounded to 32 MiB. They are derived private app data, never repository fixtures.
Each source-row fingerprint includes its exact text, label and serialized word
times. `get_word_speaker_turns` reads at most 500 requested IDs, verifies current
DB fingerprints and returns only valid projections. Renaming, text edits, changed
words, retranscription or deleted rows invalidate old projections. Retranscription
and both meeting-deletion modes clean the cache after a successful DB commit;
cleanup failures are warned, never cause an unsafe DB rollback claim.

`lib/word-speaker-turns.ts` checks exact text and semantic word-ID/time coverage
again, then applies display-only runs. Original source IDs survive speaker, image
and line-length projections for search/navigation. Split rows' inline naming,
merging and AI-name-save actions are disabled because they would edit the original
persisted row. Disable the view to edit those source rows. Translations use
original rows to avoid duplicating translated text. Disabling the switch restores
the canonical display; exports and voice-profile training still use canonical
rows, not these display-only runs. No new speaker identity is learned by this view.

## Verification and remaining limits

This follow-up passed 435 Windows CPU native tests (14 opt-in tests ignored),
all 52 isolated frontend files, TypeScript checking and the production frontend
build. Real-model helper gates below were run explicitly, not counted as ordinary
unit tests.

- Native regressions cover default-off configuration, source-contiguous short
  windows (including gaps), bounded window caps, complete alignment coverage,
  exact text/word-time retention, actual overlapping labels, microphone protection,
  stale-cache rejection, disabled lookup and meeting isolation with SQLite.
- Frontend regressions cover all six controls, native persistence across remount,
  failed-save state, alignment model choice, independent highlighting preference,
  source identity, exact display text/times and safe fallback.
- Build the helper using `python frontend/scripts/build-cohere-helper.py` with
  the normal platform build environment; this alone does not build an installer.
- Opt-in real-model tests:
  `python frontend/scripts/test-cohere-experiments.py --helper <helper> --model <gguf> --wav <public-16k-mono-pcm16.wav> --backend cpu`.
  Use 10–11.6 seconds of nonprivate speech; the test creates a 30–35-second input
  by repetition. Nano Q8 and full Q8 both passed on Windows CPU using the public
  11-second JFK fixture: exact supplied-text preservation, word times in range,
  batch-of-two results, longer context and subsequent persistent-protocol reuse.
- These tests establish operation/coverage, not WER improvement, exact acoustic
  boundary accuracy or speed-up. New experiments have not been qualified on CUDA,
  macOS, physical live capture, multi-hour meetings or simultaneous import/live
  workloads. The existing recording model-replacement guard remains in force.
- No Windows installer was built, no local application installed, and no release
  published for this follow-up. Future CUDA packaging must rebuild and qualify
  the experimental helper; the previous SM120 helper predates these interfaces.

Research basis: [Cohere report sections 2.2, 2.4, Appendices B/C.1](https://github.com/Cohere-Labs/cohere-transcribe-2.0-tech-report/blob/main/cohere_transcribe_2_0_report.pdf).
Cohere's vLLM packed-frame, FP8 and CUDA-graph results are not assumed for this
GGUF runtime and are not exposed as pretend optimization switches.

## Preserve speaker boundaries with word-aware display
Remote retranscription always cuts at existing speaker changes, including with
wordSpeakerTurns and longContext enabled. Short-context merging occurs before
these cuts. Word projection protects explicitly confirmed intervals and the
microphone, instead of protecting every automatic single-name guess. New tracked
automatic-name rows can split using word times and selected-engine regions;
legacy named rows retain their earlier protection. Projection keeps canonical
text/timestamps unchanged. A regression checks cuts and sample conservation in
a 35-second source window. Previously overwritten boundaries cannot be restored
from an empty cache; source-audio re-diarization and review may still be needed.
