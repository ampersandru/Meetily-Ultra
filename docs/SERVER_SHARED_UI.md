# Shared desktop/server workspace and audio.cpp compatibility

This note owns the correction to the original separate server workspace. The
browser and connected desktop now reuse the existing Sidebar, meetings library,
GroupDetailView/GroupsList, meeting detail page, notes editor and AttachmentsPanel.
`/server` only signs in; a successful connection activates the server library and
navigates to `/meetings`. There is no iframe or hosted-web-page window in the native
client. Native clients keep DesktopRootLayout and its original tray, capture,
meeting-detection and post-call owners.

## Transport and library ownership

`lib/desktop-api.ts` preserves the desktop command interface while routing supported
content commands through `server-api.ts`. `library-session.ts` owns the selected
library and public account metadata; native bearer credentials remain exclusively
in the native client. All frontend view imports use the transport facade. Native
capture/storage/post-call services retain direct IPC ownership where necessary.

Server content operations never fall through to the local database on an error or
unsupported command. Native capture explicitly pins temporary local meeting IDs to
the active account so local post-call work can finish before the immutable upload.
The sidebar continues showing only the selected server library; it does not mix
those temporary local recordings into remote records. After a verified upload the
meeting page follows the resulting server ID. Switching libraries remounts the
workspace to discard the previous library's records.

Browser sessions restore cookie authentication before mounting workspace providers.
All requests include the expected user identity. The browser-only recording owner
stays mounted across navigation; it publishes recording/pause/duration state to the
same RecordingStateContext used by the sidebar. Leaving the whole workspace stops
its tracks. Browser event adapters avoid native IPC event subscriptions. Local
mode continues to invoke the original native API.

The server API supports group metadata (color, kind, description, schedule and
layout), group editing/deletion, private attachment metadata, and an owner-filtered
action-item projection. Group metadata is stored in an additive table, avoiding
resetting existing databases. Groups containing files reject deletion to retain
file ownership. Meeting notes, summaries and action edits use meeting revisions; a bounded, account-scoped
fingerprint also rejects overwriting notes changed since the editor loaded them;
source text, microphone provenance, timestamps and raw imported content remain
available. Summary strings may contain legacy JSON and are parsed for the shared
editor. Native word-timing JSON is decoded for display without changing stored data.

The server serves every exported desktop route directly (including `/`, `/meetings`,
`/meeting-details`, `/groups`, `/settings` and server tools), so refresh/deep links
resolve the same static pages as client navigation. Windows-specific resources
include the server web export, which the platform override previously masked.

## Browser recording and STT

The HTTP 400 was reproduced against the user's audio.cpp endpoint using a generated
one-second tone: WebM returned `only WAV audio uploads are currently supported for
transcription`; the same generated audio as WAV returned HTTP 200. The failing
recording was not corrupt: playback can decode formats an STT endpoint rejects.

`server/src/audio.rs` owns job-scoped FFmpeg conversion of compressed uploads to
mono 16 kHz PCM16 WAV. Originals are retained. Conversion is bounded to five minutes
and 512 MiB normalized output, child processes are killed/reaped on timeout, and
temporary WAVs are removed after the request. Existing RIFF/WAVE captures bypass
decoding. The Docker image includes FFmpeg. Packaged desktop hosting resolves the
bundled sibling `ffmpeg.exe`; operators can set `MEETILY_FFMPEG_BIN` explicitly.
A missing decoder or decoding failure is an explicit job failure, never an engine
substitution or successful empty transcript.

The explicit `audio_cpp` STT protocol calls `/v1/audio/transcriptions/details` with
`options={"return_timestamps":true}` for batch requests. OpenAI-compatible behavior
remains supported; normalizing browser media also fixes WAV-only providers still
configured in that mode. Select audio.cpp in Server AI models to request its richer
response. Keep the configured base URL ending in `/v1` and use the registered model
ID, e.g. `cohere_transcribe_nano`, rather than a provider marketing name.

Sample-based offsets from audio.cpp require an explicit positive sample rate;
segments convert to seconds and word timings to the desktop's milliseconds, with
the source track offset applied. Missing timings are labeled unavailable rather
than invented. Raw provider spans are retained. No speaker identity is inferred
from a model's channel number.

An optional AudioWorklet live preview sends bounded eight-second mono PCM WAV
requests. Only one request is in flight; busy/slow requests do not queue unlimited
capture data or block recording. Preview text is separate from the authoritative
post-call transcript. The UI explicitly says whether live preview is enabled or
transcription will begin after stopping. Server job completion refreshes the
transcript/summary in place without remounting an unsaved notes editor.

## Verification and practical limits

