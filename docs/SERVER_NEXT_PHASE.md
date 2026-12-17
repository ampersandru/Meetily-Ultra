# Recording completion, server voice Labs and document parity

This note supersedes the remaining-scope list in SERVER_WORKSPACE_PARITY.md for
this slice. Implementation, synthetic testing, installation and publication are
separate states. Both the desktop and server must be rebuilt/deployed to exercise
these changes; an already-running client/server does not change with a Git push.

## Contact and voice ownership

Live speaker identification creates a server contact immediately when needed,
independently of the eventual local recording save or biometric learning. Native
transfer snapshots export meeting-linked contact names/IDs/labels, without private
notes or voice vectors. Verified finalization resolves those names within the
current account and retains its existing contact notes. Native contact links are
not themselves evidence of human-confirmed biometric enrollment.

Remote STT preserves a prior named label only where one source-compatible name
covers at least 80% of a new timed segment without a competing name. It retains
provider text/timestamps, microphone provenance and ambiguous source labels. It
does not infer identities from diarizer channel numbers. Mixed or untimed segments
cannot reliably recover every prior speaker boundary; the old revision remains.

Automatic native learning still rejects inconsistent/ambiguous speech. Its result
now distinguishes a skipped update from a storage failure, and explains that
contact names remain saved. This does not lower matching thresholds or prove that
any particular rejected recording was safe to learn. Manual review remains needed.

The server voice Lab offers two separate paths:

- Explicitly publish a local aggregate to an explicitly selected server contact.
  Samples/recording sources/private notes are not uploaded by publication. View,
  replace or delete private server profiles; renamed contacts supply current names.
- Opt into a fresh compatible profile snapshot before each local live recording.
  Native server_voice.rs pins the account snapshot before capture. Fetch failure
  aborts startup visibly; no request runs in an audio callback and local profiles
  are not overwritten. Recognition still uses local WeSpeaker/Nemotron models.
- Opt into durable server post-call matching or explicitly learn a named speaker.
  Requires a separate system track, compatible published/enrolled profiles and a
  configured WeSpeaker audio-embedding endpoint. Microphone/manual names are kept;
  matching requires two independent windows with a 0.55 floor and 0.12 competitor
  margin. Guesses do not train themselves. Enrollment uses reviewed named speech,
  rejects overlap/incoherent windows, preserves an inconsistent prior voice, and
  replaces the same meeting share rather than counting it twice. Profile/content
  writes occur only after job cancellation/revision/contact/profile checks.

Endpoint adapter contract: provider kind `voice`, protocol `voice_embed`, model
`wespeaker-resnet34-LM/lda-128`. POST multipart `model` + `file` (16 kHz mono PCM WAV)
to `<base>/audio/embeddings`; return JSON `model` plus `embedding` (128 finite
numbers). The deployment supplies this compatible endpoint and its CPU/GPU model
runtime. The server does not bundle native Nemotron clustering or a WeSpeaker
HTTP daemon. Name matching/enrollment runs on the durable inference worker, with
20-second decoder / 60-second endpoint limits, a ten-minute job budget, at most
128 matched turns or 12 enrolled windows. Raw biometric vectors are account-owned;
only aggregate publication and explicitly requested enrollment create profiles.

## Server-owned completion pipeline

Transfer finalization pins the account automation policy in `automation_plan`,
respecting a recording's explicit summary opt-out. Stages run serially with the
latest meeting revision: remote STT, optional voice matching, summary/title/brief/
topics, then embedding. Each automatic stage is admitted once; failures are
visible and do not create a render retry loop. A failed optional stage does not
prevent the later index stage. Startup repairs an interrupted admission boundary
for up to 10,000 recent recorded meetings with an already admitted plan; changing
preferences does not schedule every historical import. Manual retries remain
explicit. Text edits/retranscription invalidate stale vectors; reindex after later
manual corrections is explicit.

Summary endpoint output prefers JSON title/brief/tags/markdown. Plain markdown
still works. Meeting-list previews use the same section/block shape as desktop;
typed titles retain ownership and generated titles cannot replace them. Local
capture title ownership is included in the transfer. Native live image commands
keep native recording-folder ownership while a server library is selected, so
images remain visible in the live Notes strip before transfer.

## Transcript editing, translation and retrieval

Connected editor commands perform edit/insert/delete/find-replace/split/merge,
annotations and undo/redo against the server meeting revision and canonical hash.
History stores transcript/marks only, with 20 operations and an 8 MB safety cap;
undo never restores unrelated notes or summaries. Hashes canonicalize JSON object
keys so another client/server serialization order does not lose undo ownership.
External transcript replacement invalidates history. Merge requires the same
speaker/source without overlap; text changes clear obsolete word alignments and
vectors. Unchanged source/timing data is retained. Optional native encoder-only
alignment is not a server inference feature.

Translation is a durable summary-endpoint job, batched by stable transcript IDs;
it validates complete output, keeps original text/speakers/timing and rejects a
newer meeting revision. Cached translations are shown only for the complete exact
source text set. Closing the page does not abandon the server job.

Keyword, semantic and hybrid retrieval scope owner/group/meeting/person before
ranking. Query vectors use the selected endpoint identity and exact dimensions;
incompatible old vectors never participate. Ask AI uses hybrid evidence when an
embedding provider is configured. Meeting vectors remain whole-meeting vectors;
attachment vectors rank individual extracted passages. Candidate limits remain
500 meetings / 8 MiB and 100 enabled recent attachments / 8 MiB of extracted text
plus passage data. These are bounded-corpus retrieval limits, not unlimited recall.

## Durable attachment extraction

Index requests enter `attachment_jobs`; a serial server worker owns them beyond
page closure and re-admits interrupted work on restart. Duplicate active asset
jobs are rejected by a partial unique index. New text/passages/vectors commit
atomically; parser/endpoint failure keeps the previous successful index and exposes
the failed status. Deleting an asset cascades its jobs/indexes; no client path is
accepted. Originals are never rewritten.

The headless child parser adapts the existing bounded desktop document parser:
PDF text, DOCX/PPTX/XLSX (including macro-containing XML variants without executing
macros), text/CSV/TSV/Markdown/JSON/XML/HTML. Text supports strict UTF-8, Unicode BOMs
and printable Windows-1252; malformed Unicode/binary controls fail explicitly.
Other legacy encodings must be exported to UTF-8. Page/slide/sheet locations stay
with evidence and index details. Mislabeled DOCX ZIPs with a `.doc` extension use
the bounded DOCX XML path. Legacy binary `.doc` extraction uses optional bounded
`antiword` (`MEETILY_ANTIWORD` or `PATH`, installed in Linux Docker alongside OCR
tools; Windows-hosted deployments require a converter configured or saving as
`.docx`). Unsupported formats or unavailable converters record the safe original
filename (never the storage UUID) with explicit `filename_only` metadata, retain
filename keyword discoverability, and are excluded from semantic embedding/search.

