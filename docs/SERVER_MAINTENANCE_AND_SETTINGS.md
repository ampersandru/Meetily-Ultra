# Server maintenance, settings ownership and administrative policy

This PR7 follow-up updates both browser `ServerSettings` and native
`app/settings/page.tsx`. Implementation, synthetic checks, installed software,
server deployment and publication are separate states. No release bump is made.

## Settings ownership and ordering

General begins with account storage on a server library, or a bounded asynchronous
local storage scan in Local mode, followed by Theme and Your Name. Native Local
mode inserts Host a server after the name; connected mode omits hosting. Migration
and audio compression are the final two boxes, with compression last (the later
of the two requested "last box" placements). Native local usage counts app data
and configured recordings without counting overlapping roots twice. Child links
are not followed; errors and bounded scan limits report incomplete counts.

"Use this device as a server helper" is removed. Connected native Transcription
settings expose Local/Server choices for live and post-call transcription, plus
the existing Off option for live capture. These persist the existing native
`server_options` contract; choosing a server library enables its transfer ownership.
Capturing and recording devices remain local. Browser capture uses server STT.

Remote AI appears above Local AI. It lists provider ID, model and function; Add
endpoint opens its editor and selecting an entry opens editing/deletion. Model
discovery, manual names, compatible protocols, API keys and idle runtime settings
retain the established server provider implementation. Credentials stay on the
server and blank edit keys preserve them only at the unchanged address/protocol.
Each provider entry has one function; the same URL can be used under multiple
provider IDs for different models/functions. The main transcription, summaries,
indexing, TTS and voice settings select from matching configured providers.
Endpoint management and shared server task defaults remain admin-controlled;
members see the configured selections. Standalone Local provider settings retain
their existing task-specific configuration.

- PUT `/api/v1/model-defaults/{kind}` validates that the provider supports that task.
- DELETE `/api/v1/providers/{id}` removes it and its default pointer. Already queued
  jobs retain their immutable provider snapshot; deleting an endpoint does not
  remove downloaded models, voice profiles or previously generated content.

The built-in WeSpeaker download/CPU status stays in Voice profiles, with a default
endpoint picker there. Its editor is centralized in Remote AI rather than duplicated
in the voice/Labs settings.

## Meeting status and compression admission

GET `/api/v1/meetings/{id}/status` requires ownership before reading durable action
jobs or file metadata. It reports AI title, transcription, summary, action items,
embedding, voice matching, TTS and compression with their latest job status/error
and saved-result presence. The popup places Run/Redo next to each action; active
processing jobs retain cancellation and prior content revision restore controls.
Action admission fetches the latest meeting revision rather than a stale popup prop.

AI-title actions from this popup are durable processing jobs using a pinned summary
provider with a title-only request. They retain the inference/runtime owners and
revision checks, and preserve the existing summary/action items. The old direct
title endpoint remains compatible for existing clients.

POST `/api/v1/meetings/{id}/compress` verifies the owner and finalized meeting,
admits or reuses one active compression job and snapshots that account's Opus
settings. Server batch options add `compress` after the other processing stages;
the coordinator follows its durable compression child through completion/failure.
Native batch compression admits native-owned jobs shown separately in Activity.
It does not re-encode video or repeatedly compress already-Opus audio.

Logical size includes reserved media bytes, current serialized meeting content,
retained revisions, attachment index text/passages/vectors and the normalized
meeting vector record. Breakdown rows distinguish audio tracks, video, attachments,
metadata, indexes and history; file rows retain names/sizes. Database/filesystem
overhead and disposable decoded/frame caches are excluded. These logical totals
are distinct from the account quota's reserved-media accounting.

## Activity and audio duration qualification

Activity sorts running/cancelling work first, queued work next, then paused/history,
without losing stable order within a status tier. Queued jobs have no progress
bar; running work keeps its measured/indeterminate bar. Unsupported maintenance
pause/cancel controls are hidden. Saved-byte values use decimal MB (for example,
40,213,449 bytes becomes 40.21 MB).

FFmpeg's container header can report `Duration: N/A` for streamed WebM. The shared
Opus verifier now falls back to full audio decode progress and reads positive
`out_time_us` timestamps (microseconds -> seconds). It never substitutes transcript
length or an estimate from file size. Decode uses a bounded worker/time budget;
invalid or empty media produces a clearer error and retains the original. A short
meeting alone is not evidence that compression must fail.

Explicit generated fixtures cover streaming WebM with no header duration, a 20 ms
WAV and invalid audio. The live server's retained job list contained no duration
failures at diagnosis time, so the screenshot's original files were not identified
or modified. These fixtures establish format behavior, not the validity of an
unavailable historical recording.

