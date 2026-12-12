# Search, workspace Ask AI, and meeting batch actions

## Embedding runtime and settings

SearchSettings owns one shared settings snapshot and renders EmbeddingSettings
once. Semantic Search is the enable switch; provider choices are Local and Remote.
The provider panel owns the one download control and saves provider changes.
Downloads are serialized natively and reuse a completed GGUF rather than fetching
it again. Failed indexing reports counts and the first failure. Full reindex
replaces each meeting atomically only after its replacement vectors exist.

The original packaged llama.cpp rejected `gemma-embedding2`; published crate
0.1.161 still lacks that architecture. llama-helper now pins utilityai/llama-cpp-rs
at ec2789616730dc5bfbd49432bfcffb86918bd101, whose llama.cpp submodule is
1579b02545274244eb159d204218d8dfab37baf0. It supports the projected 768-dimensional
output, mean pooling, and the current vocabulary API. Embedding startup initializes
the sidecar manager without requiring a prior summary. Model switching/inference
is serialized, and ping/request exchanges share one lock so replies cannot cross.
Local indexing pauses during recording. Local AI shows the selected embedding
model, installation status, helper activity, and compiled acceleration backend;
helper activity is not a GPU utilization measurement.

Windows developers should set CARGO_HOME to a short writable path before fetching
this pinned submodule (for example H:\mc). Its optional upstream web UI contains
paths too long for Cargo's Git checkout under the usual user cache. Windows CI
uses C:\mc. Deep local worktrees may also need a short CARGO_TARGET_DIR or a short checkout path for nvcc-generated dependency files. No change to model selections or user data is required.

## Index completion and recovery

Migration 20261210000000 preserves configured remote settings, converts the old
Disabled provider into the disabled semantic-search switch, and adds an opt-in
auto-index flag plus meetings.search_post_transcribed_at. A successful post-call
transcription records that timestamp. SummaryService schedules indexing natively
only after a completed summary whose start time is at or after that pass. A summary started on an older transcript cannot trigger indexing just by finishing late. The
task survives closing the meeting view. Manual and automatic writes serialize.
Missing-only backfill skips meetings already indexed for the active provider;
empty meetings remain skipped. Changing provider requires indexing that provider.
Auto-index failures are logged; Reindex Missing Meetings supplies a manual retry.

## Meeting batch ownership

All meetings opens Batch Actions from the multi-selection bar. The native
meeting_batch module owns one in-process queue of at most 500 selected IDs and
its polled status. For each meeting it awaits transcription, selected-engine
speaker identification, then summary/action-item recreation, as requested.
It reuses retranscription's source-preserving implementation and operation guard.
Selected speaker models must be installed; the batch does not choose a substitute.
A failed stage stops that meeting and continues to the next. Closing the dialog
does not cancel work. Keep the app open; queue resumption after app restart and
batch cancellation are not implemented. Summary generation uses saved model
settings, standard_meeting, and the meeting's language override. The native
action extractor recognizes common English action headings, lists, and tables;
custom/unrecognized sections stay in the summary. Existing sync_ai rules retain
manual, edited, and completed items. Raw transcript text/timing is not changed
by action extraction or indexing.

## Workspace Ask AI

The sidebar's Ask AI entry sits above All meetings. All current groups and
Ungrouped start checked. Ungrouped means meetings whose group_id is NULL.
Filters are applied in SQL before semantic ranking and keyword evidence retrieval,
not after a global top-k. The chat uses the configured summary AI and selected
embedding provider, with keyword evidence also covering not-yet-indexed records.
Chat history is isolated by the selected groups; selection is held while a request
runs. Sources link to meeting details. Answers cite numbered evidence and are
instructed to treat records as untrusted data and disclose missing evidence.
Retrieval is bounded (up to 20,000 keyword source rows and 16 final excerpts), so
it is not an exhaustive analysis of every meeting or a guarantee of LLM accuracy.
Text records are indexed by default. Attached-image indexing is opt-in as described below; audio embeddings are not enabled.

## Verification

Targeted coverage exercises provider/download deduplication, persisted auto-index,
missing versus full backfill, group defaults and selection requests, SQL group/
ungrouped boundaries, native batch submission, migration compatibility, safe
failed reindexing, completion ordering, and conservative action extraction.
The real downloaded EmbeddingGemma 2 Q8 GGUF was tested on CPU with synthetic
public-domain-style text: output is 768 finite normalized values, related text
ranks above unrelated text, and persistent-session repeats are stable.
Production frontend/native regression and CUDA installer qualification are
separate checks; no private meetings are test fixtures or committed artifacts.

Reproduce model-dependent qualification with `python frontend/scripts/test-embedding-helper.py --helper <llama-helper> --model <EmbeddingGemma-2-Q8.gguf>`; add `--expect-cuda` to require CUDA model buffers and positive GPU layer offload. This opt-in test does not download weights or use saved meetings.

The release verifier also rejects helper payloads without the native `gemma-embedding2` architecture marker. Ping alone cannot distinguish a stale native library from the upgraded runtime.