OCR uses deployment Tesseract; scanned-PDF rendering uses pdftoppm, and video frame
sampling uses FFmpeg. Docker installs these tools; native-host deployments must
supply them (MEETILY_TESSERACT, MEETILY_OCR_LANGUAGES, PATH). OCR is text retrieval,
not a multimodal image embedding engine. Limits: 64 MB source, 32 MB child stdout,
200 KB extracted text, 128 passages, 4,096 attachment vector dimensions; 60-second
parser, up to 50 scanned PDF pages, up to 120 video frames at 30-second intervals,
ten-minute OCR and fifteen-minute embedding budgets. Large/unsupported documents
fail explicitly; larger PDF/video inputs do not imply complete-page/frame recall.
Parser subprocesses are not a strict OS memory sandbox. Video audio is not indexed.

## MCP and shared fixes

Server integrations expose an administrator enable switch and account tokens.
Read-only access and authentication remain mandatory for multi-user isolation.
MCP shares `/api/v1/mcp` on the HTTP listener. In a bridge-mode Docker stack publish
`8179:8179`, set `MEETILY_BIND=0.0.0.0:8179`, and permit that port on the LAN/firewall.
There is no second MCP listener/port to publish. Bind changes require restart.

PR #6 and PR #7 both receive the same legacy text decoder and display-only live
Hide Guest toggle. The toggle defaults off and never removes audio or saved/exported
transcript rows, including named/overlap/You turns. See LEGACY_TEXT_AND_LIVE_FILTER.md.

## Qualification

Synthetic regressions cover transfer contact preservation, summary preview shape,
serial automatic indexing, semantic queries without keyword overlap, translation
without source mutation, MCP disable, profile validation, durable CSV queue/restart,
retained indexes after extraction failure, live native image routing, editor history
and legacy encodings. An explicitly run generated-tone + synthetic voice endpoint
fixture verifies WAV slicing, HTTP contract, durable profile commit and same-meeting
sample replacement; it does not measure WeSpeaker accuracy or real diarization.

Installed-client capture, real-user rejected speech samples, live recognition
accuracy, real endpoint model compatibility, OCR tool execution, cross-platform
credential/runtime behavior, external MCP interoperability and Unraid container
restart/restore still need qualification. No private recordings/models are tests
or committed artifacts. No installer, installation or release is implied here.

Verified on Windows for this slice: 96 isolated frontend files and TypeScript passed;
29 default server tests passed (3 optional fixtures skipped in that run),
plus the explicit generated-audio/synthetic-endpoint server enrollment fixture.
The CUDA native suite passed 533 tests with 18 optional fixtures ignored.
PR #6 separately passed its exact standalone decoder and Guest-filter tests plus
frontend TypeScript; its full native suite was not repeated on that branch.


## Contact and recording contract repair (December 16)

Meeting lists now project summary previews and bounded participant aggregates instead
of returning empty content or downloading complete transcripts. Contact histories
consume these aggregates; action queries filter by account and contact. Detail reads
remain authoritative for enrollment and editing. Legacy recorded speaker evidence
can be repaired from retained revisions without identifying anyone by channel number.
Summary previews accept structured desktop sections, fenced JSON and markdown.

Native transfers include annotations and original speaker turns. Existing verified
same-account transfer receipts can recover missing marks from the original local
recording. Post-transcription remaps marks only with unambiguous time/text evidence;
unresolved marks retain their original audio anchor. Word-timed segment splitting
preserves transcript text and source while projecting explicitly saved speaker turns.

Successful native automatic voice learning queues account-scoped publication with
restart retry. Native manual enrollment can download authorized server audio and use
local WeSpeaker; verified same-device receipts also retain the corresponding local
profile for later capture. Ambiguous speech is still rejected. A strict 80-percent
coherent cohort may discard a minority outlier only with at least five original
samples; it does not relax matching thresholds or known-voice separation checks.
Real rejected Tracy speech and cross-machine matching remain unqualified.

Connected native clients route scoped search, group attachment Ask AI, live Ask AI,
file upload/open and saved images through server APIs. Browser recording now uses
the shared transcript, speaker dialog, notes, marks, attachments, search and chat
components. Draft edits persist alongside audio in IndexedDB; per-source live PCM
uses capture timestamps and a bounded queue. Full audio survives dropped previews.
Hardware/browser capture and macOS/Linux runtime behavior still need manual checks.

Regression coverage includes the real HTTP list contract, per-contact action
isolation, legacy mark recovery/deduplication, lossless speaker projection, native
transfer snapshots, conservative voice cohorts and browser worklet timing. Synthetic
fixtures establish data contracts, not real speech recognition or voice accuracy.

Current slice verification: 32 server tests passed (3 optional fixtures ignored); all 96 frontend files pass including the corrected contact fixtures, and TypeScript passes. The CUDA native suite passed 535 tests with 18 optional model/audio fixtures ignored. No real recording or installed-client manual test was performed for this slice.


## Voice policy, browser devices and endpoint discovery follow-up

Native automatic enrollment again uses stable desktop policy: explicitly confirmed
named intervals, source-track/overlap exclusion, normalized window averaging and
aggregate confirmation before updating an existing identity. The server-branch-only
all-pairs recognition check was removed from native automatic/manual and endpoint
manual enrollment. Recognition of unknown speech still requires its existing
threshold/competitor checks; microphone provenance and source timestamps are unchanged.
Rejected recordings were not inspected, so real Scarlett/Tracy behavior needs review
on the rebuilt client. Removing an extra gate does not establish voice accuracy.

Server profile storage and computer-side matching are separate: the existing Lab
fetches an authenticated account/model-compatible snapshot before capture, then
local WeSpeaker extracts features and compares profiles without network work in
capture callbacks. A session stays pinned; profile changes apply next recording.
Use the same WeSpeaker weights, 80-bin fbank, LDA transform, normalization and model
identity on both machines; arbitrary 128-dimensional endpoints are not interchangeable.
WeSpeaker documents embedding extraction, similarity and CPU/GPU device selection:
https://github.com/wenet-e2e/wespeaker/blob/master/docs/python_package.md.
GPU support requires a GPU runtime/provider and compatible libraries, not just a
CUDA desktop installer: https://onnxruntime.ai/docs/execution-providers/CUDA-ExecutionProvider.html.

