# Video frame indexing, OCR and Ultra updates

## Visual indexing

`media_index.rs` owns native settings, sampled-frame extraction, OCR downloads and
frame previews. Migration 20261212010000 stores settings, per-import video opt-outs,
provider-specific indexing receipts and frame artifact references. Defaults: video
and OCR off; 3-second sampling; near-duplicate suppression on; Auto GPU decoding
with CPU fallback. Frame extraction uses the existing bundled FFmpeg on Windows and
macOS, not the transcription decoder or an audio embedding path. Windows D3D11VA
and macOS VideoToolbox acceleration depend on codec/driver support; embedding
inference retains its independent selected local/remote backend. VectorDash's
8x8 RGB/color-difference method informs duplicate suppression. Its Windows-native
Media Foundation decoder is not copied into Ultra.

An index worker holds INDEX_LOCK through extraction/inference/replacement. FFmpeg
runs as a bounded child (60-second deadline per probe/sample, killed on timeout),
with `-an -sn -dn`, an explicit visual stream and a 1024-pixel width cap. Sampling
seeks to each interval, but stores the decoded frame's reported presentation time,
normalized to playback start, rather than assigning guessed interval timestamps.
Maximum 20,000 sampled frames / 1 GB retained frame bytes per video; long videos require a larger interval.
Near-identical frames are omitted, so this is sampled scene retrieval, not every
frame recall. CPU fallback is explicit and can be disabled.

Frames stage in an owned temporary generation under the meeting's `.search-frames`.
Failed extraction/inference/transaction drops that generation and retains the old
index. After the transaction swaps vectors/frame references, it retains the new
generation and deletes only unreferenced generated directories within the verified
meeting cache. Image/video vectors and OCR text use the selected EmbeddingGemma 2
space. Local frames need the downloaded image projector; remote activation requires
the existing actual-image capability test. No video audio vectors are created.

The optional ocrs/RTen CPU engine reuses a native cached engine. Downloads are two
pinned, size/SHA-256 checked models (~12 MB), activated separately by the user.
Models target English/Latin text; OCR errors are labeled in evidence. Models and
license notices come from baras-app/ocr-models revision
2854720fdf7218273b85010d49302765476e16fc (Robert Knight's unmodified CC BY-SA 4.0
models). The original S3 host returned 403 during qualification. Uninstall removes
only managed OCR models, disables OCR, and waits for indexing/download ownership.
FFmpeg is shared packaged recording/import infrastructure, so its uninstall control
explains why it cannot be removed independently; no extra FFmpeg download is needed.

## Retrieval and imports

`embedding_chunks` stores `video`, `video_ocr` and `image_ocr` with source UUIDs and
millisecond timestamps; canonical transcript/audio is unchanged. General search
adds Video (initially selected), thumbnails and fractional-time autoplay links.
OCR supports keyword as well as vector retrieval; filters/group scope apply before
results are returned. Workspace Ask AI and MCP use these shared records. Raw visual
matches are identified as visual similarity evidence, not invented captions; Ask AI
can use OCR text but has no new vision-language captioning model. Sources preserve
frame times for navigation. Existing context/result limits still apply; retrieval
does not send every indexed image or video to the chat model.

File/folder imports persist `indexVideoFrames` with their queued options. YouTube
adds summary/title/action items, indexing, frame indexing and upload-date options;
upload date is interpreted as local midnight because YouTube supplies a date only.
Post-processing is native, so closing a dialog does not own completion. Video opt-in
requires enabling its backend in Indexing settings first. Reindexing after option
changes uses receipts, so videos with no retained frames and images with no OCR
text do not loop forever in missing-only recovery. Settings keep the existing
`search` route ID for deep-link compatibility but display **Indexing**.

## Progress and updates

`activity.rs` owns a process-wide bounded history, polled above Sidebar Settings.
Indexing, video sampling, OCR/update downloads, post-call transcription, speaker
identification, YouTube import and summaries expose native worker lifetimes alongside
existing import/batch queues. Clearing finished rows never cancels work. This history
is session-only; file import queue recovery remains durable in its existing table.

