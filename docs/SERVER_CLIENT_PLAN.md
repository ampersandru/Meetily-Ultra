> Implementation has started on draft PR #7. See
> [SERVER_CLIENT_IMPLEMENTATION.md](SERVER_CLIENT_IMPLEMENTATION.md) for current
> interfaces, verification and remaining qualification. This is the target product
> plan, not a release or feature-parity claim.

# Meetily Ultra Server and connected clients — proposed plan

Status: phased implementation plan, December 15, 2026. The first authentication
slice is described in [SERVER_AUTH_FOUNDATION.md](SERVER_AUTH_FOUNDATION.md).
Meeting hosting, transfer, browser capture and remote inference remain planned.
Existing standalone behavior remains the baseline.

## Product model

Use the same meeting UI and application services across three surfaces:

| Surface | Library | Capture | Processing |
| --- | --- | --- | --- |
| Desktop standalone | This computer only | Native microphone/system/per-app | Current local and configured provider behavior |
| Desktop connected/helper | Selected server | Native microphone/system/per-app; durable local spool | Independently select local or server live and post-call work |
| Browser | Server hosting the UI | Microphone and supported user-selected shared audio | Server or its configured providers |

A fourth deployment role, **Host server on this computer**, runs the headless
server service alongside the desktop application. It uses the same server binary
as Docker. Hosting is explicit and opt-in; opening the desktop app does not expose
its local database or start a LAN listener. A tray-only helper is an optional
presentation of connected desktop mode, with the same capture and upload engine.

Separate these independent choices:

1. Active library: Local or a named server profile.
2. Capture device: this desktop or the current browser.
3. Processing: local/server/provider, independently per task.
4. Hosting: whether this computer exposes a server service.

Connecting does not merge libraries, migrate files, or imply hosting. Publishing
existing local meetings is an explicit copy operation. Downloading a server
meeting for use in Local is an explicit independent copy with import provenance.

## Navigation and settings

Above Settings in the left rail, show a workspace selector such as:

    Server · Home NAS       Connected
    2 uploads pending      1 processing

The menu contains Local, configured servers, Add server, connection details,
and pending transfers. Distinguish reachable, reconnecting, offline, auth expired,
incompatible API, and degraded worker status. A reachable API with a busy GPU is
different from a disconnected server. Show queue information according to access.

Local displays only locally saved meetings, groups, contacts, attachments, and
search results. Remote cache and upload staging never appear as Local meetings
unless explicitly saved there. Server mode displays that server's authorized
library. Do not automatically fall back to Local when disconnected.

Scope all IDs, query caches, search indexes, recovery records, preferences, event
subscriptions, media URLs, and background results by server/workspace identity.
Switching clears visible state before loading the destination. Recording and
uploads retain their original destination. During recording, defer switching
until Stop rather than silently moving the active session. An upload may continue
in the background after a library switch, with its server named in progress UI.

General contains application role, server address, username/password sign-in,
server profiles, pairing, default
library, and host-server controls. Keep per-device preferences separate from
server policy and per-user workspace preferences.

| Settings area | Connected desktop | Server administration |
| --- | --- | --- |
| General | Connection, identity mapping, theme, shortcuts, notifications, startup/tray | Workspace, users, access policy |
| Recording | Devices, per-app sources, mute, capture processing, spool location | Upload limits, storage, retention |
| Transcription | Independent live/post-call local vs server choices; local models only when used | STT defaults, available engines, diarization and language policy |
| Meeting detection | Device-specific rules and prompts | No local process/device detection |
| Transfers & offline | Retry, bandwidth, disk budget, retain/delete uploaded copies | Ingestion status and quotas |
| Local AI | Visible only when local processing is enabled | Separate Server AI page |
| Voice profiles / Summaries | User preferences or read-only effective configuration | Shared models, voice data access and defaults |
| About / Diagnostics | Client version, compatibility, redacted diagnostics | Server/worker version, health and resource usage |

Hide irrelevant model downloads and server-wide controls from helper users.
Render settings from capabilities and permissions rather than just a mode flag.
Browser settings expose browser capture and workspace preferences; native capture,
tray, meeting detection, and local filesystem options are unavailable.

## Architecture

Proposed dependency direction:

    Shared React UI
      -> typed application API + capability/event/media abstractions
         -> local Tauri adapter -> shared core services -> local DB/files/workers
         -> remote HTTP adapter -> server API -> shared core services
                                               -> server DB/media/job queue
                                               -> inference workers/providers