The built-in server voice runtime downloads the two SHA/size-pinned desktop assets
under the server data root's voice-models directory. Administrator preparation owns
its work beyond the page lifetime, loads/probes the CPU ONNX session and only then
activates voice_local as the selected provider. Errors leave existing configuration
intact. GET /api/v1/voice-runtime reports preparation state and CPUExecutionProvider,
gpu=false; POST prepares/retries. Extraction uses a killable 60-second child with
bounded WAV/output; the model unloads on process exit. Docker supplies the CPU ORT
shared library; native hosting needs ORT_DYLIB_PATH or an available matching library.
GPU WeSpeaker and server Nemotron clustering are not implemented. Existing endpoint
voice providers remain available and own their hardware policies.

Browser New Recording starts with an editable/generated default title, not a title
prompt. An AudioContext destination gives MediaRecorder a stable microphone track;
changing input acquires the replacement before disconnecting/stopping the old input.
Failure keeps the current input; Stop releases the current input and destinations.
Playback sink selection applies to media elements, independently of captured shared
audio. Browsers select shared tab/system audio through getDisplayMedia; arbitrary
native output-loopback selection is unavailable. Device APIs and sink support vary:
https://developer.mozilla.org/en-US/docs/Web/API/MediaDevices/getUserMedia and
https://developer.mozilla.org/en-US/docs/Web/API/HTMLMediaElement/setSinkId.

Administrator POST /api/v1/providers/test probes GET models (OpenAI compatible) or
api/tags (Ollama), with timeout/bounded JSON, no redirects and no secret returned.
Saved keys are reused only for unchanged address/protocol. The UI lists reported
model IDs and keeps manual entry for providers without discovery. This tests listing,
not inference. Saved-meeting retrieval uses bounded rows/accumulated evidence and
phase-specific errors instead of opaque database failures. Live Ask reached the real
configured LLM while saved search/Ask returned 500 before deployment of these changes;
post-deployment confirmation remains necessary. Index details now return samples;
new indexes retain exact source text, old indexes label current-transcript previews.

Native voice Lab now lists pending/failed account-scoped publications and supports retry. Queue generations and a write lock prevent a completed upload from deleting a newer learning update. Runtime preparation interrupted by a server restart is reported as interrupted and can be retried. The Docker build context explicitly includes the shared DSP source.

Follow-up verification: 98 isolated frontend files and TypeScript passed; 533 CUDA native tests passed (18 optional fixtures ignored); 33 server tests passed (four optional fixtures ignored, including the new CPU fixture by default). The explicitly run real WeSpeaker CPU fixture passed with generated three-second tone, pinned model files and 128 normalized finite outputs. A separate synthetic HTTP activation check passed verified models -> CPU session -> Ready -> selected provider. These establish runtime/data contracts, not real speaker accuracy. Browser hardware switching, Docker/Unraid CPU runtime and the real server after redeploy remain unqualified.

The production server-web export also passed. No installer was built or installed for this follow-up, and the running test server was not redeployed.


## Gemini Neon implementation and reviewed repair slice

Gemini gemini-4-neon (LOW thinking) proposed the migration, streamed WAV parser,
large-document embedding batches and contact invalidation implementation. Review
corrected the frontend event to LIBRARY_CHANGED, replaced an incompatible Jest
fixture with isolated Bun regressions, serialized test-owned parser environment,
corrected the legacy fixture's complete-at-reservation default, validated batch
indices, and budgeted passage JSON/vector retrieval before allocation.

Startup now transactionally adds missing legacy asset/group/audio-time and
attachment embedding/index columns without deleting existing files or data. New
empty databases had hidden this compatibility gap. A legacy database regression
exercises search and owner isolation after upgrade. The actual test server still
requires redeployment before its attachment-evidence failure can be rechecked.

The CPU child accepts bounded FFmpeg pipe WAV's unknown data-chunk length after
validating PCM16, mono and 16kHz, and reports content-free input/model/inference
error codes rather than labeling every error as a missing CPU library. Recognition
thresholds/voice identity policy remain unchanged. Real model qualification now
feeds actual FFmpeg stdout, not only a hand-built seekable WAV.

Document indexing defaults to 4 MiB extracted UTF-8 text (configurable up to 16 MiB),
10,000 passages (up to 20,000), 32 passages per embedding request (1–128), and 1,000
embedded passages (configurable to the passage budget). Deployment variables:
MEETILY_ATTACHMENT_MAX_TEXT_BYTES, MEETILY_ATTACHMENT_MAX_PASSAGES,
MEETILY_ATTACHMENT_EMBED_BATCH_SIZE, MEETILY_ATTACHMENT_MAX_EMBED_PASSAGES.
All extracted passages retain keyword evidence; semantic coverage reports actual
embedded/total counts and the shared attachment preview displays partial coverage.
Batches validate count/order, finite dimensions and stable provider identity; the
aggregate averages passage vectors. Job failure retains the previous index.
Stored passage JSON remains capped at 32 MiB; retrieval budgets candidate text,
passages and vectors at 64 MiB before fetching them. Candidate count/time/parser
limits still apply, so this is bounded retrieval rather than unlimited recall.

Contact lists refresh on meeting changes as well as contact changes. Account/library
switches clear records and invalidate requests; generation guards prevent an older
response overwriting a newer count. Transfer handoff announces the meeting change.

A read-only audit of the running Windows Test instance found ten uploaded packages
whose server asset metadata matched their manifest hashes/sizes. Nine consented
cleanup receipts had zero inventoried originals/staged media remaining; one older
upload lacked a cleanup receipt and retained files/staging. One pending package
was correctly retained. Five voice publications were queued at audit time; eight
local/server aggregate pairs matched by name/model/vector among fourteen local and
thirteen server profiles. These are point-in-time observations, not a claim that all
local content or all profiles had moved. Local DB rows/text and untransferred files
are intentionally retained; no private audit content or biometric vectors are committed.

Verified for this reviewed slice: 36 server tests passed (five optional fixtures ignored by default), 99 isolated frontend files and TypeScript passed, and production server-web export passed. Explicit FFmpeg pipe parser and real CPU WeSpeaker tests both passed with generated tone and verified public model files. Native application code was unchanged in this slice; its earlier 533-test result was not repeated. No real speaker-accuracy, live redeployment or Unraid runtime qualification is claimed.

A later local audit showed eleven uploaded packages, no pending transfers, and an empty voice publication queue; only the older receipt-less staging copy remained. A final authenticated server/profile comparison was blocked when the prior test login began returning HTTP 401. The earlier ten-package remote hash/size audit remains the completed remote verification.

