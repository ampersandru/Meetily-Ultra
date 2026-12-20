# Transcript workspace and import queue

## Meeting and recording interfaces
Meeting details has Notes, Bookmarks, Ask AI and Search in the right panel.
Bookmarks lists this meeting's bookmarks/highlights, notes, remove controls and
canonical transcript/time links. Search uses the saved keyword/semantic/hybrid
method, scoped to this meeting before vector ranking. It searches transcript
content only, with at most 25,000 canonical rows and 100 returned hits. Semantic
search requires vectors for the selected model; hybrid explicitly reports a
keyword-only result when semantic search is disabled or the meeting is unindexed.
No embedding model is loaded for an unindexed meeting. Literal find/replace,
Undo/Redo and original restore live in this panel, independently of semantic ranks.

The left editor is for segment insertion/correction/split/merge/delete. Splits
require the user to specify a recording-relative audio second; no audio boundary
is inferred. Existing speaker assignment controls retain identity ownership.
Original source audio and on-disk ASR output remain untouched. Unchanged rows keep
their IDs; snapshots and optimistic revision/content checks reject stale writes.
History is bounded to 20 operations / 32 MB; each snapshot is capped at 8 MB.
Retranscription explicitly replaces canonical rows rather than silently reapplying
edits to different audio/text. Text changes invalidate vectors/transcript caches;
summary/action-item regeneration and reindex remain explicit.

## Inline and live annotations
VirtualizedTranscriptView shows a bookmark icon for finalized segments. Selecting
text opens a portalled popup with a color selector; the captured selection remains
stable while the popup receives focus. UTF-16 offsets identify the exact selected
occurrence, including repeated phrases, Unicode, display line limits, screenshots
and word/speaker projections. Cleaned text is mapped back by whole token; unmappable selections are refused rather than attached to guessed text.
Adjacent slices with the same speaker name AND original diarizer channel share a display row even with annotation controls,
up to the configured line duration (with speaker and screenshot boundaries; pauses alone do not start a row).
Overlapping ASR windows also group when their start times remain chronological;
the display end is the maximum source end, and original timestamps stay unchanged.
Live, paginated and direct meeting converters carry optional `speakerChannel`;
known/unknown or differing channels never group by name alone. Near-live merge
and retained-text keys also include the channel. Legacy rows without provenance
retain name-based grouping; no channel is inferred or written into stored rows.
`transcript-turns.ts` retains source slices and `TranscriptTurnText` renders each
with its own canonical ID, UTF-16 offset and word timings. Bookmarks and highlights
therefore retain canonical ownership; grouping never rewrites stored rows. A single
right-edge bookmark control targets the first finalized slice of each display row,
while highlight selection retains the selected slice. Live right-panel tabs show
icons with text only for the selected tab, in a content-width tab bar.
Selections crossing source slices in one displayed row open one color popup and
save exact per-source highlight ranges. Provisional or unmappable ranges are
refused before saving. These sequential annotation writes are not transactional;
an error is reported if a later source fails. Bookmark quotes capture the full
displayed row at click time while retaining the first canonical source for linking. Streaming reveals
only visible slices. Regression coverage: `transcript-turns.test.ts` and
`transcript-turn-text.test.tsx`. Translated-only text cannot receive
an original-text highlight. Newest highlight colors win only in their own ranges.
Bookmarks are deduplicated by source segment; notes remain editable in the panel.
Legacy quote-only marks keep their earlier all-occurrences interpretation.

Text edits conservatively shift highlights wholly before/after the changed interval.
Highlights intersecting changed text are removed; undo restores them. Structural
split/merge clears affected highlights and retains bookmarks. No identity is inferred
from speaker numbers. Annotation-only writes do not invalidate text-derived data.

During a call, live-annotations.ts saves bounded drafts locally (up to 2,000 marks).
The recording panel lists them and offers nonblocking keyword search. It explicitly
explains why semantic search and find/replace require a saved meeting, avoiding a
local embedding model competing with live STT. On Stop, save_live_annotations maps
marks to canonical DB IDs only when the source text and recording-relative start
match exactly and unambiguously. Transfer is idempotent by UUID; unresolved drafts
remain local and surface a warning. An annotated short call is not discarded by
the normal minimum-duration convenience rule. No raw transcript text is changed
by saving a mark; no voice identity is guessed to resolve ambiguous source rows.

## Edited-word playback
Changed text loses obsolete word timings. Clicking it can still start the segment;
the tooltip states that this is segment-level seeking. Align words to audio is an
optional explicit operation using an installed Cohere model (Q8 preferred). It
aligns supplied corrected text without retranscribing it, on a bounded <=35-second
16 kHz audio crop. Longer segments must first be split. Nonblocking native operation/lifecycle
leases reject busy work and prevent recording/model races; decoding runs on a blocking worker. A final
revision/content check rejects results if the transcript changed during alignment.
Timing-only updates are undoable and do not invalidate translations or vectors.
The display then uses actual aligned word times for precise seeking.

Translations record their source text map; old/different text is rejected when
loading or completing a request. Annotation-only changes retain translated views.
Model output remains an alignment estimate, not a per-word accuracy guarantee.

## Staged file/folder imports
The import popup accumulates selections from multiple dialogs and recursive folders;
Clear/remove never starts inference. Main-window drops pass every path to the same
staging UI. Import is the explicit start action. Model/language/speaker controls are
visible before single-file selection. Options include speaker detection, summary +
AI title/action items, indexing after processing and filesystem creation date as
meeting date (modified date is the fallback). Dates are applied before timestamps,
metadata and database rows are created. Filename stems are automatic titles; custom
user names retain ownership, allowing summaries to supply titles for new imports.

