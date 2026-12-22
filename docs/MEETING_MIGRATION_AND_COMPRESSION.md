# Meeting migration, media previews and Opus maintenance

This note owns the PR7 migration/compression slice. Source implementation and
synthetic qualification are separate from user acceptance, installing a Test
installer, deploying the server, or publishing a release. Both server and client
must be rebuilt for the new routes; PR7 remains a draft.

## Migration ownership and interfaces

General Settings → Meeting Migration is native-only. Switching to a server library
with local meetings offers this section once per destination/account. The default
keeps local data. A separate confirmation enables removal after verification.
Options include transcript reindexing on the server and automatically skipping
conflicts. Otherwise conflicts offer merge, skip or decide later; subsequent
queued meetings continue. Prompts are suppressed during capture.

`meeting_migration.rs` owns a SQLite queue keyed by destination scope and local
meeting ID, independent of the ordinary recording transfer spool. Tauri commands
`get_meetily_migration`, `start_meetily_migration` and
`control_meetily_migration` always retain native ownership while connected. The
queue survives restarts, pauses queued entries, retries failures and resumes only
with the original server/account. Settings and credentials are not part of the
uploaded package. The current queue explicitly rejects libraries over 10,000
meetings rather than silently truncating them.

`server_transfer::migration_snapshot` reads saved meeting content in a SQLite
transaction: transcript text/times/provenance, latest summary, notes, action items,
marks and public contact links. It exports group names, meeting media, screenshots,
meeting attachments, and saved translation JSON. Translation files are capped at
64 files / 2 MiB each; invalid or oversized inputs stop that meeting visibly.
Snapshot signatures include saved rows and translation-file inventory. Immutable
staging copies and SHA-256 receipts bind each source file to the upload.
`server_transfer::PREPARE` serializes file snapshotting with local compression.

`POST /api/v1/migrations/probe` checks only the signed-in account for an existing
recording ID, original migration source ID, or identical title/creation time.
Overwrite uses a fresh upload generation and an expected target revision.
`server/migration.rs::finish` atomically verifies complete assets, moves the old
meeting to Trash, and finalizes the replacement. A revision conflict retains the
old meeting. A durable replacement receipt makes finalization retries idempotent.
Migrated summaries/transcripts are not fed into recording automation on upload or
startup; optional transcript indexing is admitted explicitly by the client.

Cleanup is a separate final phase. The client re-reads the finalized server asset
receipts, then requires unchanged local database signatures and exact file hashes.
Only regular, unchanged transferred files in an approved, nonshared meeting folder
or its UUID-owned managed attachment storage are eligible. Redirected/external,
shared, changed and untransferred files remain. Database deletion commits before
file removal, with another file check before removal. Groups, contacts, private
notes, model files and device settings remain local. Any uncertainty retains data
and reports a warning; cleanup can leave files after a database removal if an
external edit or I/O failure happens during the final phase.

Completed migration staging payloads and receipts are released after the durable
completion checkpoint, so the underlying 200-transfer staging ceiling does not
limit a long sequential migration. Failed staged generations remain available for
retry; automatic garbage collection of abandoned conflict generations is still
open. Preflight conflicts reserve no upload payload. Group-owned attachments and compatible aggregate speaker profiles now have explicit
inclusion options, described in [the settings/maintenance follow-up](SERVER_MAINTENANCE_AND_SETTINGS.md).
Private contact notes and custom local group layouts are not copied.

## Settings view ownership

Browser `SharedServerLayout` replaces `/settings` children with `ServerSettings`.
An authenticated native desktop uses `app/settings/page.tsx` with its connected
library branch. Both General views compose the shared compression and native-only
migration components. Changing the unused browser page chunk alone does not change
the rendered browser controls; this caused the aaee8415 visibility regression.
`server-general-compression.test.tsx` renders the real browser settings view and
verifies preference writes and explicit bulk confirmation. Both renderers are
updated in the [settings/maintenance follow-up](SERVER_MAINTENANCE_AND_SETTINGS.md).

## Opus settings and lifecycle

General Settings → Audio compression provides separate **This computer** and
**Connected server** destinations on desktop; browser settings use the server.
Server preferences belong to the signed-in account and are read through the API,
not copied into device preferences. Automatic compression is off by default.
Choose 16–256 kbps total bitrate and mono/stereo. The bulk action has a separate
confirmation and uses the selected settings even when automatic compression is
disabled. Enabling automation alone never sweeps historical meetings. A bulk queue
supports up to 10,000 meetings and snapshots its options at admission.

`server-client/audio_compression.rs` shares FFmpeg/libopus execution and receipt
verification. Encoding runs on CPU, with one encoder thread, outside capture and
inference locks. It requires a fresh output, checks source hashes before/after,
fully decodes the result, verifies Opus channels and duration (150 ms tolerance),
flushes the output and accepts only a smaller file. Failed or larger outputs keep
the original. Opus is lossy; replacement cannot restore the original quality.
Already-Opus tracks are skipped to avoid repeated lossy generations. Video media
are kept; this does not re-encode video or arbitrary audio attachments.