Local inference caps embedding context at 8K even when GGUF training metadata advertises 262K. Oversized single speaker turns and note paragraphs are split into bounded overlapping Unicode-safe windows before inference, retaining their tails and labels without altering canonical text.

The helper sizes each local embedding context to the actual token batch, bounded by the requested limit and 8K. Short chunks therefore do not reserve an entire advertised training context.

## Batch visibility and meeting index status
The sidebar mounts BatchProgress and ImportQueueProgress above Settings, independently of the selection dialog. It polls
the native queue once per second, shows the current stage, and expands to show all
queued/completed/failed meetings. Closing or navigating does not cancel native work;
app shutdown still interrupts it. Reindex is a fourth optional batch stage, after
transcription/speakers/summary, and replaces only each selected meeting’s index after
successful embedding. A failed earlier stage skips indexing that meeting.
MeetingHeader polls get_meeting_index_status every five seconds. This checks chunk
existence for the configured embedding model without loading an inference runtime;
it reports index presence, not a guarantee that every later edit has been reindexed.

## Category titles and saved live model restoration
meetings.generated_title stores the undecorated AI title. Summary saves and single/
bulk category moves derive Category - AI Title - YYYY-MM-DD atomically with legacy
chunk display names; removing a category restores the AI title. Manual renames retain
ownership. Legacy category/date recording titles are recognized narrowly when a new
summary supplies an AI title; no AI title is invented for older unsummarized meetings.
The saved transcription API now treats Cohere as a local provider requiring no key.
Previously its API-key lookup errored while Local AI read the DB selection directly,
leaving the selector on its initial Parakeet default. No model or recording is changed.

Verification for these updates: 48 isolated frontend files and TypeScript passed; 441 native tests passed with 13 optional/model-dependent tests ignored. New tests use synthetic queue records and in-memory SQLite data; no audio/model inference fixture was run for this update.

## Inline citations and new conversations
Workspace Ask AI offers New conversation to clear the current session thread,
draft and citations without changing group filters or meeting records. Every answer
persists its own source array with session history. Markdown prose citations become
internal numbered links, with meeting-title hover text; code, existing links and
unknown source numbers are left unchanged. Sources use collapsed-by-default details.
Transcript evidence carries its canonical transcript ID and audio start (seconds),
using existing t/ts deep links and paginated focus/seek. Legacy semantic chunks are
re-anchored to a scoped canonical row and that row replaces the evidence before AI
generation. Unresolvable legacy transcript hits are omitted; no timestamp is invented.
Indexed meeting anchors are resolved with a separate scoped query (up to 10,000
transcript rows per retrieved meeting), so older hits remain available beyond the
global keyword window. Exact text matching also supports languages without spaces.
Notes, summary and action evidence navigate to the corresponding document section,
not an invented transcript location. Retrieval remains bounded to 20,000 keyword rows.

Citation qualification: all 57 isolated frontend files and TypeScript passed. The combined CPU native suite passed 454 tests, with 14 optional tests ignored. Synthetic tests cover answer-specific links, collapsed source lists, code/invalid-reference handling, fresh conversation history, canonical row IDs/times and group filtering; no model accuracy benchmark is implied.

Older-source regression qualification: 456 combined CPU native tests passed (14 optional ignored), including a synthetic 20,000-row keyword boundary, scoped retrieval of an older indexed meeting, canonical ID/time retention and non-spaced-language matching.

Meeting-local Search, index detail/reindex popups and file-import post-processing
are owned by [TRANSCRIPT_WORKSPACE.md](TRANSCRIPT_WORKSPACE.md). Retrieval scopes to
one meeting before ranking; live search remains explicitly keyword-only.

## Attached-image embeddings and sidebar status
Search settings has an explicit Index attached images switch. Local activation
natively downloads the compatible Q8 projector (554,821,120 bytes), pinned to
Unsloth revision 031f0d4b35536f69ab3509d4893c923264fcf253 and SHA256
90e7b0238009e2954f856f2081dcf7f35af026b64c765e98f4777053e1754460. The existing
local embedding-model download is reused. Only successful completion enables the
flag; incomplete/checksum-invalid downloads never activate it. Migration resets
the earlier server-capability flag because it was not an image-upload opt-in.

Remote activation runs an actual multimodal /v1/embeddings probe: two synthetic
64x64 PNGs must return distinct finite nonzero vectors in the text-vector dimension,
and malformed image data must be rejected. Vision metadata alone never qualifies.
Changing remote settings while image indexing is enabled repeats qualification.
The wire format follows llama.cpp's documented content/image_url embedding input:
https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md#post-v1embeddings-openai-compatible-embeddings-api
Enabling Remote explicitly permits sending attached meeting images to that server;
a remote projector is managed on the server, with no local mmproj download needed.

