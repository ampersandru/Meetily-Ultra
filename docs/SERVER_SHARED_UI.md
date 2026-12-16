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
