# Server workspace parity and helper execution

This note owns the follow-up to SERVER_SHARED_UI.md: post-call summary ownership,
workspace commands, settings, protected remembered login and local model visibility.
It describes source implementation; installation/publication remain separate.

## Post-call ownership and retry prevention

`lib/auto-summary.ts` admits one automatic summary attempt per recording and shares
concurrent requests. False results and errors are terminal for automation; manual
Generate remains available. The meeting page consumes its automatic request on
failure rather than re-running it on every React render. A local helper capture
never invokes the server placeholder through a local LLM.

The meeting page waits for its automatic-summary policy before admitting post-call
work; it must not pin an initial false/loading placeholder. PostCallJobsContext
pins the resolved `requestSummary` with the job. PostCallProcessingWorker
awaits native `complete_meetily_post_call` before marking completion. A verified
native upload finalizes a meeting whose `remote_summary` flag admits one durable
server summary, including when transcription happened locally. Server STT can chain
the summary after its transcript commits. Repeated finalization does not admit a
second automatic summary. The sync redirect recognizes native `desktop:<id>` keys.

## Workspace APIs and settings

`server/src/workspace.rs` owns private contact/template/preference records keyed by
(owner, kind, id), with optimistic revisions. Contacts support create/update/notes,
profile history, deletion and transactional merge of explicit person references.
Speaker renaming retains text, timing, source and other overlap components; manual
contact links are metadata, never inferred from a diarizer channel number. Contact
notes are excluded from Ask AI evidence. The transport's contact-note fingerprints
reject overwriting notes changed since their profile was loaded.

Browser settings restore categories and shared appearance controls: all themes,
waveform scrubbing, left speaker names, hiding speaker dots and your display name.
Account display preferences mirror only display keys; switching Local restores the
prior device display preferences. Transcription, summaries/TTS and indexing each
show their relevant model endpoint configuration. Administrators can save multiple
providers; members see non-secret model choices. A transcription job can explicitly
select a configured STT provider. Summary jobs snapshot the selected custom template,
prompt and language with the provider. AI titles use the selected summary endpoint
and reject saving over a newer meeting revision.

Helper Local AI always uses native inventory and runtime commands, even while the
meeting library is remote. Downloaded Whisper, Parakeet, Cohere and built-in LLM
catalog models remain visible. Loaded STT/LLM paths and native embedding/diarization
status are reported separately. Status queries use try_lock for the biometric
model caches; they do not wait behind model inference. Native unload controls
continue to affect only the device, and failed background status polls do not emit
repeated toasts. Optional model activation and standalone mode retain their owners.

Server bookmarks/highlights persist in meeting metadata under the normal meeting
revision. Custom templates belong to the current account. Global/group search and
Ask AI use bounded keyword evidence from owner-filtered meetings and enabled text
attachments. Selected groups, Ungrouped, a meeting or a person restrict evidence;
private contact notes never enter prompts. Answers include source metadata/citations.
The current candidate window is 500 selected recent meetings / 8 MiB of serialized
meeting content, plus 100 recent enabled text indexes, with at most 30 returned
passages. This is not an unlimited-corpus or semantic recall guarantee.

Text attachment indexing currently supports UTF-8 TXT, Markdown, CSV, JSON, LOG,
SRT and VTT, with 8 MiB input / 200 KB extracted text limits. Index/selection/delete
and chunk previews use owner-checked asset APIs. Indexing is synchronous in this
slice; durable server batch jobs, PDF/Office extraction and attachment embeddings
remain follow-ups. Native document parsing/indexing is unchanged. New recording
recovery sidecars use `recording_metadata`; old filename-key sidecars are hidden
in meeting/group attachment lists. Explicit user attachments named metadata.json
remain visible. Sidecars remain stored for recovery, and cannot enter text indexes.

Browser waveform extraction is server-owned: one bounded decoder, 120-second limit,
8 kHz mono streaming, one peak/second, a 24-hour output cap and immutable asset-keyed
cache. Each request checks asset ownership before serving cached peaks. Timeout
kills/reaps the child; original audio and transcript timestamps are unchanged.

