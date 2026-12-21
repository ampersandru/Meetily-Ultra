> The separate server workspace described in the initial draft has been replaced
> with the actual desktop components and an API transport. Read
> [SERVER_SHARED_UI.md](SERVER_SHARED_UI.md) for the current architecture,
> audio.cpp/browser-audio fixes, verification and remaining backend parity limits.

# Server and connected-client implementation (draft PR #7)

This draft implements a private multi-user server and connected Windows/macOS/Linux
client paths. It has not been installed or published as a release. Browser and
connected native clients now reuse the desktop workspace; remaining backend
feature gaps are listed in SERVER_SHARED_UI.md.

## Ownership and data flow

- `server/` is an independent Axum/SQLite workspace. `lib.rs` owns sessions,
  accounts and browser CSRF checks; `library.rs` owns private libraries and files;
  `processing.rs` owns persisted jobs/provider configuration; `runtime.rs` owns
  optional model subprocesses. It never opens the desktop library.
- `server-client/src/library.rs` defines shared DTOs. `lib.rs` owns authenticated
  HTTP and experimental live STT; `transfer.rs` owns immutable, checksummed upload
  snapshots and durable offsets. Native bearer credentials remain in memory.
- `frontend/src-tauri/src/server_connection.rs` exposes public session metadata and
  bounded authenticated requests. `server_options.rs` owns helper preferences;
  `server_transfer.rs` pins the destination account at recording start and takes
  post-call snapshots; `server_host.rs` owns the optional bundled server child.
- `frontend/src/components/server/` and `/server` provide login, libraries, groups,
  attachments, transcript playback, notes, summaries, jobs, model settings, user
  administration, password changes and recoverable Trash. This tree bypasses local
  model startup. `server-api.ts` selects browser cookie or native IPC transport.
- `browser-meetings.ts` owns account-scoped IndexedDB chunks. MediaRecorder captures
  microphone and optional browser-selected shared audio separately, plus a mix.
  Capture does not depend on inference. Permission and shared-audio availability
  depend on browser/platform. Interrupted takes remain available for upload.

Every content query is owner-scoped. Administrators manage accounts and model
configuration, but cannot read another account's content. Browser sessions use
HttpOnly SameSite cookies and same-origin CSRF checks; native sessions use bearer
credentials. Both enforce the expected user identity. Password reset/disable
revokes sessions. No sharing ACL or public registration is implemented.

Uploads reserve a manifest, resume acknowledged offsets in 4 MiB chunks, verify
SHA-256/size, and publish only after finalization. Files are named by server UUID,
never client paths. Limits include 8 GiB/file, 512 assets/import, 50 GiB reserved
storage/user. Trash retains bytes and quota until restored; permanent purge is
not implemented. Optimistic revisions prevent stale edits/inference overwrites.

Native recordings keep the existing OS capture backends and source provenance.
Helper mode selects local/server/off live transcription and local/server post-call
transcription. Recording-only/server live modes skip local ASR initialization;
server failure never silently switches engines. Final audio upload is authoritative.
The existing post-call worker hands remote processing to the durable native spool.
A queued snapshot stays tied to its original address/account; login changes cannot
redirect it. Originals remain local unless per-recording verified-transfer cleanup is explicitly enabled. Upload retries are bounded; users can retry
and remove verified uploaded staging copies. The spool admits at most 200 packages
and 50 GiB. A snapshot is a copy, not continuous bidirectional synchronization.

Local/Server appears above Settings. Local disables helper routing and shows only
local content; server browsing never merges libraries. Helper settings retain
General, Recording, Transcription, Search, Meeting detection, Labs and About. Existing standalone
preferences/onboarding are retained. General can start a separate loopback server
using a bundled sidecar and separate data directory; shutdown is graceful then
bounded. Platform packages include the sidecar and generated static server UI.

## Processing and deployment

Administrators configure STT, summary, embeddings and TTS endpoints. Protocols are
OpenAI-compatible, Ollama, audio.cpp and whisper.cpp as applicable. Saving a provider selects
that task's default. API keys are redacted; changing destination does not carry a
secret to the new URL. Jobs snapshot configuration, persist through restart, run
one at a time, retain earlier transcript/content revisions and support cancellation.
Automatic remote transcription can chain a configured summary provider. Transcript
source offsets/text are preserved; microphone provenance does not identify other
speakers. Embeddings are retained with model identity; semantic-search UI is pending.