## Migration inclusions

A persisted `MigrationOptions` record adds groups, attachments and voice profiles.
Old queue entries deserialize with their former groups/attachments behavior and
voice migration off. Explicitly starting a new migration queues a durable library
extras entry, independent of a meeting view and pinned to the destination account.

- Groups include empty groups and descriptive metadata. Existing same-name server
  groups are reused; their metadata is retained. Group-owned attachments use the
  resumable authenticated file path with their AI inclusion flag set before final
  auto-index admission. Group files remain local, including with meeting cleanup on.
- Meeting attachments/screenshots can be excluded. If excluding files would make
  verified cleanup lose local attachment metadata, that local meeting is retained
  with a visible warning. Audio/transcripts/notes/summary/marks/translations keep
  the existing verified snapshot path.
- Voice migration is explicitly opt-in because profiles contain biometric vectors.
  The aggregate file is exported once on a blocking worker, including when local
  recognition is disabled. Explicit public contact names resolve within the same
  account; ambiguous duplicate names stop for review. Existing server voice
  embeddings are kept; concurrent updates use document revisions. No private
  contact notes, per-recording voice shares or identity guesses from speaker
  numbers are transferred. Local groups, contacts and profile files are retained.

Custom native group dashboard layouts/private default layouts are still separate
from this descriptive-group migration. Large group/contact catalogs retain the
existing API list limits and need additional paging qualification.

## Administrator account policy

Admin is a distinct section, visible only to administrators. Create User is at the
upper left and reveals username/password, role, optional quota and required
compression fields. User creation stores the account and initial policy in one
transaction. Selecting an account exposes role/password reset, storage policy and
enable/disable actions. Passwords are cleared from the form after use and never
persisted in WebView storage. Existing server password hashing/validation is reused.

The existing storage policy route now includes `require_compression`, backed by
`user_compression_policy`. Administrator updates serialize with storage reservation
and commit quota/compression policy atomically. Required automatic compression is
enforced in effective settings and admission, including rejection of attempts to
disable it through the generic preferences route. It applies after new processing;
existing library audio still needs an explicit bulk request. Lowering quotas does
not delete files; already reserved uploads can finish. Generated narration also
uses the account quota instead of a hard-coded 50 GiB limit.

PUT `/api/v1/users/{id}/role` requires admin, blocks self-demotion and revokes changed
users' sessions. Existing password reset routes also revoke sessions. Account policy
and model-management endpoints reject members; meeting status/compression remain
private to the authenticated meeting owner. Rebuild both components before testing
new controls against the new routes.

## Verification and remaining acceptance

Tests cover actual General/category rendering, account-scoped save/bulk confirmation,
endpoint editor/discovery, status sizes/action admission/cancellation/history, Activity
ordering/queued bars/MB units, compression-only batches and conditional user creation.
Server tests cover policy creation/limits, member authorization, generic-preference
bypass refusal, provider/task validation/deletion, meeting ownership, batch admission
and a real localhost title job preserving its summary. Native checks cover migration
queue compatibility, snapshot/cleanup guards, local storage root overlap and batches.
The Opus tests use generated audio; no private recordings or downloaded models are
part of these fixtures. Native tests use the test-only resource override and prepared
Common Controls manifest; that configuration is not an installer.

Current source qualification passed 119 isolated frontend test files, TypeScript,
the production shared web export, 95 default server tests and ten targeted native
Windows CPU tests. The streamed/short/invalid audio fixture was explicitly enabled
and passed with the bundled FFmpeg. These are synthetic/local checks, not a claim
that the updated app is installed or the server has been redeployed.

Acceptance still needs the rebuilt Windows client and deployed Docker web/server:
real library/group/profile migration, later matching, required-compression uploads,
large mixed files, quota/disk-full recovery and two-client/account switching. Model
accuracy, physical capture and macOS/Linux migration cleanup remain unqualified by
these synthetic Windows checks. Per-account private endpoint catalogs and a unified
standalone Local endpoint catalog are not introduced by this shared server catalog.

## Endpoint and user editor follow-up

Task dropdowns use separate spaced labels and rounded bordered controls. Browser
settings navigation writes the active category to the URL, so returning to Remote
AI works after changing categories instead of retaining a stale remote query.
Endpoint/user edit forms render directly beneath the selected row; user policy,
role and optional password changes share bottom Save/Cancel controls.