The queue accepts appended jobs while running, each with its own saved options.
ADMISSION serializes submission and empty-queue shutdown; inference never holds it.
A single native task awaits each import. Folder scans skip symlinks/reparse links,
deduplicate files, and cap traversal at 20,000 entries / 500 audio files. Pending
jobs are capped at 500; up to 500 older terminal entries are retained on submission.
Stop-after-current finishes the active file, then cancels pending work. Closing a
route/dialog does not stop native work; app restart requires explicit Resume/retry.
Completed jobs are never retried. Meeting IDs are checkpointed before summary/index
post-processing, so retrying those failures reuses the saved meeting. A crash between
meeting creation and checkpointing can still duplicate an import on retry; the UI
asks users to check meetings first. Exactly-once crash recovery is not claimed.
Queue-specific events cannot navigate/cancel a single-file import. Watched folders
wait while explicit imports own the engine. No model failure substitutes an engine.

## Index details and verification
The clickable index badge opens meeting_tools.rs metadata: selected provider/model,
actual source/model chunk counts, dimensions, character/vector-byte counts, index
times and up to 20 stored excerpt samples. It exposes explicit reindex and refreshes
active meeting search when indexing completes. Index presence does not prove every
subsequent note/summary edit is included; only listed sources are vectorized.

Synthetic native SQLite tests cover edit history, stale writes, exact UTF-16 ranges,
idempotent/ambiguous live transfer, scoped retrieval, folder expansion and retry.
Frontend tests cover staged selections/options, right-side search/history, inline
bookmarks, exact/overlapping highlights and cleaned/display-slice projections.
The real Nano Q8 helper was also tested on the physical RTX 5080 with upstream's
public 11-second JFK sample and intentionally edited supplied text: text was retained
and 22 word timings stayed inside the audio bounds. This tests helper alignment,
not natural-meeting accuracy or the complete interactive UI. No private audio,
databases, weights or diagnostic artifacts belong in the repository.

## Unified import and watched processing follow-up
Single and multiple file/folder selections now share the staged import form and
its installed-model, language, speaker, summary/title/action, indexing and file-date
options. The start action is disabled until an installed model is selected. Long
paths are displayed as truncated filenames with full-path tooltips; grid children
and selectors have bounded widths so they do not expand the dialog horizontally.
Both live and saved Bookmarks panels filter bookmarks/highlights independently,
with both enabled initially. Filtering never removes saved marks.

Watch-folder JSON now persists autoTranscribe and the same queue Options. Older
configs retain automatic transcription and speaker detection; summary/index/date
remain opt-in. The scanner waits for stable files, submits to the durable serial
queue, and records a path as processed only after successful admission. Pausing
auto-transcription does not mark files processed. These options apply to new jobs;
already queued jobs keep their snapshot. Failed jobs are retried from the queue.

Queued imports checkpoint their meeting before selected-engine diarization, then
summary/index processing. Diarization failures or zero assignments fail the job
with the saved meeting retained; retry does not repeat ASR. Single-track imported
audio now attempts saved voice-profile matching before decoded audio is removed,
using the existing matching thresholds and enabled settings. A low-confidence or
unavailable match keeps anonymous labels. No speaker number establishes identity.

A read-only inspection of the latest three local queued imports found speaker
labels on 94/94, 116/116 and 114/115 canonical rows. This confirms labels persisted,
not speaker accuracy or successful named-voice recognition. No private transcript,
database, audio or diagnostic artifacts are included in source control.

## Playback and import defaults follow-up
Before a segment enters its textarea, the editor renders canonical words as
playback buttons, using existing recording-relative millisecond word times converted
to seconds. Text/timing mismatches or missing timings explicitly seek the segment
start; no word times are fabricated. Selecting text does not trigger playback.
The import folder picker now accepts multiple folders and passes all roots through
the existing recursive bounded scan/deduplication. Imports load the saved post-call
provider/model before enabling submission; only the explicit legacy 'live' setting
inherits the live model. Native queue defaults, including watched imports, resolve
that same post-call setting when no model was supplied.

## Audio-only MP4 imports
Media type is established with bundled FFmpeg by decoding one non-cover-art visual
frame, not the filename extension. New audio-only MP4s are stored as audio.mp4.
The meeting audio API probes legacy video-named files too, retaining the same file
as audio playback while omitting video_path. Probes run off the async runtime,
cache at most 256 path/size/mtime results, and kill timed-out processes after 15s.
Synthetic audio-only and real-frame MP4 fixtures cover the distinction; this does
not classify a deliberately black/static video track as audio-only.

## Annotation concurrency and toggle removal
Annotation add/remove/note operations do not take transcription, diarization or
indexing operation guards because they do not change transcript text or inference
inputs. Text edits, history restoration and structural changes retain those guards.
A filled bookmark icon toggles removal in live and saved transcripts. Saved removal
is undoable and uses existing canonical revision/content checks.
Editor load/mutate/live-transfer use BEGIN IMMEDIATE before any snapshot read,
avoiding SQLite's failed deferred-read-to-writer upgrade during an import commit.
Busy acquisition retries start fresh, bounded transactions. A file-backed WAL
regression holds an import writer and checks that the next editor writer waits and
then reads the committed state; it does not overwrite a concurrent transcript.