Optional managed local runtimes require operator-supplied compatible binaries:
`MEETILY_OLLAMA_BIN`, or `MEETILY_WHISPER_BIN` and `MEETILY_WHISPER_MODEL`.
Endpoints must be explicit loopback ports. Runtime leases prevent unloading during
inference; idle timeout and manual unload kill/reap owned children. CPU/GPU support
comes from the chosen runtime/build and must be qualified on the host. The default
image does not bundle inference binaries, model weights or a GPU toolchain. External
compatible endpoints can run on server hardware independently of this container.
Native live remote STT uses bounded WAV requests with a shared inference permit,
timeout and busy response; real latency/accuracy qualification remains pending.

`server/Dockerfile` builds the static frontend and headless API; `/data` is durable
and `/web` is read-only application content. Use `server/compose.yaml`, create the
bootstrap password file described in SERVER_AUTH_FOUNDATION.md, and run
`docker compose -f server/compose.yaml up --build -d`. Put HTTPS in front of the
loopback published port; set `MEETILY_PUBLIC_ORIGIN` to the exact public origin
behind a reverse proxy. Back up the whole data directory while the server is
stopped (SQLite plus media), then verify restoration before relying on backups.
No automated backup/restore administration UI exists yet.

## Verification and remaining draft scope

Windows local checks: server integration tests use synthetic files/temporary SQLite,
including cross-account denial, resumable uploads, revisions, range serving, browser
CSRF, provider jobs and account management. A synthetic subprocess tests lease/idle
cleanup. Browser persistence tests use synthetic Blob/IndexedDB data, including
restart/resume and account isolation. The isolated frontend suite, production static
build, TypeScript check and Windows native CUDA `cargo check` have passed during
this work. These are compile/fixture results, not installed-client qualification.
Browser UI smoke covered login, private library, settings and logout only.

Still required before removing draft status:

- CI/container build, restart and restore qualification on the final commit; native
  Windows/macOS package builds, install/sign-in and real selected-app capture tests.
- Real browser mic/shared-audio capture and interrupted capture recovery tests on
  supported browsers, and actual remote live transcription latency tests.
- Actual CPU/GPU runtime/model tests, memory/unload verification, and an optional
  GPU deployment profile with documented compatible runtime images.
- Full desktop editing/contacts/action-items/search parity in the server workspace,
  server diarization, browser live captions and semantic retrieval workflows.
- Secure optional remembered credentials, cache eviction (downloaded native media
  currently remains cached), storage/purge administration and production backup tools.
- End-to-end tray/meeting-detection navigation qualification while the server
  workspace is active, plus post-call handoff recovery across application exit.

The initial slice used no audio/model fixtures. The shared-UI correction additionally
verified generated speech through the actual audio.cpp Nano endpoint, as recorded
in SERVER_SHARED_UI.md. No macOS runtime was exercised locally, no installer was
installed, and no GitHub release/version increment accompanies this change. Keep this PR draft until these qualification gaps are resolved.

## Shared UI follow-up phase

The connected-client follow-up merges PR #6 and adds the desktop theme picker to
browser settings, browser playback/transcript display Labs, native helper Cohere
post-call/vocabulary settings and local Cohere Labs access. Server AI models have
validated audio.cpp chunk/timestamp/transcript options. Summary readiness checks
and meeting indexing use the selected server executor; pending capture IDs cannot
invoke the local LLM with server placeholder configuration. Authenticated members
can see task/model/protocol without provider secrets or addresses.

Native server audio uses exact cached-file authorization, raw paths for waveform
consumers and one bounded PCM decode retry for incompatible media. Verified upload
cleanup is opt-in, pinned before transfer, checks remote assets and current local
ownership, retains local text/shared files and releases uploaded spool media while
keeping the durable remote-ID receipt. See SERVER_SHARED_UI.md and
MEETING_FILE_DELETION.md for interfaces, tests and remaining limits. Neither the
running installed Test client nor the Unraid deployment is updated merely by
merging this source change. Rebuild both to qualify this phase end to end.

The next workspace slice is [SERVER_WORKSPACE_PARITY.md](SERVER_WORKSPACE_PARITY.md).
It adds owner-scoped contacts/templates/preferences, keyword Ask AI/search,
plain-text attachment operations, read-only MCP, protected remembered sessions,
post-call summary ownership fixes and connected native Local AI inventory. Native
Nemotron naming still reads local WeSpeaker profiles; server profile synchronization
and remote voice inference are not implemented. Its verification/remaining limits
supersede the earlier missing-feature and memory-only-session statements above.

## Saved-library migration and audio maintenance

See [MEETING_MIGRATION_AND_COMPRESSION.md](MEETING_MIGRATION_AND_COMPRESSION.md)
for the native migration queue, revision-checked server replacement, verified
cleanup, per-account/device Opus settings, durable encoding/recovery, compressed
transfer receipts and the new search/preview contracts. These source changes need
both components rebuilt; PR7 remains draft pending the acceptance checks there.