Provider edits accept optional `previous_id`. Renaming checks for collisions under
the catalog lock, preserves credentials only for an unchanged address/protocol,
and atomically updates provider JSON and defaults. Queued job snapshots are not
rewritten. Endpoint discovery uses the original identity to access its saved key.

DELETE `/api/v1/users/{id}` is administrator-only and prevents self-deletion. It
revokes sessions, disables access and records a durable tombstone, excluding the
account from the list and preventing re-enable. Owned files and the reserved
username remain for recovery; the UI confirmation states this retention. This is
account removal, not a filesystem purge. Existing enable/disable routes remain
compatible for accounts without tombstones. Policy/role/password saves use their
existing separate API transactions, so a later failure may leave earlier fields
saved and is displayed for retry.

Targeted editor tests cover inline placement, rename payload, combined policy
save and removal. Server tests cover rename/default/key preservation, collisions,
changed-address key isolation, deletion authorization, session revocation and
re-enable rejection. The local CUDA package now uses the original production
identity and production `paths.rs` (`data` beside the executable, otherwise the
OS Meetily Ultra directory), without Test identity/data overrides. No existing
library is copied or deleted while building.

Qualification for this follow-up: 97 default server tests passed (9 opt-in tests remained ignored); 12 targeted frontend tests in five isolated files, TypeScript, and the production shared web export passed. A navigation regression covers leaving Remote AI and returning through the task management links. No live account deletion or private media was used.

## Migration and settings parity follow-up

Group action-list projection normalizes native snake_case fields into the same
camelCase contract as a meeting view, then resolves display names through the
signed-in account's current contacts. Generated-owner checks still run before
name projection; no speaker-number or cross-account identity inference is added.

The rail keeps all meetings in the workspace/library but displays the newest 50
by default. Its filter menu persists device choices of 25/50/100/200/500/all;
selection/grouping applies to this displayed slice. All Meetings remains complete.
Activity starts closed, opens compact when work arrives and closes its left box
when active work ends; history remains reachable through its button. Expanded
and compact Close controls use larger bottom-left targets. Migration conflicts
remain paused queue rows with a Review action and a global dialog mounted in the
rail, suppressed during capture. They no longer depend on opening General.

Merge is explicit and revision-checked. It uploads/verifies a fresh generation,
preserves server rows on ID conflicts, combines transcript rows/array notes/actions/
annotations/contact links, retains alternate scalar notes/summary in recovery
metadata, and carries verified prior assets forward. Immutable blobs use hard
links where supported, otherwise copies. The previous meeting/assets remain in
Trash. Extra media counts toward quota; failure retains original data. Index
metadata is invalidated and optional migration indexing can rebuild it. A failed
filesystem/database transaction can leave an unreferenced blob for future GC;
existing abandoned-generation cleanup remains open. Scalar alternate notes and
summaries are preserved for recovery rather than automatically concatenated into
an incompatible notes-document structure.

Extras copy now continues after individual attachment/profile failures and reports
bounded errors naming the affected file/group/profile. Already completed objects
remain idempotent on retry. Internal server errors are logged to container stderr;
client-visible API errors remain redacted. The historical generic HTTP 500 was
not reproduced during live reservation/chunk/selection/finalization checks using
a one-byte generated fixture (cleaned up afterward). Local groups were present remotely. Inspection found missing owner-managed
group attachment paths, while legacy group files had matching remote receipts. Missing files
require the original folders/backup; migration must not invent replacement content.
The explicitly opted-in profile migration was repaired live: Missing profiles
were copied with revision checks and existing corresponding voices were kept.
Synthetic checks used generated data. Attachment finalization follows the account’s existing automatic-indexing policy.

Native client options add optional live_provider/post_provider IDs. Live capture
pins its ID into its provider worker and the bounded upload header; post-call
pins its ID into the recording target and transfer metadata. Server admission
validates task through provider lookup and snapshots the selected configuration.
Browser users save independent account live/post selections in stt-routing.
Empty selections use server defaults; selected failures never switch engines.
Source/STT pickers share the Transcription processing box, with model choices
below the live/post source only when Server is selected.

Transcript display groups Guest hiding, Clean Transcript and continuous-line
limits. Optional downloads remove the Recommended badge and render Cohere Nano/
Full rows inline without quantization controls (the transcription selection UI
retains its full model controls). Server voice names are removed from Labs.
Settings category scrollers remount at the top on category changes.

Native Local AI ends with Local Models, including managed STT/LLM, embedding/
projector and Nemotron assets, with deletion via existing guarded native commands.
Loaded/recording assets require unloading first; fixed managed paths and native
lifecycle checks remain authoritative. Local storage uses one bounded traversal
and disjoint App Data/Models/Recordings totals, without overlapping-root doubles.