With the updated test login, final remote verification succeeded for all eleven uploaded manifests. Ten consented cleanups had no inventoried originals left; the older upload without consent retained its files/staging. The publication queue was empty. Twelve of fourteen local aggregates matched the thirteen server profiles by name/model/vector; this does not claim that every standalone/local historical profile was published. No credentials, private source data or vectors were saved in this note.


## Verified temp-path failure, interactive queue and live display defaults

The supplied live log identified SQLite extended code 6410, SQLITE_IOERR_GETTEMPPATH:
SQLite could not find usable temporary-file storage. Previous schema compatibility
repairs did not address this live cause. Reference: https://www.sqlite.org/rescode.html
and https://www.sqlite.org/tempfiles.html. The synchronous executable entry point
now creates/probes an owned sqlite-tmp directory under the configured data root,
before starting Tokio threads or opening SQLite. MEETILY_SQLITE_TMPDIR overrides
the location; Unix receives SQLITE_TMPDIR, Windows receives TMP/TEMP for GetTempPath.
Child document/voice modes and --version bypass server startup. Docker declares the
writable data-volume temp location; a read-only root filesystem can remain read-only.
Missing permissions fail clearly at startup rather than repeatedly failing Ask/Search.
Client errors classify 6410 as storage_temp_unavailable without returning paths.

Retrieval pages and cumulative budgets replace large window/join payload scans.
Group filtering occurs in bound SQL predicates before meeting text admission;
metadata ordering indexes avoid sorting large content merely to choose rows.
Admin-only /api/v1/admin/storage-diagnostics exposes version, column names and safe
query categories, not stored content or filesystem paths. Corpus limits still apply.

Interactive inference waits behind a FIFO runtime permit with a bounded waiting
admission (32) and default 45-second interactive timeout; background batches yield
between steps. Queue exhaustion/timeout remain explicit, and live audio capture does
not block on this queue. Native interactive Ask/Search requests use a corresponding
bounded longer HTTP timeout; sign-in and ordinary metadata retain short timeouts.

Attachment indexing jobs now appear alongside model jobs with filename, stage and
percentage. Cancellation is owner-scoped, cooperative between safe steps and checked
before committing indexes. Startup requeues interrupted running work and completes
pending cancellation. Previous indexes survive cancel/failure. Server pause/resume
is not implemented; the shared panel disables those controls for server jobs.

Voice learning uses compact account-owned admission metadata instead of fetching a
whole reconciled meeting just to queue enrollment. Profile-list responses return
aggregate embeddings and meeting counts, retaining per-meeting shares on the server.
The CPU child checks output overflow rather than silently truncating JSON; browser
transport reports incomplete JSON clearly. These reduce large-response failure paths;
actual deployed voice learning still needs requalification after rebuilding both sides.

Transcription settings include Always hide Guest segments when recording, saved per
device/browser origin and applied at each new native/browser call. The in-call switch
remains a temporary override. This is display-only: saved audio, transcript rows and
exports remain complete. Guest may mean unidentified speakers, short/uncertain
speech, noise or model hallucinations; it is not proof of a ghost transcription.
Named/overlapping labels and You remain visible. The second model section under
Summaries & Ask AI is explicitly labeled Optional text-to-speech; its endpoint is
for reading summaries aloud, separately from the summary/Ask AI LLM.

Gemini Neon supplied implementation patches for these changes. Review fixed Rust
syntax/test issues, fixture lifecycle ordering and serialization, added a bounded
waiting admission, covered indexes, native HTTP timeout compatibility, activity
capabilities and compact/profile privacy regressions. Real server logs, not a
schema guess, established the temp-path root cause. No private meeting data,
credentials or voice vectors are committed.

Verification for this slice: 46 server tests passed (five optional fixtures ignored by default), 533 CUDA native tests passed (18 optional fixtures ignored), all 100 isolated frontend files and TypeScript passed, and production server-web export passed. Explicit generated FFmpeg pipe and real CPU WeSpeaker fixtures passed. Temp/startup checks cover default directory/probe preservation, invalid override, child/version bypass and safe error classification. The live server still needs rebuild/restart and real call/voice qualification; no installation or release is implied by these tests.

## Retrieval ranking parity and adaptive translation batching

Server retrieval now shares `frontend/src-tauri/src/embeddings/ranking.rs` directly
(and includes it in `.dockerignore` and `server/Dockerfile`) for cosine validation,
per-modality `Calibration`, `useful_ocr` noise filtering, and `anchors` verification.
Meeting embedding jobs now embed bounded passages (up to 128 passages, 32 per batch)
with stable `transcript_id` and `audio_start_time` anchors alongside an aggregate
vector. Legacy whole-meeting and whole-attachment vectors without passage vectors
never stamp their cosine onto every transcript row or passage. Old meeting indexes
produce one meeting-level result with no timestamp; old attachment aggregates require
reindexing for semantic passage results (keyword evidence remains available). Existing corpus/byte/owner/group budgets remain enforced.

Server translation now partitions transcripts into smaller character- and count-bounded
batches (max 16 rows and 6,000 characters; longer turns are split into internal
fragments, translated and reassembled under their original IDs; 25,000 row/fragment
cap). On missing, truncated, duplicate, or invalid
IDs/JSON, batches adaptively bisect down to single rows within a bounded depth (6)
and request budget, checking cooperative job cancellation between requests. Terminal
HTTP/provider failures abort immediately without retries, never invent translations,
and preserve original transcript rows, timestamps, and atomic revision commits.

## Reviewed parity regressions and account storage visibility

Gemini Neon supplied source-only implementation patches; review corrected test
fixtures, transport recovery, atomic layout writes, sample retention, legacy ranking
and long-turn translation. No private notes, audio, credentials or vectors were sent
to the model or committed. The live 8:07 PM meeting crash was reproduced read-only:
BlockNote received a serialized JSON array instead of an array of blocks.

`blocknote-normalize.ts` accepts serialized arrays/blocks and preserves IDs/content.
`NotesEditor` pauses autosave after lossy recovery and contains schema failures in a
local error boundary with a markdown preview. Raw malformed content reaches this
boundary intact; the transport refuses lossy saves. No server meeting was rewritten
as part of diagnosis. Synthetic mounted-editor tests cover serialized notes, paused
recovery and schema rejection. Rebuild both server web and desktop to fix reopening.

`group-layout-storage.ts` now uses private default preferences and
POST `/api/v1/group-layout/default`. The server storage owner and a single SQLite
transaction snapshot old defaults into existing groups (new-groups-only), or apply
the new layout to all owned groups, then CAS the default preference. Conflict rolls
back all changes. Group metadata other than layout is preserved; no other account's
groups participate. Frontend serialization/session checks prevent queued saves from
crossing account switches. Tests cover inheritance, all-existing, conflict rollback
and account isolation.