Native capture remains in the desktop shell. Browser capture has its own adapter.
The server must compile and run without a WebView, audio devices, tray, or display.
Do not expose arbitrary Tauri command names as remotely callable endpoints.

Recommended implementation is a Rust headless service (Axum is a candidate),
reusing extracted Rust services and repositories. Keep the existing statically
exported Next/React UI and serve it from the API origin. Select framework versions
and MSRV during the initial build spike rather than changing the desktop toolchain
as an incidental part of this plan.

Start with one server process, SQLite on a local persistent volume, and a durable
database-backed job queue. Clients never mount/open the database directly. Keep
media behind a storage interface, initially a server-owned filesystem volume.
Do not put the database on a shared network filesystem. PostgreSQL, object storage,
and multiple independent workers are later scale options requiring their own
migrations and qualification, not implied capabilities of the first release.

Use versioned HTTP resource APIs with generated/shared DTOs, cursor pagination,
structured errors, operation IDs, and explicit compatibility/capability discovery.
Use SSE for resumable job/library events and WebSocket for experimental live audio.
Event consumers recover from missed events by reading authoritative resource state.
Server media endpoints must authorize every resource and support audio range
requests; server paths never become client-visible filesystem references.

Initial API families: sessions/devices, capabilities, meetings/transcripts/notes,
groups/people/action items, attachments/media, upload sessions, jobs/events,
model providers, and administration. Mutations use revision checks; conflicting
note edits return a conflict and preserve both versions rather than silently
overwriting. Collaborative editing can be designed separately.

## Recording, post-call processing, and transfer ownership

Desktop default flow:

1. At Start, persist destination identity, unique recording ID, source metadata,
   processing choices and effective configuration. Record independently of network.
2. At Stop, drain capture and writers before marking source files finalized.
3. Run selected local post-call steps, if any; persist their job state natively.
4. Freeze a versioned package manifest and enqueue the completed meeting upload.
5. Upload resumable chunks; verify lengths and SHA-256 digests on the server.
6. Finalize idempotently. Commit the meeting only after required assets validate;
   then enqueue any remaining server post-call steps.
7. Display distinct Uploaded, Processing, Ready, and Failed states. Apply local
   cleanup policy only after durable server acknowledgment of the verified package.

With remote post-call selected, step 3 is skipped: final capture files upload first,
then server post-call processing runs. Thus “post-call complete” means completion
of the chosen local steps before transfer, while server work necessarily follows
ingestion. A failed selected local step offers retry or explicit upload with the
failure recorded; it cannot silently count as successful processing.

Package source tracks, mixed playback, live transcript, word times, notes,
screenshots/attachments and recording-relative timestamps, group references,
explicit speaker edits, source provenance, and processing history. Preserve source
sample rates, offsets, pauses/gaps and units. Use stable asset IDs instead of paths.
Do not transfer credentials or bind server contacts by ambiguous display names.
Map the capture owner's microphone to that authenticated person; another viewer's
UI must not display the recorder's speech as that viewer's own “You”.

Native spool and transfer workers own persistent state through navigation,
WebView reload and client restart. Bound memory/queue/disk use, back off on failure,
and visibly warn before storage exhaustion. Capture never waits for upload or AI.
Reserve/report local space before capture, but do not discard an existing recording
when a quota is reached. Pending packages stay pinned to their original server.
Deduplicate retries by workspace + recording ID, not filename. Finalization and
processing need idempotency, leases/heartbeats, crash recovery, cancellation state,
and orphan-upload garbage collection. Retain the prior transcript until a new
processing revision successfully commits. Never silently switch diarization engines.

Server post-call sequencing becomes durable native ownership: transcribe,
diarize/voice matching as selected, summarize, extract actions, and index. Store
per-stage inputs/config/version hashes so retries do not repeat successful work or
overwrite newer user edits. UI closure does not cancel a job. Define cancellation
at safe boundaries for native inference that cannot be preempted.

## Browser capture and remote live STT

Browser capture starts with microphone support, HTTPS, explicit permission, visible
recording status and periodic chunk uploads. Detect actual returned audio tracks
before claiming system/tab audio was captured. Shared audio depends on browser,
OS and picker selection; arbitrary per-process Firefox/Chrome capture remains a
native-client capability. Browser capture is tied to the page lifecycle, so persist
chunks incrementally and mark interrupted sessions recoverable. Do not promise
continued recording after closing the tab. Keep microphone/shared tracks separate
where available, stop all media tracks on completion, and qualify codec decoding.