The catalog is named AI endpoints; the indexing category is Embedding Model.
Connected native settings also expose the released local summary/download and
EmbeddingGemma 2/endpoint configuration using native device ownership, explicitly
scoped to the computer's local library. Merely opening these controls never
changes server task defaults. Running saved server-library summary/embedding jobs
on the connected computer is **not implemented** by these configuration panels;
server-library inference remains server-owned. That requires a durable client
execution/commit protocol and embedding-model compatibility checks, not routing a
server meeting ID into the local database. Keep this limitation visible in PR7.

After the user restored the group folders, all restored local attachment records matched
complete server SHA-256/size receipts; no additional file bytes were uploaded.
Only the failed, destination-matched extras entry was retried, preserving its
options and all local files. The running native worker completed it (`done`, no
error). Legacy source-container names now carry their original display filenames
through the native group uploader. This verification does not claim that the
historical SQLite error was reproduced.

A reproduced structural failure path is fixed: an optional auto-index admission
error after blob verification used to propagate HTTP 500 to migration. Finalize
now keeps the committed receipt successful, logs the indexing failure and records
a failed indexing job when storage permits. Generated SQL-trigger fault injection
confirms later Index/finalization retry admits work without retransferring bytes.
Merge also snapshots incoming content into revision history, remaps imported marks
against preserved server edits, carries AI selection onto cloned assets, and
queues their indexing after releasing the storage owner. Old source revisions and
Trash preserve conflicting edits rather than discarding them during local cleanup.

Continuous-line display limits now join the account preference patch/refresh and
local-library backup/restore paths, with bounded JSON and integer validation.

Final qualification: all 121 isolated frontend test files, TypeScript, production
shared web export, 102 default server tests (9 opt-in ignored), two shared-client
unit tests, and four targeted Windows CPU native tests passed. Native compilation
used the test-only packaging override and Common Controls manifest. Tests use
synthetic text, a generated WAV transport and forced indexing admission failure;
physical capture, local LLM/embedding inference and cross-platform runtime behavior
were not exercised. The live profile transfer and receipt comparison are separate
from model-accuracy qualification. No private data or diagnostics are committed.


## Desktop model-source settings (December 22 follow-up)

Standalone native Summary / Ask AI and Embedding Model settings now start with a
single `DeviceModelSource` selector. `Run on this computer` reveals the released
built-in model manager (including its existing downloads/activation lifecycle) or
EmbeddingGemma controls. Endpoint forms are centralized in AI Endpoints. A private
SQLite device catalog imports existing Custom OpenAI / Ollama summary and remote
embedding configuration once; editing the catalog and choosing a task are separate
operations. Selected endpoint edits reapply native runtime configuration, selected
endpoints cannot be deleted, and capture blocks processing-configuration changes.
Legacy summary providers retain their existing runtime configuration until the user
chooses a supported endpoint or built-in model. Keys are redacted from catalog
responses; discovery uses the native HTTP client with a timeout and no redirects.

Browser model selectors continue to show added server endpoints only. The built-in
server WeSpeaker runtime remains in Voice Profiles and is excluded from the AI
Endpoints catalog. Local AI renders Local stack, MCP, then Local Models. Account
storage adds disjoint recordings, attachment and other-file reservation categories,
scoped through the existing meeting/group owner join. These are logical account
file reservations, not server-wide physical model/database usage.

See Desktop execution of saved meeting jobs below for the worker protocol.
Local Ask AI on a connected library is still open.

Coverage: native catalog validation and isolated task choices, source-selector
activation/failure behavior, hidden built-in endpoint rows, and server account
storage categories across upload, Trash and a second account. These fixtures do
not perform real LLM/embedding inference or assert GPU execution.

Qualification for this follow-up: 122 isolated frontend test files passed, followed
by the updated source-selection tests (including active-endpoint consumer refresh)
and TypeScript. Three native CPU tests passed using a generated SQLite database;
they verify one-time import, runtime selection, rename/key retention, redacted
responses, reserved IDs and selected-endpoint deletion protection. The server
storage integration fixture passed for pending/complete files, Trash, groups and
account isolation. The shared production web export passed. No real model
inference, installer installation, server deployment or public release was done.


## 0.5.0 desktop settings follow-up

The connected desktop now uses the task selector itself for `Run on this computer`
and server endpoints, without a second collapsed local-library panel. A native
choice is stored per server/account scope; local choice reveals summary downloads
or EmbeddingGemma settings immediately, remote choice unmounts those controls.
The server browser continues to show added endpoints only. Endpoint identities
are prefixed in native selector state so an endpoint named `local` cannot collide
with the local execution option. Members can configure their device and return
to the shared default without changing administrator-managed defaults.

