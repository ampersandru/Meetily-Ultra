# Transcript editing, annotations, and queued file imports

## Canonical text and ownership
Meeting details exposes Edit / Find / Bookmarks alongside playback. The editor
loads all canonical SQLite rows, displays 40 per page, and supports manual insertion with explicit time bounds, text correction,
delete, split at the cursor with an explicit recording-relative audio second,
and merge with the next same-speaker, non-overlapping segment. Existing speaker
assignment controls retain identity ownership. A split inherits that row's speaker;
no voice identity is inferred from a channel number. Source audio and original
on-disk ASR files are never rewritten. Segments keep their IDs unless split/deleted;
unchanged row metadata stays intact. Changed text loses obsolete word timings
rather than attaching old word positions to new words. Split/merge retain audio
boundaries and clear their derived word timings. No model alignment is implied.

transcript_editor.rs owns transactional edits, annotations and bounded persistent
undo/redo. The first editor load stores an original snapshot for explicit restore;
restore is itself undoable. Later retranscription is an explicit replacement of
canonical text; the editor does not silently reapply corrections to new ASR rows.
Optimistic revision and snapshot tokens reject changes made in another window or
by speaker/retranscription operations. Undo rejects a different current snapshot.
Edits acquire the search-index and diarization guards without waiting and are
blocked during recording. History is limited to 20 operations / 32 MB per meeting;
each snapshot is limited to 8 MB. Large meetings beyond that limit remain readable
in the ordinary paginated view. No recordings or models are test fixtures.

Text mutations atomically invalidate embedding_chunks and transcript_chunks,
clear post-processing eligibility, and update the meeting timestamp. Reindexing
is explicit. Summary and action items are retained; users are prompted in the
editor to regenerate them. Index consumers, MCP and batch summaries order by audio
time so inserted split rows do not move to the end. Translation files record their
source texts; stale translations are omitted and an in-flight translation refuses
changed input. Older translations become ineligible after a text edit. Annotation-
only changes do not invalidate text-derived outputs.

## Find, bookmarks and highlights
transcript-editor.ts owns escaped literal Unicode-aware matching, optional case
sensitivity/whole-word boundaries, replacement and highlight pieces. Find filters
all canonical rows (not only the current playback page), counts occurrences, and
provides Replace first / Replace all. A replacement batch validates each previous
text and commits as one undoable operation; replacement strings are literal.

Bookmarks attach a note to a canonical row. Highlights save selected exact text,
a note and a yellow/green/pink color. Both persist in transcript_annotations and
can be filtered or removed in the editor. Playback displays saved marks without
changing transcript text or audio. Highlights of repeated identical text apply to
all exact occurrences in that row; offset-specific repeated-phrase selection is
not implemented. Text correction/splitting removes that row's stale highlights;
bookmarks stay on the original row. Undo restores deleted rows and annotations.
Retranscription may replace row IDs; orphaned marks are retained in history but
are not attached to a guessed new statement. Plain transcript exports do not yet
carry annotation formatting.

## File queue lifecycle
The import dialog can select up to 100 audio/video files and queue them with the
chosen model/language/speaker options. import_queue.rs owns a single native task,
awaits one guarded import at a time, and stores options/results in file_import_queue.
No heavy model work runs on the capture callback. The queue admits at most 500
pending files and retains at most 500 older terminal entries on submission.
A failed file does not stop later files. Separate queue-import-* events prevent
single-file listeners from navigating or canceling another operation. Watched
folders wait while the explicit queue owns imports.

ImportQueueProgress mounts in the main layout, polls status, expands the queue,
and links completed meetings. Closing the dialog or navigating does not stop it.
Stop after current file lets the active import finish and cancels pending entries.
Keep the app open: restart does not automatically repeat work. Resume / retry
unfinished explicitly recovers interrupted, failed and cancelled files using their
saved options; completed files are never retried. A crash after saving a meeting
but before marking the queue entry complete can leave a duplicate on retry, so the
UI asks users to check meetings first. Exactly-once crash recovery is not claimed.

## Verification
Native synthetic SQLite tests cover transactional correction and replacement,
undo/redo, stale revision/external-write refusal, Unicode split boundaries,
annotation restoration/invalidation, original restore and queue restart/retry.
Frontend tests cover literal Unicode matching, overlapping marks, UI revision/token
submission, selected highlight text, replacement batches and multi-file/model
submission. The full frontend/native suites and production compilation are run
separately; physical audio/model accuracy is not established by these tests.

Qualification for this change: all 60 isolated frontend test files and TypeScript
passed; 464 CPU native tests passed with 14 optional/model-dependent tests ignored.
The new editor/queue tests use synthetic text and in-memory SQLite, not private
recordings. Installer verification and physical model inference are separate.