## Remembered sessions and MCP

Native Remember login is opt-in. The password never persists; only a revocable
session is saved. Windows uses current-user DPAPI, macOS uses Keychain APIs and
Linux uses Secret Service via secret-tool stdin. There is no plaintext fallback.
Store keys are scoped to the install data root, isolating Test and normal apps.
Restoration rechecks server user identity/capabilities over TLS without redirects.
Normal sessions retain twelve-hour expiry; opted-in sessions expire after 30 days.
Sign-out records durable opt-out, clears the OS credential and revokes the session.
A failed remote revoke cannot silently re-enable auto-login. macOS/Linux execution
and OS credential prompts still require platform qualification.

The server provides read-only MCP search/get-meeting tools at `/api/v1/mcp`, using
stateless Streamable HTTP JSON responses. Notifications return 202, batches are
bounded, GET returns 405 when no SSE stream is offered, and supplied Origins are
validated. User-created MCP tokens expire after 30 days, are hashed server-side,
are shown once, and are restricted to the MCP endpoint; they cannot access ordinary
REST/admin APIs. Revocation removes those sessions. No write tool or arbitrary
native command dispatch is exposed. Protocol reference:
https://modelcontextprotocol.io/specification/2025-03-26/basic/transports

## What Nemotron does with voice profiles

Nemotron produces meeting-local speaker clusters, not durable identities. Naming
uses the separate WeSpeaker `wespeaker-resnet34-LM/lda-128` matcher and its local
128-dimensional profiles in `voice_profiles.json`. Live matching snapshots profiles
when recording starts; offline matching reads local profiles for its operation.
Neither path fetches server profiles on the fly. With helper processing set to
remote, STT currently uses source/provider labels; it does not automatically run
server Nemotron/WeSpeaker. Server contacts do not constitute biometric profiles.

A safe future profile sync must explicitly publish/link profiles to server contact
IDs, validate the embedding model/dimensions, cache by address + account, and pin
an immutable snapshot before capture/post-call processing. Fetching during an audio
callback, silently mixing another library's profiles, or treating channel 0 as a
person is not acceptable. Existing conservative live confirmation, ambiguity,
rejection and human-confirmed learning rules remain unchanged. Connected desktop
Voice Profiles offers local matching controls without presenting local contacts
as the server contact directory. Server-side voice inference/sync is not claimed.

## Qualification and remaining limits

Regression tests cover automatic failure/concurrency/server handoff, native-only
inventory, explicit speaker renaming with preserved text/source/timing/overlap,
private contact records/revision conflicts and merging, MCP token restrictions/
revocation/notifications/batches, summary finalization idempotence, opt-in remembered
login and internal-sidecar filtering. The Windows DPAPI fixture uses only a synthetic
token and verifies round-trip/tamper refusal; no private profile/recording is used.

Full transcript edit/undo parity, translations, semantic retrieval, server voice
inference/profile sync, durable attachment batching and PDF/Office/video/OCR parsing
remain unfinished. Real installed-client capture/playback, live model accuracy,
external MCP-client interoperability and macOS/Linux credential/runtime behavior
still need qualification. Rebuild/deploy both components to exercise these changes;
a local setup build is not an installed update or a published release.

Verified for this slice on Windows: 94 isolated frontend files passed; standalone
TypeScript checking passed; 18 default server tests passed; the CUDA native suite
passed 531 tests with 18 opt-in fixtures ignored. The new DPAPI fixture ran with a
synthetic session only. No real microphone, server profile sync, voice-accuracy or
macOS/Linux runtime test was run. The native compile/test harness reused the prior
static export as a compile resource; the separately staged Test installer rebuilds
its branded frontend and server sidecar from the committed source before packaging.

Current server follow-up contracts, tests and limits are documented in
[SERVER_NEXT_PHASE.md](SERVER_NEXT_PHASE.md), including contact transfer, profile
Labs, completion automation, transcript editing/translation and document extraction.