Remote live transcription is opt-in experimental until measured. Sequence each
source's chunks with recording-relative sample positions, acknowledgment and
reconnect cursors. Maintain a bounded send queue plus durable local recording.
Prioritize live jobs without starving post-call jobs; implement explicit admission
limits. Report growing delay and missing ranges. If remote live fails, continue
recording and defer transcription, or use an explicitly enabled local fallback.
Completed source tracks remain authoritative and are uploaded after Stop; live
streaming does not replace the final verified package. Reconcile retransmitted
chunks and final post-call revisions without duplicate transcript rows.

Qualify Windows/macOS/Linux native sources independently. Existing repository
notes leave Linux capture integration and physical macOS behaviors with open
qualification; a common client UI is not evidence of equal per-app support.

## AI providers and hardware

Define providers independently for STT, diarization, summaries/chat, embeddings,
reranking, and TTS. TTS is a new optional capability, not a dependency for server
launch. Each task can use server-managed hardware or a configured endpoint.
Persist URL, protocol, model, secret reference, capabilities and execution policy.
An “OpenAI-compatible” label does not establish streaming STT, word timestamps,
diarization, embedding dimensions, or TTS support; probe each required operation.

Keep endpoint credentials server-side, authorize administrator changes, redact
diagnostics, and constrain outbound provider access to configured destinations.
Show whether a meeting's audio/text will leave the self-hosted server before use.

For managed models expose supported CPU/GPU backend, assigned device, memory
budget, concurrency, idle unload after X minutes, manual load/unload, and health.
A scheduler owns model residency and reference counts: active jobs pin models;
an idle timer cannot unload one in use. Bounded workers own inference, with memory
reservations and explicit out-of-memory failures. Report actual loaded execution
provider and device, not just configured preference. CPU fallback is an explicit
policy; unsupported hardware is visible. Embedding changes require versioned
indexes and a rebuild without mixing incompatible vector spaces.

First qualified profiles: CPU and NVIDIA CUDA on Linux. Add AMD/ROCm only after
engine-by-engine validation. Do not promise Apple Metal through a Linux Docker
container; use a separately qualified native server/provider for Apple hardware.

## Deployment, access, and operations

Ship a Docker Compose quick start with API + static UI and an optional inference
worker profile. Persist database, media, model cache and protected configuration in
separate volumes. Pin image/runtime versions; run as an unprivileged user, expose
only required ports, and provide liveness/readiness checks and graceful shutdown.
GPU qualification must execute real inference, not just enumerate the device.
Keep a CPU image usable without GPU runtime libraries.

Provide reverse-proxy HTTPS instructions, base URL configuration, request/upload
limits, and long-lived event/stream timeout guidance. Initial setup creates an
administrator using a one-time bootstrap secret; never ship default credentials.
Browser sessions use secure HttpOnly cookies with CSRF protection. Desktop devices
use revocable scoped tokens stored through OS credential facilities. Pairing codes
are short-lived and cannot grant administrator rights by default.

Multiple users are required in the first server milestone. Administrators create
individual username/password accounts; clients enter the server URL and their own
login information. Implement admin/member roles first. Every user has a private
library by default, scoped by server identity and authenticated user ID. A server
administrator manages accounts and infrastructure; that role alone must not expose
another user's meeting content. Add explicit meeting/group sharing with read/edit
ACLs as a separate slice. Groups, attachments, search results, events, uploads,
jobs and media inherit content access checks; never trust an owner ID from a client.
Include owner fields and authorization tests before adding the first meeting API.
Do not treat all accounts as members of one universally readable meeting library.
Defer multiple organizations and public sharing until separately designed and
tested. Secure accounts and session revocation belong in the MVP.

Back up consistent database state plus referenced media and encryption/secrets
configuration; include restore verification. Keep model caches rebuildable. Add
disk quotas, trash/retention controls, audit records without transcript content,
redacted diagnostics, metrics for queues/latency/GPU memory, and storage alerts.
Upgrade with pre-migration backup and explicit schema compatibility; reverting an
image alone is not a database rollback. Hosting uses server-managed storage by
default; exposing an existing standalone library requires explicit migration.

## Implementation sequence and release gates

