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
with evidence and index details. Unsupported legacy Office formats are filename
only, as on desktop.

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