The indexer resolves only UUID-named PNG/JPEG attachments inside the meeting images
folder, up to 500 images, 8 MB each. Local helper decoding additionally caps images
at 32 megapixels / 8192 tokens and uses MTMD with EmbeddingGemma 2. Remote images
are sent one at a time; local requests contain up to eight. Image/text vectors share
the selected model ID and dimensions. A failure retains the prior index atomically.
Image chunks carry source_id and recording-relative start_ms; the index-details
popup lists actual image counts. Missing-only backfill also picks up unindexed
attachments. Disabling excludes stored image vectors from search; full reindex
removes them. Deleting an attachment serializes with indexing and removes its
vectors. This is visual similarity retrieval, not OCR or image captioning: text-only
Ask AI receives an attachment/time descriptor, not a claim about unread image facts.

Both status boxes default collapsed, expand independently and remain mounted across
routes. Clear completed removes only successful queue entries, never meetings,
recordings, active jobs, pending jobs or failures. Sidebar rail mode hides the boxes
until expanded. Model/audio inference ownership and queue cancellation are unchanged.

Local vision inference assembles text-marker embedding rows and image patches into
one noncausal decode batch before mean pooling. Decoding MTMD chunks separately
would discard image context in a bidirectional encoder. A small pinned C++ bridge
exposes llama-ext.h's token-row lookup without compiler-specific symbol names.
Native model/projector/context/batch/bitmap ownership is RAII scoped to each bounded
request; the previous text model is dropped first. PNG/JPEG dimensions are checked
before bitmap allocation. The helper shares the existing serial inference owner
and refuses indexing during recording.

Qualification: 66 isolated frontend files, production frontend and 476 CPU native
tests passed (14 optional tests ignored). The new helper was run on the physical
RTX 5080 with two synthetic 64x64 red/blue PNGs: it produced distinct normalized
768-dimensional vectors and ranked each color query's matching image higher.
The configured remote server returned distinct 768-dimensional vectors for those
synthetic images and rejected malformed input. No private screenshots or meeting
text were sent in this qualification. This is a narrow transport/GPU/retrieval check,
not a document/OCR accuracy benchmark or complete interactive UI qualification.

## Search source filters and model management
The image-indexing switch sits directly below Semantic Search. App-managed backbone
and mmproj information and download/uninstall controls sit under the local GGUF
path (and remain available when Remote is selected). Uninstall serializes projector
and backbone downloads, indexing and inference; it stops a helper mapping the
removed model before removing fixed app-managed files/partials. Custom GGUF paths,
meeting attachments and saved indexes are retained. Removing a required local
backbone disables local semantic/image search; removing mmproj disables only local
image search. Remote configuration remains enabled when local assets are removed.
Local AI's embedding card separately reports projector installation and image opt-in.

General search includes Meetings, Action Items, Transcript, Summary, Notes, People,
Groups and Images filters, all initially selected. Native lexical filtering precedes
the final limit, and semantic source filtering happens in SQL before ranking.
Images retain their own attachment UUID and recording time rather than collapsing
into a meeting/transcript result. Thumbnails are served only through the existing
native meeting-image scope; selecting one opens that attachment in its meeting.
Images match vectors in Hybrid/Semantic modes, not filename keyword matching.

## All meetings view preferences
The Meetings page persists title/group search, group/contact filters, date preset
or absolute local-time range, sort and display limit under ultra-meetings-view-v1.
Client hydration completes before preference writes, so navigation cannot overwrite
saved choices with SSR defaults. Invalid stored values fall back to Past Month,
Newest First and Show 25; Clear filters restores all those defaults and removes
the person deep-link parameter. Batch selection and dialog state are not persisted.

Quick ranges are Past Day (24 hours), Past Week (7 days), Past Month (one calendar
month), Past Year (one calendar year) and Any Time. Relative ranges are capped at
now and refresh each minute/on focus. The popover accepts local From/To datetimes
and offers separate calendar popouts; invalid/reversed ranges cannot apply. The
ending second is included in full. Calendar-month/year arithmetic clamps leap days
and month ends. Any Time also includes undated rows.

Filtering and all six sort modes precede Show 25/50/100/All slicing. Non-date sort
modes remain one ordered section rather than being regrouped by recording date.
Select-all/shift selection use only the displayed IDs. The toolbar count distinguishes
visible rows from total matches; the page heading retains the complete library count.
Sort sits to the right of Clear filters even when there are no matches. No meeting
records, saved dates or native search/indexing settings are changed.

Coverage: meetings-view.test.ts checks preference validation, calendar bounds and all sort orders. meeting-date-range.test.tsx checks rejected ranges, explicit apply, presets and the inclusive ending day. No native schema changes.

Calendar buttons use a two-click range selection: From then To, or To then From
when opened from the ending field. The second click cannot reverse the range;
selecting both endpoints closes the calendar without applying the filter. Native
datetime picker icons are hidden to avoid duplicate calendar affordances. The
display-limit dropdown sits beside the visible/matching count. UI regressions
cover both selection directions, disabled endpoints and explicit apply.

## Video and OCR follow-up
See [VISUAL_INDEXING_AND_UPDATES.md](VISUAL_INDEXING_AND_UPDATES.md) for video/OCR
source types, frame caching, receipts, retrieval and Indexing settings ownership.