Voice model/runtime management appears only in Voice profiles. Labs retains its
experimental toggles/publication controls and links to that category; General no
longer embeds Labs. Native uploads merge weighted per-meeting shares with revision
CAS. A shorter retry cannot replace a richer same-meeting share. Unknown legacy
aggregate provenance remains a baseline; automatic smaller local snapshots keep
that richer baseline rather than count it twice. Explicit Publish/replace still
replaces by user request. Shares remain bounded to 12 sources as before: this is
not unbounded archival enrollment and legacy overlapping samples cannot be uniquely
attributed. Real voice accuracy and cross-device enrollment still need acceptance.

AI task headings no longer become person chips. AI ownership requires a known
contact linked to named speech in that meeting; manual owners and edited/completed
items are retained. Unresolved generated labels remain in `unresolvedOwnerLabel`
for review without displaying them as people. Read-time repair hides old untouched
AI misassignments without deleting saved tasks/contacts. Frontend owner policy and
server list projections are covered separately; arbitrary headings never create
contacts. Existing manually created contacts are not automatically deleted.

P3 resource visibility: GET `/api/v1/storage-usage` aggregates only the authenticated
account's reservations, acknowledged uploaded bytes, pending bytes and trashed bytes,
including group assets. Account settings display the existing 50 GiB quota and
80%/95% warnings. Trash and incomplete uploads continue to reserve quota; this is
not filesystem free-space reporting, quota editing, purging or backup/restore.
Session/request generations prevent stale storage displays across account switches.
Tests cover partial uploads, finalize, group attachment, trash/restore and isolation.

Meeting passage indexing currently covers up to 128 passages in batches of 32.
The index dialog exposes partial coverage and actual excerpts; reindex older
meetings for passage-level semantic retrieval. Calibration reuses desktop ranking
without adding a new downloaded model. Source/timestamp IDs remain authoritative.
Translation retries invalid output via bounded bisection, preserves original rows,
checks cancellation between requests and caps the entire translation at ten minutes.
Provider HTTP failures are terminal. Atomic commit still rejects changed meetings.
Long context quality and multilingual speech require real-model qualification.

Acceptance and remaining implementation priorities are tracked in
[SERVER_PARITY_CHECKLIST.md](SERVER_PARITY_CHECKLIST.md). User confirmations are
recorded separately from synthetic tests and the regressions introduced afterward.

Verification of this slice: 57 default server tests passed (five optional fixtures
ignored by default), 106/106 isolated frontend files passed, TypeScript passed and
production server-web export passed. The CUDA native suite passed 535 tests (18
optional fixtures ignored); the final three native voice regressions passed after
review corrections. Explicit generated-tone/FFmpeg + synthetic voice endpoint
fixture passed legacy 30-turn baseline retention and repeated-meeting idempotence.
No real speaker-accuracy, GPU voice, macOS/Linux hardware, installed app or deployed
Unraid upgrade qualification ran. The live server diagnosis reproduced the original
crash; the running server was not redeployed by these changes.

## Main-release comparison: groups, actions and attachment retrieval

Compared against the current main Meetily Ultra branch (`codex/meetily-ultra`,
2a82d129), not a merge of unrelated upstream code. Gemini Neon wrote implementation
patches; review corrected malformed model-patch JSON, test fixtures, job ownership,
strict AI-response validation, input formatting and transaction boundaries.

- Groups: the server adapter returned empty frequent/rare/present arrays. It now
  projects account contacts from overview participant IDs, explicit speaker links
  and unique exact names, matching native attendance thresholds and counting each
  person once per meeting. Full-group statistics precede UI filtering. Requests
  use server group filtering and lightweight overviews, not full transcript fetches.
- Owners: the previous fix over-restricted valid contacts to meeting speaker links.
  Stable desktop resolves an explicit speaker alias first, then an exact known
  contact name. Server paths now do the same, never creating contacts from task
  headings, retaining unresolved labels for review and preserving manual/edited/done
  tasks. Ambiguous duplicate names remain unassigned.
- Default summaries: server prompts discarded speaker names and left extraction
  dependent on an open page. Summary/action-only prompts now retain saved speaker
  labels/times, require structured action arrays and persist rows in the durable
  server job transaction. Markdown list/table extraction remains compatible. No
  transcript text/source/time is rewritten. Unknown action-only responses fail
  without clearing previous tasks; an explicit empty array is a valid empty result.
- Generate action items only: the shared meeting action section queues the selected
  server LLM, preserving summary/title/notes and edited/manual/completed tasks.
  The UI observer is account/meeting scoped; navigation does not cancel durable
  server work. Server rows are authoritative, so opening an older summary cannot
  run a frontend extraction that overwrites newer action-only results. Existing
  legacy server summaries can be regenerated or use the new action-only option.
- Standalone desktop also implements the command. A native-owned task uses the
  configured LLM, bounded context batches, a 200 KB/25,000-row transcript cap and
  ten-minute deadline. Its canonical transcript hash is checked inside the same
  transaction that replaces untouched AI rows. WebView closure does not own those
  writes; desktop-process restart recovery is not claimed for this native operation.

Attachment regressions and processing depth:

- Successful verification automatically admits a durable document-index job by
  default. The private Indexing setting can disable it; AI-disabled attachments,
  recording sidecars/audio and over-64-MiB parser inputs are excluded. Index/job
  creation is transactional and active/completed work deduplicates. Finalization
  retries (including verified duplicate uploads) retry admission without resending
  bytes. A failed admission is reported without losing the verified original.
  Startup repairs up to 500 eligible missed admissions; failed jobs remain visible
  for explicit retry and an old successful index survives extraction failure.
- `extract_named` incorrectly used the UUID storage path for unsupported formats;
  it now uses the original safe filename and explicit filename-only metadata. Such
  evidence is never semantically embedded or treated as document content. DOCX ZIPs
  mislabeled `.doc` use normal XML parsing. Legacy binary Word supports a bounded
  antiword child (30 seconds/output bound); Docker installs antiword. Windows-hosted
  servers can set MEETILY_ANTIWORD to an installed converter. Missing conversion
  produces an actionable filename-only result, not fabricated content. Reindex old
  unsupported/UUID indexes after deployment to replace their extracted evidence.
- Downloads provide a sanitized quoted ASCII filename plus RFC 5987 UTF-8 filename*,
  preserving original bytes, owner checks, ranged playback and media inline behavior.
- Attachment search carries filename, location, stable chunk/asset IDs and group
  links in the desktop DTO. The command bar shows filenames and excerpts and opens
  the correct attachment/chunk. One strongest passage per file prevents long CSVs
  crowding out other files; overwhelmingly numeric/identifier-only evidence is
  excluded from semantic ranking while numeric keyword queries still work. Short
  place/person names and non-Latin prose remain semantic evidence. This heuristic
  is not a guarantee of actual model relevance or exhaustive tabular reasoning.

