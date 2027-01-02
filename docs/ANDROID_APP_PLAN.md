# Android app research and implementation plan

Status — researched design with an initial native alpha now implemented.
[android/README.md](../android/README.md) records exactly what the first APK includes.
Cohere, Parakeet and Nemotron adapters are implemented; physical-phone qualification and remaining parity are tracked in the Android README.
Source links below are the verification baseline.
Pin source commits, artifacts and licenses when implementation starts.

## Product scope and the capture constraint

Build Meetily Ultra Android as an offline-capable recorder and authenticated
Meetily Server client. Provide local and server libraries with an explicit
selector. The server owns saved remote meetings and shared preferences. The
phone owns recording, local models, device preferences and unsynced work.

Capture must distinguish these cases.

| Source | Proposed support |
| --- | --- |
| Phone microphone, in-person meeting | Primary supported mode |
| USB/external microphone | Supported when Android exposes the route, tested per device |
| Another app's permitted media playback | Conditional support through AudioPlaybackCapture |
| Mic plus permitted playback | Conditional dual-track mode, tested for routing and echo |
| Cellular or another app's VoIP meeting | No general ordinary-app capture guarantee |
| Meeting audio exported/shared by another app | Supported file import |
| Future meeting integration providing audio | Separate partner/API integration |

Android playback capture requires Android 10+, RECORD_AUDIO, MediaProjection
consent, a compatible source usage and capture policy, and the same user profile.
Eligible usages are MEDIA, GAME and UNKNOWN. Voice-call playback commonly falls
outside this set. A screen-sharing grant cannot override the source policy.
Ordinary applications also compete for microphone access during calls. Detect
silencing and route changes instead of presenting a silent recording as healthy.
These constraints apply to a sideloaded APK as well as a store app.
[Android playback capture](https://developer.android.com/media/platform/av-capture),
[sharing audio input](https://developer.android.com/media/platform/sharing-audio-input).

Test Teams, Zoom, Google Meet, browser meetings and cellular calls separately on
each target phone. A supported media player proves only that capture path.
Speakerphone pickup may be offered as an explicitly limited acoustic recording
when the microphone remains accessible. Import and server-side meeting
integrations provide the dependable alternative for blocked sources.

## Model feasibility and selection

| Engine | Research finding | Integration decision |
| --- | --- | --- |
| TinyASR | Rust library with C API and explicit Android/JNI instructions | First local live and post-call engine |
| Parakeet | sherpa-onnx publishes Android examples using TDT v2 with simulated streaming | Optional larger engine, qualify v3 independently |
| Cohere Transcribe 2 Nano | 450M multilingual encoder-decoder with alignment support in original model | Optional local post-call engine, then qualify chunked live |
| Cohere Transcribe 2 full | Larger member of the family | Optional advanced device experiment after Nano |
| Nemotron 3 Diarization | 100M streaming/offline model tracking up to eight speakers | Local post-call first, live behind measured capability gate |

TinyASR reports approximately 30–38 MiB compressed language packs, roughly
120 MiB loaded memory and streaming plus a second pass. These are upstream
figures, not Meetily phone measurements. Build its C API for arm64 Android and
use a narrow JNI wrapper. Respect the manifest's model-version compatibility,
download the language pack and VAD, and load optional language detection only
when needed. [TinyASR repository](https://github.com/dkaraush/tinyasr),
[integration contract](https://raw.githubusercontent.com/dkaraush/tinyasr/main/INTEGRATION.md).

Use sherpa-onnx as the initial Parakeet mobile reference. Its Android v2 example
combines VAD with an offline recognizer. That is chunked live transcription,
not evidence of native streaming Parakeet v3. NVIDIA's v3 is a 600M model with
25 European languages and timestamps. Pin v2 and v3 separately and test each
export, tokenizer and timestamp mapping.
[sherpa-onnx Android example](https://k2-fsa.github.io/sherpa/onnx/android/apk-simulate-streaming-asr.html),
[NVIDIA Parakeet v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3).

For Cohere Nano, compare a JNI build of the desktop's existing C++ engine with
a mobile runtime export. Reuse preprocessing and timing tests, not the desktop
helper executable. The original model has 14 languages, clean/verbatim modes
and word alignment. Exported variants have different capabilities. The
ggml-org conversion explicitly omits word alignment, while the community
LiteRT package describes an English-focused mobile conversion with optional
alignment. Neither should inherit the original model's complete feature list.
[Original Nano](https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano),
[GGUF limitations](https://huggingface.co/ggml-org/cohere-transcribe-2.0-nano-GGUF),
[community LiteRT export](https://huggingface.co/litert-community/cohere-transcribe-2.0-nano).

Nemotron accepts 16 kHz mono and produces activity probabilities for eight
arrival-ordered speaker channels. Its latency profiles describe input buffering,
not total phone latency. Speaker channels do not identify saved contacts.
Preserve the stream cache across chunks, reset it between meetings and qualify
overlap and meetings with more than eight speakers.
[NVIDIA Nemotron model card](https://huggingface.co/nvidia/Nemotron-3-Diarization).

The desktop already has Rust ONNX Sortformer code in
frontend/src-tauri/src/diarization/sortformer and an export script at
scripts/export_diar_sortformer.py. Extract its pure feature/cache/postprocessing
code behind a portable interface. Replace desktop session creation with Android
ONNX Runtime and evaluate CPU first. GPU/NPU support depends on operator coverage
and sustained benchmarks. No CUDA assumption transfers to a phone.
[ONNX Runtime mobile guidance](https://onnxruntime.ai/docs/tutorials/mobile/).

Default proposal — TinyASR for live captions, the user's chosen engine for the
post-call pass, and optional Nemotron post-call attribution. Offer independent
live and post-call engine choices. No automatic engine substitution or upload
on failure. A thermal backlog can defer refinement while recording continues.

## Application architecture

Use Kotlin and Jetpack Compose for the Android application, with native Rust/C++
libraries behind JNI. Proposed minimum is Android 10/API 29 and arm64-v8a.
Choose the current stable SDK/NDK at implementation time and qualify all native
libraries on both 4 KiB and 16 KiB page-size devices.
[Android native page-size requirements](https://developer.android.com/guide/practices/page-sizes).

Compose should reproduce desktop themes, typography, speaker colors, transcript
behavior and meeting structure. Share API schemas, transcript contracts, model
catalog metadata and fixtures. The existing React views and Tauri commands are
not directly portable to Compose. This is a proposed engineering tradeoff in
favor of native capture, foreground execution and mobile lifecycle control.

Suggested modules

- app and ui — navigation, theme and accessible screens.
- capture — AudioRecord, playback capture, route events, foreground service.
- inference-api — engine capabilities, partial/final results and cancellation.
- inference-tinyasr, inference-parakeet, inference-cohere, diarization-nemotron.
- storage — Room database, journal, audio segments and model catalog.
- server-client — typed API requests and account/session ownership.
- sync — transfer state machine, verification and offline edit outbox.

Use one recording foreground service as the owner of capture and journaling.
Start it from visible user interaction after permissions. Declare the microphone
and mediaProjection service types as applicable. Handle projection revocation,
screen lock, notification stop, device changes and recording silencing.
[Foreground service requirements](https://developer.android.com/about/versions/14/changes/fgs-types-required).

Post-call work must checkpoint and yield when the OS requires it. WorkManager
handles retryable background work, while eligible explicit long transfers can
use Android's user-initiated transfer jobs. Do not assume unlimited foreground
processing time. Android documents time limits for dataSync and mediaProcessing.
[Transfer jobs](https://developer.android.com/develop/background-work/background-tasks/uidt),
[service timeouts](https://developer.android.com/develop/background-work/services/fgs/timeout).

## Recording and transcript lifecycle

Capture audio to short, independently recoverable segments before running
inference. Use a monotonic sample clock, explicit source IDs and offsets. Save
microphone and playback separately when both are available. Resample an
inference copy to 16 kHz mono, preserving the original channels.

A bounded queue feeds the live engine. Slow inference must never block capture.
Keep provisional text separate from finalized segments. Overload reports a
transcription delay and resumes from the durable audio. Stop finalizes audio
first, then resumes pending transcription and selected post-call stages.

Record PCM during the initial prototype. Qualify Opus segment recording for
production, with a user setting for bitrate/channels. Suggested speech preset is
32 kbit/s mono. Do not downmix distinct source tracks before attribution.
Benchmark codec timing, seeking and transcription quality before making
compression destructive. Keep originals until processing and verification finish.

Store stable transcript IDs, source, start/end samples, optional word timings,
engine/model revision, final/provisional status and user edits. A refinement
pass creates a new revision and remaps bookmarks/highlights with explicit
conflict handling. Never silently overwrite corrected speaker names.

Native inference should live in a separate app process where practical so a
model fault does not kill the recording owner. Validate Binder payload limits
and use bounded shared buffers/files for audio. Model downloads activate only
after size/hash verification and a load test. Do not unload a pinned model or
delete a model used by an active job.

## Server integration and ownership

Existing PR7 functionality that can be reused

- Session/password login and authenticated user/capability lookup.
- Paginated meetings, groups, contacts/workspace documents and attachments.
- Checksummed chunk uploads, asset finalization and meeting finalization.
- Selected-provider processing jobs, job status and cancellation.
- Search, Ask AI, voice profiles and revision-checked meeting updates.
- Shared account preferences and distinct local/server library behavior.

Audit these against server/src/lib.rs, library.rs, processing.rs, workspace.rs,
voices.rs and server-client/src/transfer.rs. Build a Kotlin client from explicit
API schemas and contract fixtures. Calling the desktop's Tauri IPC is not a
mobile API.

Persist a UUID per recording and an immutable upload generation bound to server
origin and user ID. Resume from acknowledged offsets. Finalize each checksum,
then verify the server's meeting manifest and completion receipt. Only then
offer local deletion. Confirmation means the full requested package, including
audio, attachments, speaker mappings and annotations, is present, not merely
that an HTTP upload returned success.

Server processing must honor a per-recording plan

- Live transcription is local, server or off.
- Post-call transcription is a selected local engine, server or skipped.
- Diarization is local, server or off.
- Summary, title/tags, indexing and compression have explicit processing owners.

Extend the server contract to accept already-complete mobile transcripts without
unnecessarily transcribing them again. Server diarization/Nemotron needs its own
backend support and must be capability-advertised before presenting that option.

Authentication supports password and browser SSO. The current OAuth broker
redirects desktop tickets to a loopback port. Add a mobile handoff using a
verified HTTPS Android App Link, a one-time ticket and verifier binding. Register
the app's signing association with the server origin. Account for self-hosted
domains and sideload signing keys during the prototype. A loopback compatibility
path may be tested but should not be assumed to survive background process
death. Keep provider credentials on the server, and protect the Meetily token
with Android Keystore-backed storage.

Local recordings remain usable without a server. Account switching cannot
retarget pending uploads. Offline remote edits use an account-scoped outbox and
revision conflicts. Cache paginated metadata and selected media per account.
Server preference updates are authoritative, while capture routes and downloaded
models remain device-local. Sign-out clears credentials and private caches
according to the selected policy while retaining recoverable unsynced recordings.

## Mobile user experience

Phone navigation uses Meetings, Groups, Contacts and Search, plus a prominent
Record action. Account, server connection and settings live in a drawer.
Tablets and foldables gain a rail and two-pane meeting view. A persistent
Local/server selector shows the current account and sync state.

New recording opens immediately without asking for a title. Show a source
picker, input meters, capture permission/status and the live transcription
selector. Input changes appear only for routes the OS actually exposes.
Warn clearly when another application silences capture.

During recording, display a running timer and desktop-style live transcript.
Provide provisional/final styling, speaker colors, Hide Guest, follow-live,
bookmark, highlight, note, attachment and speaker-name controls. Pause, Resume
and Stop stay reachable with one hand. The ongoing notification shows recording
state and Stop. Avoid a mandatory overlay permission.

After Stop, open the saved meeting with playback, scrubbing, transcript, summary,
actions, notes and attachments as tabs. Provide one Activity sheet for local
and server processing, queued work, retry/cancel and upload verification.
Remote meetings expose groups, contacts, search results with thumbnails and
timestamps, Ask AI and revision-safe editing.

Settings use conditional model controls. Choosing this phone reveals downloads
and runtime settings. Choosing the server reveals available configured models.
Provide Wi-Fi-only uploads, charging-only refinement, roaming controls,
storage/free-space and retain/delete-after-verification choices.

## Delivery order and acceptance gates

1. Capture feasibility spike
   Prove mic recording, permitted playback, same-device call limitations,
   notification Stop, lock-screen behavior and source-change handling.
   Publish a per-phone/per-meeting-app support matrix before claiming call support.

2. Offline alpha
   Kotlin/Compose recorder, journal recovery, playback, TinyASR live/post and
   stable marks/notes. Gate on a one-hour recording with UI backgrounded,
   no unexplained audio gaps and recovery of all checkpointed data after kill.

3. Connected alpha
   Password/browser login, remote library and resumable verified upload.
   Gate on network loss, server restart, expired session, account switching,
   duplicate finalization, revision conflicts and safe local cleanup.

4. Additional model qualification
   Parakeet, Cohere Nano and Nemotron adapters, model lifecycle and capability UI.
   Test each engine alone and combined with capture. Enable live modes only
   after sustained real-time and thermal qualification on named devices.

5. Beta parity
   Groups/contacts/search/Ask AI, attachment previews, offline outbox, settings
   sync, accessibility, foldables, account cleanup and durable Activity status.
   Release signed APK first for controlled testing, then evaluate store delivery.

Measure cold load, download size, peak memory, audio gaps, partial/final latency,
real-time factor, battery drain, thermal throttling, word/timestamp error and
speaker error. Proposed live gates are sustained real-time factor below 0.7
and a typical caption delay below 3 seconds for streaming engines. Chunked
models must show their actual delay. These are targets, not measured results.

Use Snapdragon flagship and midrange, Pixel/Tensor, and Samsung devices, with
4/8/12+ GB memory where available. Cover Bluetooth, USB, screen lock, battery
saver, 16 KiB pages, long meetings, silence, noise, overlaps and code switching.
Use synthetic fixtures for CI and consented real speech for accuracy acceptance.

## Decisions that remain

Confirm the primary phone/SoC, minimum Android version, language priorities and
the meeting apps most important to capture. These determine the first hardware
matrix. Validate model/runtime licenses at pinned revisions, including the
desktop model artifacts and any third-party conversions. The researched
TinyASR repository currently identifies Apache-2.0, Parakeet v3 CC BY 4.0,
Cohere Nano Apache-2.0 and Nemotron OpenMDW-1.1.

The first implementation should resolve capture feasibility and TinyASR
durability before estimating the remaining model ports. No reliable end date
for all four engines can be assigned until those device benchmarks exist.

## Alpha 2 implementation and qualification

App audio now has an explicit package picker and fail-closed UID filtering in
CaptureScope/RecordingService. Android projection consent alone is not a source
filter. Shared UIDs remain inseparable; only visible launchable apps are listed.

SpeechEngine owns TinyASR, sherpa-onnx Parakeet v3 and transcribe.cpp Cohere Nano.
VAD chunks the latter two with absolute recording offsets and bounded queues.
Recording never waits for inference. Partial live text no longer suppresses
server STT unless the local pass completed successfully. EngineModels owns
pinned hash-verified optional downloads and WorkManager retries.

DiarizationWorker streams saved WAV through Nemotron's stateful CPU API and
commits anonymous labels only after success. TurnAttribution preserves explicit
names, text, timestamps and source provenance. Live Nemotron and server voice
profile recognition remain open. All local inference uses one semaphore.

Capture-scope and turn-attribution JVM tests cover fail-closed source selection
and preservation of named speech. A synthetic English WAV decoded successfully
with the pinned Parakeet and Cohere host runtimes and VAD. Nemotron streamed the same synthetic WAV and produced speaker turns. These are API/model compatibility checks, not phone benchmarks.
New native engines, app isolation, screen-lock survival, memory and thermal
behavior require real-device acceptance. Alpha 1 mic/playback was user-tested.


## Alpha 3: live speakers, moments and mobile library

RecordingService owns a low-latency Nemotron stream on the same bounded inference
executor as STT, under one native lease. It snapshots turns every two seconds
without flushing; Stop drains work, flushes STT and speaker state, then frees both
sessions. No model identity is treated as a contact name. StateFlow updates merge
level/text/speaker changes atomically. Disk capture does not wait for inference.
Queue overflow visibly stops live feeding, retains source labels and audio, and
leaves completion flags false for subsequent saved-audio/server repair.

MobileScreens owns the row-based follow-scroll transcript. MainActivity separates
Recording from Meetings/Groups/Contacts/Search and groups settings into categories.
Desktop theme palettes are mirrored. Server connection remains password/browser
auth with encrypted remembered sessions; the top bar exposes the library choice.

MeetingPhotos owns a separate AtomicFile index so photo writes cannot overwrite a
recording checkpoint. Camera/picker launch saves the meeting ID and audio timestamp.
Images have bounded input/decode dimensions and are JPEG normalized. A shared lock
serializes photo registration with immutable upload-manifest creation. UploadWorker
sends all audio/photo assets with audio_time and verifies every key/size/hash after
finalization. TransferChecks tests reject missing, duplicate, corrupt or incomplete
photo receipts even when audio succeeds.

LocalWorkspace owns phone-only groups/contacts and keyword search; explicit saved
speaker names drive contact meeting links. PhoneAI owns the user-selected compatible
endpoint and encrypted credential namespace; SummaryWorker chunks meeting context.
On-device LLMs, local workspace entity migration, voice-profile sync, richer server
editing and remote live STT are still open. Summaries/Ask AI send context only after
the user selects the corresponding action. Endpoint edits do not reuse saved keys
on another URL.

A synthetic host test exercised the exact low-latency Nemotron preset and observed
turns before flush. It establishes native API compatibility, not mobile latency,
battery or speaker accuracy. Camera, follow-scroll, live Nemotron plus STT, and
photo/server round trips still require real-phone acceptance. The user confirmed
alpha 2 Cohere and Nemotron post-call operation on their phone.

## Alpha 4: slow-consumer recovery and task routing

RecordingService no longer enqueues every callback into a six-second native work
queue. Capture publishes the written WAV sample count; WavTail reads only those
samples with one bounded PCM buffer and a continuous sample cursor. Native
processing follows the saved audio and reports backlog seconds, then drains
after Stop. It cannot lose audio merely because inference is slow. This does not
guarantee real-time performance on every phone. Captured audio is retained for
interrupted-job recovery. A synthetic slow-consumer test covers a 20-second
backlog, complete sample order and the published-byte boundary.

Live Nemotron defaults to its buffered (~30.4-second algorithmic lookahead)
preset. The fast (~1.04-second) preset remains an explicit option and may be more
expensive on mobile CPUs. An extended synthetic host fixture produced turns before
flush with the buffered preset. Phone latency/thermal acceptance remains open.

ServerRows normalizes data.displayName and legacy names, preserving contact IDs
and details. Contact views load action items and up to 2,000 recent meetings;
explicit participant IDs take precedence and name-only matching requires a unique
contact name. Group dashboards show recent meetings and owner-scoped actions.
Action completion fetches the latest meeting and uses a revision-checked update.
BackHandler maintains a bounded navigation history and clears it on account/library
changes; root exit behavior remains standard Android behavior.

Library location is now labelled separately from live/post transcription and
summary targets. Each task has independent phone/server choices (summary phone
mode uses its explicit compatible endpoint). Phone STT plus server summaries is
supported without server retranscription when local transcription completed.
Server live STT uses bounded WAV windows through the existing authenticated API.
Manual saved-audio transcription/summarization routes through the selected target;
server processing starts after verified transfer. No automatic deletion is added.

Camera/photos and the new navigation, server contact/action views, live backlog
behavior and mixed task routing still need real-phone/server acceptance. The APK
does not claim on-device LLM, server voice-profile matching or full desktop parity.

## Alpha 5: transcript-only summaries, canonical copies and mobile playback

ServerSummaryWorker sends transcript/metadata to authenticated POST
/api/v1/mobile/summary. The server reuses its selected summary LLM and contact/
action parsing, returns a source hash, summary and generated metadata, and creates
no library meeting or assets. The phone commits only if the account and transcript
snapshot still match. Partial transcripts require saved-audio completion first.
A server lacking this route reports an update requirement; it never falls back
to uploading audio. PhoneAI's direct endpoint worker also checks the transcript
snapshot before committing. This requires an updated server image.

Verified transfers schedule account-bound ServerSyncWorker refreshes. Opening a
transferred phone source follows its editable canonical server meeting; that view
polls while foregrounded for server title/summary changes. Offline fetch errors
retain the phone source and report an error. Original audio is retained.

Automatic transfers are opt-in. WorkManager owns post-call refinement followed
by verified transfer, bound to the original server account. Charging, unmetered
Wi-Fi and battery-not-low conditions apply to automatic upload only; manual Send
now remains available. No automatic deletion or live server profile matching is
claimed.

Playback owns one Activity-scoped MediaPlayer, audio focus and a 200 ms state
ticker. The shared bottom player provides seek, play/pause, ten-second skips and
speed while browsing sections. Release occurs on Activity destruction/account
change. Background notification/MediaSession playback is still open. TimedWords
projects phone seconds into native milliseconds once and aligns clicks to the
canonical text without rewriting it. Missing/segment-only alignment falls back
to segment seeking. New uploads carry native word timing; legacy Android server
meetings receive an idempotent read projection.

SpeakerPicker selects existing account contacts or creates a contact. Explicit
assignments preserve capture provenance, words and timestamps and survive later
speaker projection where the temporal assignment is unambiguous. Live assignment
is queued to the recording inference owner, never the capture callback.

Phone VoiceMatchWorker sends at most three short non-overlapping speech samples
per anonymous speaker to authenticated POST /api/v1/mobile/voice-match.
The account's profiles and model remain on the server; no vectors return to the
phone. Existing consistency/margin checks apply, manual identities are protected,
and ambiguous matches remain anonymous. Server inference also accepts a sole
completed diarized audio track when independent source tracks do not exist; it
never falls back from pending independent tracks to a mixture.

Qualification: 20 JVM tests passed, including synthetic timing, stale summary,
contact provenance and canonical mirror tests; Android assembly and lint passed.
The server HTTP test used an isolated database, local mock LLM and synthetic PCM
WAV: authentication, transcript-only summary/no library import, and no-profile
voice response passed. Three synthetic server contracts cover single-track
eligibility/source precedence and legacy word timing. These do not establish
real voice recognition quality, phone audio-focus behavior, OEM background
survival or thermal performance. Accept those on a physical phone and updated
server. The app remains an alpha, not full desktop parity.

## Alpha 6: cluster identities, independent live workers and library browsing

Server voice inference now collects up to three eligible clear samples per
meeting-local speaker cluster. Accepted identity evidence must agree; conflicting
identities leave that cluster anonymous. A consistent identity names its short
turns too, preserving original diarization labels, words, timestamps and source.
Manual assignments, independent microphone tracks and overlapping mixed-speaker
labels are excluded from propagation. The saved-phone matcher shares the same
cluster-label behavior. Rerun Match voices on old partially named meetings after
deploying the updated server. Prior automatic matches are recovered only from
retained diarization labels or unambiguous recorded speaker ranges and a valid
account profile. Names alone never seed an identity. Generic Guest remains a
per-turn match, not a shared identity cluster.

LiveVoiceMatcher is explicitly opt-in in Transcription settings and the recording
screen. A signed-in account, local Nemotron and live transcription are required.
Only short clear PCM speech samples are submitted to the existing authenticated
mobile voice endpoint. One request is in flight per matching session, with at most
three attempts per anonymous speaker and one-minute retry spacing. A bounded
reply queue is consumed by the transcript owner. Account changes, shutdown or
speaker-mode replacement discard old results. Recognition anchors are checked
against revised diarization ranges before applying cached names. Profiles remain
on the server; a model/provider failure never silently selects a different engine.

RecordingService gives ASR and Nemotron independent bounded WAV cursors and
worker executors. Nemotron runs at background thread priority. If fast mode is
eight or more seconds behind, its owner closes that session, opens buffered
Nemotron once and replays saved audio from zero to keep absolute timestamps.
ASR continues with its own cursor. Automatic name caches are invalidated and
matching waits for the new speaker ranges; manual historical assignments survive.
Stop joins both owners before releasing native model admission. Real throughput,
thermal behavior and quality on phones are still acceptance requirements.

MarkdownSummary renders headings, lists, emphasis, quotes, fenced code and
explicit HTTP(S) links without fetching remote images or interpreting HTML.
TimedTranscript highlights the token at the current playback position, including
paused positions, only for the matching meeting/player key. General settings
expose word highlighting and display-only Guest hiding for saved and live views.

All meetings defaults to latest first with twenty rows per page. The authenticated
GET /api/v1/mobile/meetings endpoint provides owner-scoped SQL paging, exact AI
topic filters, group/title filters and latest/oldest/title/duration sorting.
Local library browsing applies equivalent filtering and paging. Cards show group
names and AI tags; tapping a tag filters the list. Filters are debounced. This
route requires the new server image. Existing library list clients are unchanged.

The recording start control, button corners, typography hierarchy, spacing and
icons are aligned with the desktop design language. Full desktop settings parity,
CommonMark tables/nested formatting and device-specific visual/thermal acceptance
remain open. No background MediaSession support is claimed by this update.

Alpha 6 qualification: all 27 Android JVM tests passed, including seven new
cluster-conflict/provenance, revised-range invalidation, fallback-policy, Markdown,
word-window and paging tests. Assembly and lint passed (zero errors; 37 warnings).
APK v2 signature, ZIP alignment and all seven native libraries' 16 KiB ELF load
alignment passed. The HTTP integration used a temporary database, mock LLM,
synthetic PCM and two account fixtures; summary privacy and 25-meeting paging/
filtering passed. Seven server voice contracts passed, including partial-match
recovery, conflicting identities, source preference and Guest isolation. No new
real-voice model inference fixture or physical-phone live acceptance ran here.

## Alpha 7: capture controls, legacy playback and verified phone cleanup

TimedWords accepts native desktop JSON-string word arrays as well as arrays and
explicit snake/camel millisecond fields. Android start/end seconds are converted
once. Canonical text, punctuation and saved timings remain unchanged; invalid or
unalignable data has segment seeking rather than fabricated word times. Current
words use light-blue highlighting and bold blue text. SpeakerHeading shares bold
names and the desktop's unsigned name-color hash/palette, with separate timestamp
styling in live and saved views. Unknown speaker numbers use color slots.

Recording controls persist microphone/app-audio selection and optional microphone
inclusion. CaptureSources stores up to 32 package/UID selections, upgrades the old
single-source preference, and revalidates each UID before capture. A missing or
changed package fails rather than broadening recording to every app. Android 14+
requests createConfigForDefaultDisplay; the OS permission prompt remains required.
No virtual display/video capture is created. Sources still obey Android's capture
policies and shared-UID restrictions.
References: https://developer.android.com/media/platform/av-capture and
https://developer.android.com/reference/android/media/projection/MediaProjectionConfig.

Combined capture owns a playback AudioRecord and a nonblocking microphone reader.
It writes independent system.wav/microphone.wav plus the mixed audio.wav. Missing
microphone samples are explicitly padded and counted; silencing/gaps are reported
separately. Source energy intervals distinguish clear single-source speech from
mixed/unknown speech without assigning identity from a channel number. Sorted
interval lookup is logarithmic before scanning overlaps, and silence does not
become a false source. Original source tracks are uploaded as the existing server
system/microphone assets; server STT can process them independently. This is not
per-app source separation. Device clock drift, Android routing/thermal behavior
and simultaneous capture acceptance require a physical phone.

Transcription, Nemotron mode and server name matching controls live in
Transcription settings. Choice chips have explicit filled/checkmarked selections.
The optional keep-screen-on flag belongs only to the visible live meeting window;
it clears when leaving that screen or stopping. Stop opens that meeting while
native workers retain ownership and finish. Account-bound verified transfer
follows the canonical server copy, which continues polling for server processing.
ServerSync also mirrors generated preview/action metadata without discarding the
original phone transcript. Prior local media can play through its verified server
copy after local cleanup.

Transfers exposes separate opt-in audio/attachment cleanup and an explicit batch
action for already uploaded phone meetings. CleanupWorker waits for any upload
worker to finish, authenticates the original destination, reloads current server
receipts and verifies every manifest asset. Verified server Opus lineage may map
the current compressed hash/size to its original receipt. MediaCleanup checks
selected local files' canonical paths, exact sizes and hashes before any removal.
A durable receipt-bound checkpoint permits interrupted deletion to resume.
Transcripts, transfer journals, photo indexes, models and original gallery images
are retained. Automatic cleanup rechecks enabled preferences; account changes,
changed files or unverified/incomplete remote assets keep remaining files intact.
This path removes private copies only, never server assets.

Interactive Ask AI now has adjacent Search/Ask AI buttons and a scrollable
Markdown answer sheet with waiting state and Stop. HttpAwait cancels the actual
OkHttp call when the UI job is cancelled, closed or changes accounts/libraries.
Upstream inference providers may still finish accepted work. Response sizes and
redirect behavior remain bounded; private server error bodies are never displayed.
No new server endpoint or desktop build is required beyond the alpha 6 server.

Remaining acceptance: real devices, source silencing, long-call drift, screen
locking and screen-on behavior, upload interruption/Opus/cleanup on phone storage,
and OEM permission-dialog overrides. Full desktop/mobile feature parity is still
open; no physical-device acceptance is implied by host JVM tests.

Alpha 7 qualification: assembly and all 42 JVM tests passed; lint reported zero
errors and 39 warnings. New fixtures cover desktop JSON-string/snake-case timings,
corrupt/missing alignment, multiple UID validation, source-buffer mixing and
10,000-interval lookup, cleanup integrity/path/Opus/interruption guards, and
cancellation of a real pending MockWebServer HTTP call. APK v2 signature, ZIP
alignment, ARM64 machine type and all seven native libraries' 16 KiB load
alignment passed. No new model inference, simultaneous hardware capture,
screen-on or permission-dialog device test ran; those remain phone acceptance.
Server and desktop source are unchanged in this slice.

## Alpha 8: live microphone control, group retrieval and visual previews

The live app-audio screen exposes a microphone switch. SET_MIC updates a bounded
atomic intent; the capture owner starts/stops/releases the microphone between
frames and publishes actual state. App audio and native transcription continue.
App-audio recordings reserve aligned system/microphone journals from the start,
so enabling the mic later does not copy earlier audio on the capture thread.
Off intervals are zero-filled in the microphone source track. If the microphone
was never used, successful recordings remove those redundant private journals;
interrupted recordings keep them. Enabling the mic records its source role before
the first possible sample; microphone event timestamps travel with the upload.
This control concerns the optional microphone alongside app capture. Mic-only
recording remains a single-source recording. Hardware routing, silencing and
clock accuracy still need phone acceptance.

SearchControls owns identical 124 x 48 dp Search/Ask AI buttons and the sparkle
icon. TopAppBar's leading gear opens Settings. Launcher and round/adaptive icon
resources reuse the existing desktop Ultra Android assets without a new logo.

Every local/server group has Search and Ask AI above its dashboard. Server
requests use explicit groupIds and includeUngrouped=false. Missing local groups
produce an empty member set rather than broadening to the whole phone library.
Results appear in a cancellable, scrollable sheet. Server scope stays bound to the
original account. Local search is keyword-only; local Ask AI uses only that
group's saved transcripts and follows the selected summary location: server
/ask-live or the phone's configured endpoint. It sends text, not meeting audio.
Existing global search and Ask AI use the same controls.

SearchEvidence derives preview routes only from validated asset UUIDs and
explicit indexed frame identities. It never follows arbitrary thumbnail URLs or
guesses a frame from a timestamp. SearchPreview uses authenticated cancellable
requests for raster images and the existing indexed-video frame endpoint, limits
responses to 16/4 MiB respectively, decodes off the UI thread to at most about
640 pixels per side, and caps concurrency at two. A 16 MiB bitmap LRU is keyed
by server/account, asset/frame and source timestamp. Unsupported/oversized
images or busy previews retain the result and show Retry. Group-only attachments
can open through the existing verified private asset cache/FileProvider.
PDF page imagery and unsupported bitmap formats are not claimed.

Qualification: all 50 JVM tests, assembly and lint passed (zero errors, 43
warnings). New fixtures exercise scoped Search/Ask payloads, missing-group
isolation, exact image/frame route identities, authenticated bounded binary
responses, and off/on/off source WAV alignment. APK v2 signature, seven native
libraries' ARM64/16 KiB alignment, ZIP alignment and packaged launcher resources
passed. No new physical-device mic switching or bitmap rendering test ran.
Server/desktop source and endpoint contracts are unchanged.

## Android alpha 9: compact workspaces and full-library activity

The header uses the existing Ultra bitmap at left, centered library/account status
and the Settings gear at right. SectionSelector owns one pill treatment for
meeting/group tabs and capture/settings choices. Meeting/group tabs show only
the active label; other choices retain icon and label. Meeting maintenance is a
circular action-menu button; title, transfer and speaker separation remain
available through its edit/transfer entry. Summary includes saved action items.

Recording has explicit Microphone, App Audio and All Phone Audio modes. App
Audio requires a nonempty selected UID list; All Phone Audio deliberately omits
the filter while retaining optional microphone capture. Android's mandatory
projection consent and capture-policy exclusions still apply. Model/live
processing controls remain in Transcription settings.

BottomStatus owns animated, dismissible/minimizable status presentation.
WorkManager and authenticated foreground server-job polling provide real activity;
closing the status view does not cancel jobs. ActivityUpdates announces new terminal
job states without replaying historical failures; server polling includes Opus jobs. Composition cancellation is
rethrown instead of surfacing as an application error. Account changes cancel
polling and clear remote activity.

LibraryPresentation/LibraryRow own brief previews, human-readable dates/durations,
initial avatars and meeting activity. GET /api/v1/mobile/overview aggregates all
owned, nondeleted meetings, rather than counting a page of twenty results.
Explicit person IDs take precedence; name fallback requires a unique explicitly
named contact and excludes anonymous/source labels. The optional group filter
scopes contact activity for the group's People section. WorkspaceData assembles
recent meetings, actions, annotations, people and attachments for group tabs;
local groups include their meeting photos. This API requires a server redeploy.

Search and Ask AI now accept a mutually exclusive meeting or group scope.
Meeting Bookmarks render saved annotations; Search/Ask use the same scrollable
result/answer sheets as group/global retrieval. Local retrieval stays keyword
based and never broadens a missing group into the whole phone library.

Playback owns a prepared-but-not-started meeting target independent of the
current screen. The footer is visible before playback and retains its target
when navigating. Waveforms stream real PCM16 phone samples or fetch the server's
authenticated waveform endpoint. They are max-pooled for display; absent peaks
produce a flat line, not synthetic audio. Initial presentation does not download
the full audio asset. Play/seek retains receipt/hash-verified media retrieval.
Server-only indexing/compression still require a saved server copy. Local
action-only generation uses the server LLM and commits only action items.

Qualification uses synthetic library/PCM fixtures and JVM/server integration
tests; phone rendering, playback width, Android consent and real capture still
need physical-device acceptance. This development APK is not a public release.

Alpha 9 qualification: 59 JVM tests passed with no failures; assembly and lint
passed (zero errors, 41 warnings). The server mobile-summary integration passed,
including >20-meeting aggregates, explicit IDs, ambiguous names, group filtering
and account isolation. Signature v2, ZIP/16 KiB alignment, all seven native ARM64
libraries and the packaged bitmap header icon passed. No physical Android device
was connected for runtime UI/capture acceptance.

## Android alpha 10: search tools, status lifecycle and recording pause

SearchControls owns one rounded card containing its input, equal-width actions,
mode selector and optional twelve-type filter. IME Search/Send submits the active
tool and dismisses the keyboard. Meeting Search and Ask AI render separate tools.
LibrarySearch filters meeting titles across server pages and group/contact names
and contact details within their complete loaded directories. DirectorySearch
adds private keyword entity matches because the evidence API has no group/person
passages; semantic-only retrieval does not pretend to embed directory entities.
Search sourceKinds use the existing server contract and retain account/scope.

AttachmentVisibility matches the desktop allowlist (attachment/image/video) and
internal-sidecar identity checks. It preserves deliberately attached JSON files
whose keys identify them as user attachments. Recording audio, microphone/system
journals and recording metadata stay outside the user attachment view.

BottomStatus is clipped to its rounded shape, titled Status and Actions, and
auto-hides five seconds after no work remains. Recording/finishing/paused capture
is included as active work. Minimize/close remain view-only controls. Common page
content has top spacing; themes use SectionSelector, capture moment buttons have
gaps, and the optional microphone row uses the Record Microphone label.

The recording service owns an atomic pause request from app or notification.
The capture worker continues bounded hardware reads while paused and discards
both sources before any spool/journal/timeline/available-sample commit. Thus
paused wall time never advances saved-audio time, source journals or word times;
inference may drain already accepted speech. It journals pause/resume transitions
at saved-audio seconds. Stop still drains/finalizes a paused recording. Optional
mic ownership and app filters remain independent of pause. Pause/Resume and Stop
are notification actions; the active meeting also exposes them.

Notifications remain ongoing, no-clear and non-auto-cancel until finalization.
Android 14+ permits individual dismissal of ordinary foreground-service
notifications despite ongoing flags; the app does not impersonate a call/media
session or override OS/user notification controls. Dismissal does not stop capture.
See https://developer.android.com/about/versions/14/behavior-changes-all .

Qualification includes synthetic attachment identities, source-kind payloads,
directory matches and existing capture/transfer/timing tests. Actual hardware
pause/resume, notification behavior, keyboard layouts, transparent corners and
large-font rendering require physical-device acceptance. No server API or
desktop rebuild is required beyond alpha 9's minimum server commit.

PhoneSearch applies the same type identities to saved phone text and directory
matches; it does not claim on-device semantic/image-content retrieval. Global
search directory hits open their owning private entity rather than guessing a
meeting ID.

Alpha 10 qualification: 63 JVM tests passed, assembly and lint passed (zero
errors, 41 warnings). APK v2 signature, ZIP alignment, seven native ARM64 libraries'
16 KiB load alignment and the packaged icon passed. These are synthetic
text/identity/PCM tests, not physical pause/resume, notification or visual UI
acceptance. The APK was built locally; installation and publication are separate.