`ultra_updates.rs` checks only ampersandru/Meetily-Ultra GitHub releases. About exposes
Release/Beta channels, release notes/history, startup checks, idle auto-install and
manual check/download/install. Defaults are opt-in. The native owner streams downloads,
verifies GitHub's SHA-256/size, stores a native receipt and rechecks it before launch.
It selects the exact macOS architecture or current Windows CPU/CUDA variant; missing
CUDA assets do not downgrade to CPU. No inherited updater feed or signing secret is
used. Recording/background processing blocks install. Windows launches the verified
NSIS installer then exits; macOS opens the verified DMG for manual drag-to-install.
Startup/idle checks run natively, independent of the About WebView. Installers remain
unsigned/ad-hoc signed; digest verification is integrity, not code signing.

## Verification

Targeted tests cover RGB deduplication, FFmpeg decoded frame timestamps and scene
selection on a generated silent two-scene MP4, OCR group/source/time retrieval,
update version/channel/digest/backend gates, Video navigation and settings persistence.
The ignored OCR fixture test requires explicit pinned models and a generated image.
No private meeting fixtures, databases or models belong in Git. See the PR for
executed checks and platform-specific qualification limits.

Executed on Windows: 73 isolated frontend test files, standalone TypeScript and
production Next export passed. CPU native suite: 488 passed, 15 opt-in ignored.
The OCR opt-in test additionally ran and recognized the generated Invoice VX-5103
fixture using both checksum-verified downloaded models. The silent two-scene MP4
regression exercised actual FFmpeg CPU decoding and fractional presentation times.
Final native compilation checks use the locked dependency graph. GPU video decoding,
macOS runtime behavior and update installer launch were not physically qualified;
the current follow-up is not published or installed automatically. Local CUDA installers are development builds, separate from GitHub release publication.

## Queue controls and navigation follow-up

Image/video/OCR options now share one Image and Video Indexing section below
Semantic Search. Enabling OCR downloads missing pinned models natively before
activation. Meetings Show 25/50/100 now paginates with controls above and below;
Show All bypasses pagination, and changing filters resets the page.

Activity uses a task-local parent identity: nested extraction/embedding stages
update the parent progress instead of appearing as independent running jobs.
A right-side expanded panel is portaled outside the collapsible Sidebar; imports,
batch queue entries and native jobs expose individual/all Pause, Resume and Cancel.
Pause/cancel is cooperative at safe stage boundaries. Existing cancellable import,
transcription and summary owners receive targeted cancellation. Queued paused
items do not start; cancelling one import cannot stop a different activity's engine.
YouTube downloads kill only their owned child tree and resume partial files with
yt-dlp --continue after a pause. Inference and SQLite transactions are not dropped
mid-operation. Finished stages/recordings remain saved after cancellation.

YouTube's dialog closes/minimizes without cancellation; its completion is separate
from the shared import hook's earlier transcription-complete event. Selected summary
and frame indexing must finish before the YouTube job completes. A minimized job
does not force navigation. Only explicit Cancel requests cancellation.

A per-meeting single-flight owner reserves indexing before the global index lock.
Concurrent automatic, YouTube and manual requests join its result instead of
performing duplicate extraction/inference. Index buttons poll admission IDs and
remain disabled while that meeting is queued/running. Failed replacement keeps the
previous index, and cancellation is checked before committing replacement vectors.

Regression coverage includes nested progress ownership, queued pause/cancel/resume,
index request coalescing without a second inference, and expanded-panel controls
whose minimize action does not cancel work. Native/GUI histories remain session-only;
file-import queue statuses remain durable in SQLite.

## YouTube import stack ownership

Windows crash dumps from the 0.4.1 development installer showed stack overflow
(0xc00000fd) in `_alloca_probe`, with Tauri async-response/spawn frames. The YouTube
command now heap-pins its tracked workflow and its transcription and meeting
post-processing child futures. This bounds state carried through the IPC spawn
boundary without increasing thread stack sizes or changing activity cancellation.
A native type-size regression checks the actual YouTube IPC future against a 64 KiB
budget without constructing an app, downloading media, or invoking models. A passing
size check does not qualify an end-to-end network/model import.