| Phase | Deliverable | Required exit evidence |
| --- | --- | --- |
| 0 — extraction and feasibility | Tauri-independent core spike; typed API boundary; schema/package design; Linux CPU/CUDA and browser capture probes | Headless build works; one real asset loads in browser; source timings survive a round trip; hardware/browser limits documented |
| 1 — server library | Docker, authenticated API/UI, persistent storage, media playback, meetings/groups/attachments, basic import/export and backups | Restart/restore works; access isolation and range playback pass; desktop standalone regression suite passes |
| 2 — connected desktop | Server profiles, rail selector, scoped caches, minimal settings, durable resumable completed-meeting uploads | Restart/disconnect/retry creates one intact meeting; source/word/image data preserved; Local excludes remote cache |
| 3 — server processing | Durable post-call stages, provider adapters, model scheduler, CPU/CUDA profiles, idle unload | Actual model fixtures pass; jobs survive UI/server/worker restart; cancellation and GPU contention behave visibly |
| 4 — browser recording | Microphone capture, supported shared audio, incremental ingestion and interruption recovery | Browser/OS permission, codec, long-call, disk/network and tab interruption matrix passes |
| 5 — advanced modes | Experimental remote live STT; tray helper; host-server desktop service | Measured live latency and transcript quality; bounded queues; device security and service lifecycle qualification |

Phases 0–3 are the first desktop-to-server milestone. Phase 4 completes the first
release covering the requested browser recording workflow. Phase 5 is a separate
qualification milestone; avoid holding reliable completed-file uploads hostage
to experimental live streaming.

Regression coverage must include workspace switches during requests, ID collisions,
cross-user access, path traversal/symlinks, corrupt/oversized/partial uploads,
commit-before-ack crashes, duplicate finalization, disk-full, concurrent edits,
expired tokens, unavailable providers, model unload races, and cancellation during
non-preemptible inference. Reuse standalone source/timing/speaker regressions and
run frontend mock groups in isolated Bun invocations. Serialize frontend production
builds with native commands embedding frontend/out. Report synthetic fixtures,
real audio/model execution, physical capture, installed packages and published
artifacts separately. No release number is selected by this plan.

## Code ownership to revisit during implementation

- `frontend/src/services/{configService,recordingService}.ts` and
  `frontend/src/lib/workspace-api.ts`: beginnings of the transport boundary;
  audit direct Tauri calls throughout components, contexts, hooks and utilities.
- `frontend/src/app/settings/page.tsx`, `components/Sidebar/`, and application
  contexts: capabilities, server selector, scope changes and stale-response guards.
- `frontend/src-tauri/src/api/api.rs`, `database/`, `meeting_images.rs` and media
  commands: extract services, path-to-asset mapping, authorization and DTOs.
  Existing hardcoded remote API helpers are not a configurable server product.
- `audio/recording_manager.rs`, `pipeline.rs`, `recording_saver.rs` and
  `incremental_saver.rs`: preserve capture ownership; add finalized package handoff.
- `PostCallJobsContext.tsx` and `PostCallProcessingWorker.tsx`: replace frontend
  orchestration ownership with durable local/server jobs while keeping UI observers.
- Engine/download modules: remove AppHandle dependencies from core lifecycle;
  use explicit configuration, storage roots and an abstract event sink.
- New proposed areas: headless server binary, shared core crate, transport
  contracts, native transfer manager and Docker packaging. Exact paths follow the
  extraction spike; do not duplicate existing engines into a second implementation.

## Useful follow-on features

Prioritize saved server profiles, device management, selected offline downloads,
full-text search, upload scheduling/bandwidth limits, trash/restore, and processing
history with reversible transcript revisions. Add semantic search after embedding
versioning and access filtering are established. Later consider OIDC/SSO, scoped
share links, webhooks, S3-compatible storage, multi-worker scheduling, calendar
integrations, and collaborative notes. Cross-library continuous bidirectional sync
is a separate project with deletion/conflict semantics; it is not implicit in
connecting to a server.

## External constraints checked for this proposal

- [MDN getUserMedia](https://developer.mozilla.org/en-US/docs/Web/API/MediaDevices/getUserMedia): microphone permission and secure-context requirements.
- [MDN getDisplayMedia](https://developer.mozilla.org/en-US/docs/Web/API/MediaDevices/getDisplayMedia) and [screen capture guidance](https://developer.mozilla.org/en-US/docs/Web/API/Screen_Capture_API/Using_Screen_Capture): user selection and browser-dependent shared-audio support.
- [Docker Desktop GPU support](https://docs.docker.com/desktop/features/gpu/): Windows Docker Desktop GPU passthrough uses NVIDIA and its WSL2 backend; do not imply equivalent Docker GPU support on every desktop host.