Native `audio_compression.rs` owns a persisted job/settings table and a background
worker. Recording handoff and completed imports admit automatic jobs; a 60-second
grace and native blockers wait for capture, retranscription, imports, summary
processing, manual voice learning, migrations and required verified transfers.
Delete-after-upload recordings skip unnecessary automatic local compression.
Explicit bulk jobs have no grace but retain the same blockers. The app-wide native
worker owns encoding/install side effects after the invoking view closes.

Native installation journals the receipt before an atomic file rename, updates
known recording metadata paths, then removes only an unchanged original. Interrupted
jobs resume their journal; bulk retry of a failed journal resumes that receipt.
Saved microphone/system track lookup accepts `.ogg` while preserving their source
identity. New capture still writes its normal format. Transcripts, labels and
recording-relative timestamps are not rewritten by compression.

Server `audio_compression.rs` owns per-account preferences and durable jobs:

- GET/PUT `/api/v1/audio-compression/settings`
- GET/POST `/api/v1/audio-compression/jobs` (list/bulk admission)
- POST `/api/v1/audio-compression/clear` (terminal history only)

Finalized uploads and completed processing admit automatic work. The worker waits
for processing/attachment jobs, claims one job, encodes outside the storage lock,
then rechecks identity/hash/activity under the lock. Its journal/backup protects
the file swap and database hash/name update. Startup recovery restores the original
if the database commit did not happen, or retains Opus and retires its backup if
it did. A mismatched journal fails that job and retains files; it does not silently
replace media. Optional admission failures do not turn a successful upload or
inference into a failure. FFmpeg is required (`MEETILY_FFMPEG_BIN` can override it).

Server compression provenance binds the original uploaded hash/size to the current
Opus hash/size. Resuming an immutable client upload, regular transfer cleanup or verifying a migration can
accept this explicit receipt after server compression, without reuploading or
mistaking a lossy server copy for the original bytes. Activity incorporates
migration and both compression queues in its existing box; maintenance job
pause/cancel controls are not currently exposed. A process interruption can leave
an unjournaled temporary encoding file; original media remain intact.

## Search and preview contracts

Server keyword scoring matches displayed transcript evidence, not the meeting title
repeated onto every turn. Titles score as meeting hits. In-meeting search scopes
include transcript/attachment/image/video evidence and do not include unrelated
meeting/summary/notes cards. Ungrouped meetings are included by default, as on
standalone desktop. Shared semantic ranking/calibration is unchanged.

Image/video attachment DTOs use native media categories instead of extensions, so
the existing shared attachment panel renders image/video previews. Global search
renders attachment and frame thumbnails. Frame preview identity is shared by
search, index details and the preview route, including legacy OCR frame locations.
A client queue permits two simultaneous preview loads, bounds waiting/caching,
deduplicates requests, retries transient busy responses and keys caches by account.
Browser document titles use `Meetily Ultra - username` on login/navigation/switch.
Native installer/window Test identity remains separate.

## Qualification and remaining acceptance

Regression coverage includes private revision-checked replacement, incomplete
asset refusal and idempotent finalization; keyword evidence/title separation;
private validated compression defaults/admission; transport routing/media DTOs;
and bounded preview work. Native fixtures cover note-sensitive signatures,
account queue isolation, snapshot marks/contact exports, idempotent Opus install,
changed-source refusal and saved-source lookup. Explicitly enabled FFmpeg fixtures
use generated four-second sine waves, not private recordings or model inference.
Server fixtures exercise mono/stereo encoding, full verification, failed encoder
retention, database/file swap recovery and client upload resumption after Opus.

Current qualification: 115 isolated frontend files, 33 transport tests
in their own invocation, TypeScript and the production shared web export passed.
The full default server suite passed 91 tests; the added frame-identity regression
and the explicitly enabled server FFmpeg/HTTP-resume fixture also passed. Shared
client unit tests and all eight Windows portability-policy tests passed. Native
fixtures are run with the test-only packaging-resource override and a verified
Common Controls manifest; that configuration does not build an installer.

Real Windows/browser acceptance remains necessary: older libraries and large
migrations, conflict decisions while other entries progress, retain/delete choices,
restarts/disk-full recovery, account switches, playback/seeking and subsequent
retranscription/voice learning after compression. macOS/Linux capture and native
cleanup, Unraid filesystems and large heterogeneous audio have not been qualified
by these synthetic Windows fixtures. No installation, server deployment or public
release is implied by a successful local test/build.

## Meeting maintenance and settings follow-up

[SERVER_MAINTENANCE_AND_SETTINGS.md](SERVER_MAINTENANCE_AND_SETTINGS.md) owns
per-meeting/batch compression, action status/size reporting, decoded duration
fallback, Activity ordering/MB units, migration inclusion options, Remote AI
endpoint/default management and administrator account policy. These are source
changes requiring server and desktop rebuilds; they do not deploy themselves.

The latest merge, missing-source and independent STT routing contracts are recorded in [SERVER_MAINTENANCE_AND_SETTINGS.md](SERVER_MAINTENANCE_AND_SETTINGS.md).