## Activity panel and remembered import choices

The compact card shows the current job's progress (indeterminate until a percentage
is available), with Clear/Expand at opposite footer edges. Clear removes finished
rows only. Controls use accessible pause/resume and red cancel icons. Minimize is
in the panel footer; outside clicks dismiss without cancelling work.
File and YouTube processing preferences persist independently in WebView local
storage, with shared remembered model/language/speaker choices. Fresh installations
still default imports to the post-call model. No paths, URLs or titles are retained.
Invalid/unavailable storage falls back safely. Video indexing is the last file
processing option. Targeted tests cover dismissing without cancellation, compact
progress, option order, remount persistence and malformed preferences.

## Meeting search and annotation retrieval

Meeting Search accepts an explicit Hybrid/Semantic/Keyword override without
changing the global preference. Semantic/hybrid queries rank only this meeting's
active-model transcript, image and video/OCR vectors, respecting visual indexing
switches; visual results retain source IDs and fractional playback times. Keyword
search remains canonical transcript text. Find/replace remains exact text only.
Bookmarks has a local text filter over notes, selected text/segment text and speaker.
General search adds Bookmarks/Highlights, both initially selected. Keyword retrieval
reads annotations immediately; reindexing embeds notes and quoted/bookmarked text
with annotation IDs and segment times. Missing-only backfill detects annotations
without vectors. Editing annotations invalidates only their vectors; retrieval also
checks live source content to reject stale/deleted annotation vectors after a racing
index replacement. Existing indexed transcript/image/video rows remain usable.
Tests cover method forwarding, image/video navigation, meeting scoping before
ranking, annotation filters before limits, note/text matching and canonical times.
No network-video or production embedding model fixture is needed for these tests;
the native visual retrieval test uses a controlled local embedding HTTP response.


### Retrieval quality and query-state qualification
Text queries retain EmbeddingGemma's `task: search result | query:` prefix and
indexed text retains `title: ... | text: ...`; images have no text-task prefix.
See https://gemma.ai/models/embeddinggemma/inference/ and
https://arxiv.org/html/2610.37364v2 for mean pooling, projection and L2 normalization.
Cosine is a ranking signal, not a relevance probability. Saved meeting diagnostics
found higher background similarity for OCR than transcript text despite valid unit
vectors and distinct query embeddings. Shared ranking validates vectors, suppresses
logo/isolated-character OCR, and compares query-specific excess over each modality's
background mean (each meeting contributes equally). Tiny or flat candidate sets
retain raw scores. This is an application ranking heuristic, not a model requirement
or a calibrated confidence score. It cannot guarantee relevance for every query.

Canonical transcript projection requires contiguous source text instead of a bag
of common words. Meeting search clears stale results and resets scroll on each
query/mode change; evidence labels distinguish transcript, recognized text and
visual similarity. Existing indexes benefit immediately; reindexing is optional to
remove previously stored logo-only OCR. New OCR indexing skips those fragments.
Five ranking unit tests cover normalization, OCR quality, source anchoring and
modality/meeting weighting. An opt-in, read-only private-meeting replay can inject
freshly computed query vectors via MEETILY_RETRIEVAL_DB,
MEETILY_RETRIEVAL_QUERY_VECTORS and MEETILY_RETRIEVAL_MEETING; private data and
vectors must never be committed. This replay establishes query-dependent ranking
on that corpus, not general retrieval accuracy or an installed-app UI check.

Executed qualification: 75 frontend test files passed in isolated Bun processes;
TypeScript passed, including a final targeted rerun after moving pointer capture to
the stable grid. CUDA native tests passed 509 checks with 16 opt-in tests ignored.
The authorized private-meeting replay then passed separately using actual saved
index rows and newly generated local-model query embeddings: Google hybrid top was
a transcript at 920.045 seconds, doorbell top was video/OCR at 219 seconds, and
semantic top locations differed. No recording, database or index was modified.
