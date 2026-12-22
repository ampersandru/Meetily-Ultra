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