### Desktop execution of saved meeting jobs

The connected desktop intercepts explicit summary/index jobs and semantic or
hybrid searches before dispatch. The browser and automatic server pipeline
still use server defaults. Ask AI, title-only, translation, attachment indexing,
and library-wide reindex still need endpoints. The device does not insert
server meetings into the local library.

The server persists desktop jobs in processing_jobs. A UUID stored in the
desktop database per server/account identifies the worker. The normal server
worker excludes these jobs. The desktop starts one application-owned worker
that wakes on admission and periodically checks for resumable work after
restart or disconnect. It defers starting new jobs during capture. Changing
accounts prevents publishing to another library. Closing the desktop pauses
progress until the original installation reconnects. Canceling prevents
commit even if an active native inference call finishes.

The desktop-jobs endpoint snapshots the revision and summary preferences.
The server reconstructs speaker attribution and passages from the owned
meeting. Only results for a running job with matching owner, device, ID and
revision can update the meeting. Revision history, content and completion
commit together. Model selection is read on execution. Changing the task to
remote before it runs fails the local task without a remote retry.

Local semantic retrieval uses the SHA-256 of the GGUF file, the EmbeddingGemma
input format version and 768-dimensional vectors. A 128-passage cap applies.
One active meeting index is stored, so switching between server and device
spaces requires reindexing. Search rejects incompatible spaces even when the
dimensions coincide. Device search cannot compare server-only attachment
vectors. The native worker caches file hashes by path, size and modification
time. Real-model quality, model switching with two devices, and interruption
during long GPU jobs still need installed acceptance.

### Queue, retrieval and recovery

The server inference worker rotates owners and keeps per-owner FIFO order.
Other queues are scheduled separately. The search scan uses four-row keyset
pages and stops at 1,000 meetings, 128 MiB of meeting JSON or the candidate
limit. A single meeting still has an 8 MiB read limit. Tests cover an older
keyword hit after more than 8 MiB of equal-date records and owner isolation.

Native transfers publish their initial checkpoint with the staged directory.
Verified history no longer consumes pending slots. Retained media still counts
toward the 50 GiB spool budget. Failed preparation and canceled downloads clean
up temporary files on normal unwinding. A hard kill can leave older abandoned
generations and requires separate reconciliation. Tests cover 201 historical
receipts, concurrent duplicate admission, and failure after copying one file.

Connected transcription now reveals its existing live/post model controls only
for the stages selected as local, with optional downloads visible when either
stage is local. Transcript display preferences stay visible regardless of model
location. The shared Whisper download manager stays available for live-only local
mode and saves the live model without changing an off-device post-call choice.
UI fixtures cover inline local/endpoint switching, browser exclusion, and separate
live/post local visibility. Package/Tauri/native Cargo versions and the Cargo lock
entry are 0.5.0. Public latest was v0.4.4 when checked; this does not create or
publish a 0.5.0 release. Installer builds are qualified separately.

Qualification: all 124 isolated frontend test files, targeted native CPU tests
(five catalog/choice/dispatch tests), TypeScript and production shared web export
passed. Native fixtures use generated SQLite data; no physical capture, real
LLM/embedding inference or GPU accuracy test ran. See the desktop execution section for current worker coverage.

### Beta qualification for the connected worker

- The server worker test uses a temporary SQLite database and synthetic results.
  It checks replay, account and device separation, revision conflicts and
  rejected dimensions. The retrieval test checks matching and mismatched model
  fingerprints at the same vector width. The server worker fairness test uses
  deliberately invalid providers so it performs no external inference.
- The installed Windows llama-helper and EmbeddingGemma 2 Q8_0 returned three
  normalized 768-element vectors for synthetic text. The kitten query scored
  0.682 against the cat passage and 0.548 against shipping. This exercises the
  helper protocol only. The new desktop was compile-checked in CPU mode.
- Synthetic FFmpeg checks covered short and unknown durations, browser WebM,
  interrupted Opus swaps and the voice pipe. Synthetic voice enrollment used
  a mock embedding endpoint. No speaker identification accuracy is implied.
- Before beta, run a packaged desktop with an installed summary model and
  embedding model against the updated server. Test switching libraries during
  inference, canceling a job, restarting both processes, editing mid-generation
  and searching after changing the model. Confirm server automation remains
  independently configured and inspect any partial coverage on long meetings.