EmbeddingGemma parity and index lifecycle:

The main desktop applies asymmetric prefixes: `task: search result | query: ...`
and `title: ... | text: ...`. Server meeting/document/query requests previously sent
raw strings. Both now share pure `embeddings/formatting.rs`. Server auto-detection
uses EmbeddingGemma model names; administrators can choose Auto/Plain/EmbeddingGemma
for aliases. Generic OpenAI embedding models remain raw. The formatted space gets a
versioned model identity; old raw Gemma vectors cannot be mixed with new query
vectors. Original stored passages remain unformatted. Reindex both meetings and
attachments after deploying this format change. Index details warn when the active
model/format identity differs. Endpoint/model discovery does not establish quality.

P3 scale slice: `/api/v1/index-stats` computes private SQL aggregates for the active
embedding identity, replacing repeated meeting-library downloads in settings.
Provider addresses/keys are not exposed to members; safe format and identity
metadata supports stale-index feedback. Contact/group membership and search remain
account scoped. Configurable quotas/retention, broader fairness, backup/restore and
real large-library/container qualification remain in the checklist.

Qualification: generated synthetic HTTP embeddings/LLM responses establish input
format, identity separation, task persistence/preservation, malformed-response refusal,
source/owner contracts and account isolation. Synthetic converter fixtures establish
bounded child/format behavior; no real resume, binary Word document or private
recording was used. Real model retrieval/owner accuracy, Linux antiword execution,
OCR, installed clients and deployed-server upgrade acceptance remain separate.

Validation for this regression slice: 70 default server tests passed (five optional
fixtures ignored); 539 native CUDA tests passed (18 optional fixtures ignored);
108/108 isolated frontend files, TypeScript and final production web export passed.
The later focused transport/ownership group passed 22 tests and the final formatted
embedding/statistics integration fixture passed. Generated LLM/vector/converter
fixtures establish interfaces and data ownership, not real model accuracy. Optional
real audio/model fixtures and physical macOS/Linux/Unraid qualification were not
run for this slice. No app installation or published release is implied by the
separate staged RTX 5080 CUDA Test packaging worker.


### Batch execution, full reindex and YouTube runtime follow-up

- Browser and connected desktop batch commands route through `/api/v1/batch`;
  remote meeting IDs never enter native local batch storage. `server/src/batches.rs`
  owns persisted per-account stage plans. One child job per account is admitted at
  a time; child creation and its checkpoint commit together. After restart, the
  coordinator watches that exact job, then reads the latest revision for the next
  stage. Failed/canceled stages stop that target's remaining stages, retaining
  successful prior content. Status uses the native one-entry-per-target DTO.
- `/api/v1/reindex-all` snapshots ready, nontrashed meetings plus completed,
  eligible meeting/group attachments (up to the existing 64 MiB limit), excluding
  disabled AI sources and recording sidecars. Settings expose this in browser and
  server-connected Windows. Standalone Windows retains its existing full rescan.
  Only dispatched children appear in background activity; the full plan appears
  in Batch progress. Per-job cancellation stops that target, not the entire plan.
  Server speaker batches mean existing voice-profile matching, not Nemotron
  clustering. Batch stage model choices use current administrator defaults.
- Compared against custom desktop release commit `2a82d129`: its standard action
  table explicitly requires owner, transcript reference and timestamp. Server
  summary/action prompts now request that evidence and actively extract clear
  named first-person commitments. Explicit person-speaker links project canonical
  account contact names into model input without changing stored text, timing or
  labels. Conflicting links stay unresolved; endpoint owner objects accept names,
  never arbitrary model IDs. Actual model attribution accuracy still needs retest.
- YouTube metadata and downloads explicitly pass a supported JS runtime. Windows
  packaging prepares private Node 24.24.0 with a pinned official SHA256; the Ultra
  verifier checks its packaged bytes and version. macOS/Linux use Deno >=2.3 or
  Node >=22 on PATH. Official yt-dlp executables include EJS; see
  https://github.com/yt-dlp/yt-dlp/wiki/EJS. This fixes missing-runtime integration;
  video-specific HTTP 403/access restrictions still require a real import retest.
- Coverage: batch restart/no duplicate child/latest revision/error propagation,
  authenticated account isolation and remote-ID routing on browser/Windows,
  canonical contact evidence/conflicting identities/owner response shapes, native
  supported-runtime version gates. No real YouTube video, recording or model
  accuracy is established by synthetic fixtures. No new release version.


Windows packaging follow-up: `tauri.windows.conf.json` replaces the base
`bundle.resources` array, so the private YouTube runtime must be listed in both
configs. The first CUDA Test installer compiled but correctly failed payload
verification because the platform list omitted it. Both resource lists now
include it; the checksum/version payload checks remain mandatory. Qualification
of the rebuilt installer is performed by the build worker, not inferred from
successful compilation or a staged runtime file.


### Shared indexing options and activity history

`preferences/indexing` is a revisioned, account-owned policy read by the shared
browser/desktop form, native connected-YouTube preflight, and server extraction
workers. It restores semantic-search/default-mode, document/image OCR/video
controls, frame interval, duplicate-frame skipping, decoder/GPU adapter and CPU
fallback. Settings refresh on focus/polling while clean; another client's update
never silently replaces unsaved edits. Conflicting saves require reload. Local
library model/download/index preferences are not overwritten.

Connected YouTube imports pin their original destination before download, validate
video/OCR opt-in before expensive work, then persist a verified transfer snapshot
and defer summary/indexing to the server. Imported video, explicit summary/index
choices and optional cleanup receipts travel through the existing durable queue.
Closing the WebView cannot own package preparation. After import, the connected
view returns to the server library rather than opening a local ID on the server.
Standalone import processing is unchanged. Queued file imports were subsequently
updated to pin server ownership and defer post-processing; see the unified-activity
and file-import follow-up below.

Server video extraction uses the configured interval (up to 120 frames), validated
FFmpeg decode arguments, explicit CPU fallback and original sample timestamps.
Duplicate suppression currently skips identical PNG frames, not near-identical
perceptual frames. Image/video/scanned-PDF OCR needs deployment tools. True visual
image embeddings, PDF page-image embeddings, managed OCR/model downloads and
server-native multimodal inference are still open; the UI explains that limit.