Coverage includes the existing isolated frontend suite plus transport tests for
server sidebar/group records, source text/word timing preservation, revision-safe
notes, failure-without-local-fallback, Local switching and temporary capture ID
isolation across accounts. Server contract tests cover sample/second/millisecond
conversions and rejection of missing rates. An explicitly run FFmpeg test uses a
generated WebM tone and proves conversion plus temporary-file cleanup.

A locally running server processed generated speech encoded as WebM through the
user's actual audio.cpp/Cohere Nano endpoint and stored the returned transcript.
No private recording was uploaded or committed. Browser smoke testing checks the
shared sidebar, library, group view, notes and meeting playback using synthetic
records. This establishes endpoint compatibility; it does not qualify capture on
every browser, native installed-client behavior or GPU performance.

The shared UI is no longer a separate approximation. Backend feature parity is
still incomplete: contacts, semantic Ask AI/search, translations, server-side
annotation editing, screenshots/video analysis, attachment indexing/deletion and
custom summary templates need additional server APIs. Unsupported mutations report
an error instead of writing to the local library. Server action lists are capped
at 1,000 rows. Account credentials remain memory-only in native clients.

Deploying requires rebuilding the server image and desktop client from the new
commit. Updating only the server cannot replace an already installed client's
bundled frontend. No application version bump or release publication is implied.

Local verification for this correction: 85/85 isolated frontend files passed,
including six API-transport tests and one AudioWorklet pause/bounds test. The
server suite passed 15 default tests; its synthetic child-process fixture is
ignored directly and exercised by its parent, and the FFmpeg/WebM fixture passed
in a separate explicit invocation. The production Next export and TypeScript
check passed. Browser smoke confirmed a server meeting in the real sidebar,
transcript/notes/playback controls, direct-page refresh and the complete shared
group layout. Actual microphone permission/capture was not re-recorded during
this verification; live preview is covered by the real HTTP WAV contract and
worklet fixture, not an installed-device latency benchmark.

## Connected settings and processing follow-up

PR #6 is merged, retaining both the transport facade and its native live-recovery,
confirmed-voice-learning and display-row bookmark/highlight fixes. Browser transcript
views consume those same display components. Native live recovery remains native.

Helper settings keep Cohere live/post-call configuration and global vocabulary on
the capture device through an explicit IPC allowlist. Labs is available to helpers;
local Cohere alignment, batching and VAD experiments apply to local processing.
Server AI models expose validated audio.cpp timestamp, chunking, 1–35-second context
and transcript-mode options. Jobs snapshot these options with the selected provider.
Unsupported native experiments are not claimed as compatible endpoint capabilities.
Browser settings reuse Midnight/Vanilla/Charcoal and add browser-only transcript
scrubbing, word-highlighting and clean-display preferences.

Server summaries skip local Ollama/CLI/built-in availability checks. A pending local
capture ID explicitly rejects server summary/indexing until its verified transfer
produces a server ID; the server placeholder can never be passed to a local LLM.
Meeting index actions enqueue the server embedding job with the current revision.
Index details and running-job indicators use server content/jobs, and helper Search
shows server index coverage rather than editable local embedding settings. An
authenticated `/api/v1/model-settings` exposes task/model/protocol to members;
provider addresses, API keys and admin configuration remain private. This phase
does not implement server semantic retrieval, attachment vectorization or backfill.

Native audio transports return raw cached paths to the shared player/waveform hook;
URL conversion occurs only at the media element. Only the primary audio and optional
video are downloaded. Asset protocol authorization grants the exact cached file.
Unknown/infinite container duration falls back to saved meeting duration. On native
media decode failure, one retry asks the native owner for a PCM16 stereo/48 kHz
cache copy. FFmpeg is serialized, limited to 120 seconds and 1 GiB, killed/reaped
on timeout, and publishes by rename only after success. Originals are retained;
failure stays visible and never starts transcription. Browser playback keeps its
authenticated same-origin content URL.

Opt-in verified-transfer cleanup is described in MEETING_FILE_DELETION.md. The
installed Test app and deployed server require rebuilt binaries/images for these
changes; source checks do not establish installed-client or macOS/Linux qualification.

Follow-up qualification on Windows: 89 isolated frontend test files plus the new
shared-theme test passed separately (90 files total); the final production static
export passed. The merged native suite passed 530 tests with 18 opt-in fixtures
ignored by default. Default server tests passed (16 total), including provider
metadata permissions, bounded options and upload-payload release. These use
synthetic data. Real model inference, installed-client playback/capture and macOS/
Linux runtime qualification have not been rerun for this phase.

The next parity slice is documented in [SERVER_WORKSPACE_PARITY.md](SERVER_WORKSPACE_PARITY.md).
It supersedes the memory-only login and missing contact/keyword/annotation/template
statements above, while keeping the remaining semantic/voice/runtime limits explicit.