The sidebar has one activity card with embedded batch details and one batch
heading. Connected native activity includes local imports/downloads with scoped
`local:` control IDs. The popup and compact card expose Clear finished. Server
`POST /api/v1/jobs/clear` records account-private dismissals of terminal inference
and attachment jobs, retaining all durable rows and active work. Direct
`GET /api/v1/jobs/{id}` remains available to translation polling after dismissal;
batch recovery and automatic-stage deduplication read the retained rows. This
clears presentation history, not storage/audit history. The meeting control is
named Meeting Status.

Coverage includes policy validation, two-account/revision isolation, two-client
refresh/conflict behavior, native import opt-in/IPC stack checks, local-versus-
server activity control routing and terminal-history retention (including late
completions and attachment jobs). Real YouTube transfer/video OCR, hardware decode,
model inference and cleanup still need deployment acceptance; synthetic fixtures
and native compilation do not establish those outcomes.


### Unified activity and connected file-import follow-up

`BackgroundActivity.tsx` now owns the only sidebar processing surface. The separate
`ImportQueueProgress` and nested batch widgets are no longer rendered there.
Activity, file-history and batch DTOs merge by durable owner ID into one flat list;
active child jobs replace aggregate batch entries. The panel supports Close
(reopen control), Minimize and Expand without changing operation ownership. Clear
finished clears terminal activity, batch and file-import history independently;
active/queued/paused work survives. File stop-after-current/retry controls and
meeting-list refresh on completion remain available in the same panel.

The client clears server batches through `POST /api/v1/batch/clear`, retaining the
DELETE route for older clients. This avoids relying on DELETE for the clear action.
A server returning 405 gets an update-required error while independent local
history clearing can still succeed. Both the new client and server must be deployed.

New queued file imports record an internal `_serverDestination` in the persisted
options JSON. It is set by native admission, not accepted from frontend option
fields. The worker validates that exact scope/policy before ASR and persists a
verified transfer after transcription/speaker processing. It returns before the
local embedding/summary branch for server-owned imports; no local-model fallback
occurs on a remote failure. Explicit null pins a standalone job, even if the user
later connects a server. Legacy entries lacking ownership are not reassigned to
an active account: keep/upload their saved meetings explicitly or re-add files.
Retry preserves saved ASR checkpoints and destination metadata.

Explicit import summary/index choices are distinguished from automatic recording
preferences on the server. Selecting processing in the import dialog admits those
stages even when automatic post-recording processing is disabled; explicit import
opt-outs remain opt-outs. Selected providers are still required.

Regression coverage: one-list deduplication, close/minimize/reopen without cancel,
POST clear routing and active-plan preservation, terminal file-history cleanup,
persisted destination isolation, restart/retry model options, and manual-import
versus automatic-recording policy. Fixtures are synthetic; real video transfer,
remote model inference and optional original-file cleanup still need acceptance.


### Video admission and policy inheritance repair

The reported meeting had a completed 77,546,684-byte video but no video index job:
its import serialized `remote_video_frames:false` despite enabled account policy,
and all admission paths applied the 64 MiB document limit to videos. Live diagnosis
confirmed transcript vectors only; the running server rejected manual video
admission with `attachment_not_ready_or_exceeds_64mb`. The accidental flag was
corrected for that meeting using optimistic revision control; video indexing still
requires deployment of the new server size/recovery logic.

Connected import dialogs now describe server-controlled frame indexing instead of
presenting a second local toggle. Unchecked local import options no longer write
an implicit server opt-out. Explicit positive requests are retained; standalone
preferences and explicit existing server-side opt-outs are not overwritten.

`documents.rs` shares video classification and type-specific limits with manual,
automatic, full-reindex and startup/settings recovery paths. Videos default to
2 GiB via `MEETILY_VIDEO_MAX_BYTES` (64 MiB–8 GiB); documents/images remain 64 MiB.
Recovery includes completed video/image assets, rechecks account policy/AI
selection under durable admission and deduplicates existing work. Settings saving
releases the storage lock before a server-owned recovery task runs.

The old 120-frame budget at five seconds covered only ten minutes of the reported
24-minute meeting. `MEETILY_VIDEO_MAX_FRAMES` defaults to 512 (1–2000), with
bounded duration probing through `MEETILY_FFPROBE` (otherwise ffprobe on PATH).
Sampling intervals increase only when needed to span longer videos within that
budget. If duration probing is unavailable, coverage is marked potentially partial.
FFmpeg/Tesseract extraction remains time-bounded and retains old indexes on failure.
Sampling metadata is retained even for OCR-empty/keyword-only results. Meeting
index details list video OCR status/coverage separately from transcript vectors
and allow video-only retry; a green transcript index is not video coverage.

Regression coverage reproduces the original video size with metadata-only
fixtures, checks document limits and explicit opt-out, idempotent recovery,
unchecked-option inheritance, bounded duration-aware sampling and separate video
status/retry DTOs. No private recording is committed. Real deployed frame OCR and
remote model execution remain acceptance checks after updating the server. This
is OCR text indexing, not visual image embeddings.


### Actual visual image/video embedding parity

The earlier OCR-only server path was not equivalent to the released desktop
visual backend. Live inspection found 297 sampled frames at five-second intervals
covering the 24-minute meeting, but only 91 OCR passages; most attached photos had
zero text vectors, and AVIF was filename-only. Sampling success and an OCR receipt
therefore did not establish visual indexing. That explains missing dog/cat image
matches without blaming endpoint configuration.

`server/src/visual.rs` now uses the desktop OpenAI-compatible image `content` input
with inline PNG data, the selected embedding provider, shared inference leases and
model-space identity. Real distinct-image/invalid-image probes verify capability
and text/image dimensions. Selected-provider failure retains the prior index;
there is no silent fallback to text/OCR. Images normalize through bounded FFmpeg
(including AVIF); sampled video frames receive their own visual vectors. OCR remains
optional and contributes separately labeled text. Per-passage source type, frame
identity and playback time survive retrieval. Raw visual evidence is labeled as
similarity evidence, never an invented caption for Ask AI.

Typed image/video candidates use native modality calibration and avoid OCR-quality
filters intended for text. Scope and AI opt-out checks precede exposure. Search
DTOs preserve image asset IDs and video frame IDs/times; previews use authenticated
owned-asset reads and a bounded two-child frame decoder. Attached pictures open
attachment previews without being duplicated into the screenshot gallery. Model
settings report actual image capability, and index details distinguish old OCR-only
receipts from visual counts.

Versioned visual receipts trigger one-time startup/settings recovery for existing
successful OCR-only image/video indexes, including filename-only AVIF. Active work,
AI-disabled assets and failed retries are preserved; explicit Reindex everything
remains available. Both server and desktop must be rebuilt; the Windows installer
alone cannot add vectors to the existing deployed server.

Compatibility was checked against the user-authorized endpoint with and without
`/v1`: both embedding paths returned 768-dimensional text/image vectors and rejected
invalid image bytes; `/v1` supports model discovery and remains recommended. With
explicit approval for meeting-derived fixtures, the actual new Rust worker and
hybrid retrieval ranked the matching cat, dog and AVIF-car pictures first without
OCR/filename hints. A generated short cat/dog video verified matching-frame time
and authenticated PNG preview generation. These opt-in tests use environment-only
credentials and ignored diagnostic fixtures, never committed media/databases/keys.
The full 24-minute video was inspected for coverage, not re-embedded locally.

Remaining limits: PDF page-image visual embeddings, exact original decoded-frame
PTS/perceptual duplicate suppression parity, managed local server vision runtimes
and cross-platform hardware qualification remain open. Current server visual
inference requires an image-capable OpenAI-compatible selected endpoint. Ollama's
text embedding protocol is not silently treated as a qualified image protocol.


### OCR-only deployment and attachment status follow-up

A live API audit after 23137128 found that the deployed server still omitted all
visual receipt fields. Its recent completed image jobs had zero passages (AVIF
filename-only), and the video retained 91 OCR passages. This establishes that the
new visual protocol was not deployed there, not a successful visual worker run.
Deploy/restart the current server source before reindexing; installing the Test
Windows app does not update the Docker server.

Capabilities now advertise features.visual_index_version=1. Connected/browser
manual picture/video indexing checks that protocol before admitting any selected
batch, preserving document-only compatibility. Older servers produce an explicit
update instruction rather than another misleading OCR-only success. Lightweight
attachment receipts include visual version/count and passage count; active/failure
state wins over a prior completion. Empty results and missing visual vectors are
not labeled indexed. Video assets appear in the shared attachment list. Open
attachment details refresh on receipt changes without downloading the file again;
empty-content explanations distinguish queued work and old visual receipts.

Coverage: transport regressions exercise old/new capabilities, atomic preflight,
image/video list states and no local inference fallback; pure receipt tests cover
empty output and failed reindex preserving old vectors. Server/default and web
checks qualify source behavior, not deployment of the user's remote container.

Validation: 83 default server tests passed, plus the final authenticated receipt regression; 110 isolated frontend test files, final transport/protocol tests, TypeScript and production web export passed. No native capture/inference code changed. The deployed remote server was audited read-only and was not rebuilt or restarted in this follow-up.


### Server-owned preferences, release ranking verification and account quotas

Published baseline was verified through GitHub releases: v0.4.2 targets 2a82d129.
The released and PR7 `embeddings/ranking.rs` Git blobs are identical
(0cbb668199797aa8a95d611ca49fedb5567c36e1); the server imports that exact file.
Cosine validation, modality calibration, noisy OCR rejection and transcript anchors
are shared rather than a second independently tuned ranker. Search/Ask AI still
apply account/group/meeting/AI-selection scope before ranking. This does not claim
identical candidate windows, an unlimited corpus or a newly qualified model.

`account_preferences.rs` provides authenticated GET/PATCH /api/v1/account-preferences
on the existing private preferences/profile document. Whitelisted field patches
are serialized with workspace writes, preserve unrelated fields and increment the
same revision. Legacy whole-profile PUT saves now preserve newer fields. Supported
settings: theme, your name, speaker alignment/dots, Hide Guest default, playback
scrubbing/word highlighting/clean display, and the pinned default summary language.
Models/automation/indexing/templates/contacts/meetings retain their existing server
owners. Audio devices, OS capture, helper mode, credentials and local model inventory
remain device-owned; syncing a UI preference never starts a model download.

`AccountPreferenceSync` owns a bounded serial queue, unsaved draft, explicit
saving/error/retry state and stale-response checks. Refresh on focus/online and a
ten-second interval observes server revisions; unchanged revisions do not repaint.
Queued writes keep their original session and are not redirected after account
changes. Failed drafts stay retryable in memory, not falsely reported saved.
Account changes clear display mirrors; Local restores the pre-server preferences,
including its theme/Labs/language. These local mirrors are read caches, not the
saved authority. A closed process can lose an unsaved draft; completed server
patches persist and refresh on other clients. Older servers need rebuilding.

Manual summaries/action-only jobs use an explicit requested language or the server
account default. Automatic post-call and batch jobs snapshot that default into the
durable provider request at admission. Later preference changes do not retarget
already admitted work. Templates/prompts and explicit meeting language survive.

P3 quotas now use an additive user_storage_policy table. Administrators configure
per-account bytes in Account -> Server users, or reset to the deployment default
MEETILY_USER_QUOTA_BYTES (50 GiB if absent; maximum 100 TiB). Zero blocks positive
new reservations. Pending uploads, group assets and Trash count; all admission
paths and policy changes share the storage owner. Lowering a quota never deletes
files or invalidates an existing reservation, so retries/resumes remain possible.
Storage usage reports the effective policy. Quotas limit reserved media, not host
free space, model caches, indexes or logs; disk-space alerts/retention/purge remain open.

Coverage includes actual native Client HTTP PATCH (not only IPC mocks), authenticated
concurrent patches/account isolation/legacy-save preservation/restart, summary
request snapshot precedence, meeting+group quota reservations/concurrency/restart,
failed preference retry, late response/account-switch rejection, browser focus
refresh and restoration of Local/hardware choices. No recordings/models were used.
Hardware capture, real LLM/ranking accuracy, Unraid restart/restore and installed
client cross-platform behavior remain acceptance work. This slice does not claim
all P1/P2/P3 work is finished; the current checklist remains the acceptance guide.

Qualification for this slice: 87 default server tests passed, including real native HTTP PATCH and account/quota tests; the strengthened three-test account suite also passed actual partial-byte upload -> restart -> resume/finalize with quota zero. All 112 isolated frontend test files, final TypeScript and production server-web export passed. Optional real-model/media fixtures and full native capture/GPU inference tests were not rerun because those engines were unchanged. The isolated CUDA installer build is launched separately; source/test success is not installation, server deployment or a published release.


## ActuallyFree release audit through v0.2.26

[ACTUALLYFREE_UPSTREAM_REVIEW.md](ACTUALLYFREE_UPSTREAM_REVIEW.md) records the
shared base, each selected upstream fix and deferred P1/P2/P3 integration.
AVX2 guards preserve the server build path; participant counts and Deep Night use
the same UI/API/account scope as desktop. Import paths remain device-owned and
uploads remain pinned to their original destination. No new release/version or
installer is produced for this source review. Hardware capture, AVX2-only devices,
Docker deployment and multi-client acceptance are separate qualification steps.
