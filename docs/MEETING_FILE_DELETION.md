# Meeting file deletion

The default removal keeps local files. The explicit delete-files choice passes
only a meeting ID to `api_delete_meeting`; its folder comes from SQLite.
`api/meeting_deletion.rs` resolves the folder and every other meeting reference
using native canonical identities, including existing symlinks/junctions and
missing descendants. It refuses any recording root, outside path, shared alias,
ancestor or descendant of another meeting. Unresolvable references fail closed.

The folder read, other references and related-row deletion share one SQLite
transaction. Database failure preserves the folder. After commit, a single
cleanup operation runs with `spawn_blocking`; filesystem failure returns
success for the database removal plus a warning with the folder path. The UI
refreshes the library, shows that warning and never claims all files were deleted.
This ordering avoids a surviving database meeting whose files were deleted by a
failed database operation. It does not roll back completed database removal when
cleanup fails; recursive cleanup can leave partial files for manual recovery.

Native temporary-directory/in-memory SQLite tests cover dot/parent aliases,
Windows case aliases and junctions, parent/child ownership, recording roots,
outside paths, missing folders, database constraints, cleanup failure and success.
Unix symlink coverage is platform-specific and was not run on Windows. Frontend
`tests/lib/meeting-deletion.test.ts` checks partial-cleanup and refusal messages.
No private recordings are used or deleted in these tests.

The selected folder's contents are explicitly included in the user's deletion
choice; unregistered files within it are not individually inventoried. This is
not an operating-system filesystem lock: external processes must not replace or
reassign the folder during cleanup. A crash after database commit can retain an
orphan recording folder; no durable cleanup journal is claimed.

## Optional cleanup after a verified server transfer

Recording settings offer `delete_after_upload`, false for defaults and existing
settings. Automatic recordings pin consent with their destination at recording
start. Manual transfers read consent only on first queue admission; enabling it
never applies to old packages. The native worker owns receipt creation and cleanup
independently of the invoking WebView. A crash before a receipt is committed keeps
original files. A crash during cleanup can leave partial files; pending receipts
recheck each remaining file on restart. No unregistered file or folder is removed.

Receipts in the private transfer spool inventory exact canonical original paths,
keys, lengths and SHA-256 digests. Only files inside the meeting's checked recording
folder qualify; shared/external attachments stay local. After upload, cleanup
re-fetches the destination owner's finalized meeting and requires every inventoried
asset to be complete with matching size/hash. Account mismatch, incomplete transfer,
missing meeting, changed content, changed folder, roots, aliases and another meeting's
overlapping folder retain files. A local database write lock protects ownership
checks during deletion. File hashing/removal runs off the capture thread. Local
meeting rows, text, notes, models and untransferred files are retained.

Transfer status displays cleanup completion/refusal. Failure retains remaining
files and stops automatic cleanup for that receipt; review those files manually.
The existing staged upload may still be explicitly forgotten after verification.
These checks are not an OS filesystem lock: external programs must not replace
files or reassign directories during cleanup. Completed deletions cannot be rolled
back if the status write fails. Synthetic temporary-file tests exercise changed
sources, outside-folder refusal, preserving untransferred files and idempotence.

After successful original-file cleanup, `Queue::release_uploaded_payload` removes
only staged `asset-N` media files from the verified package. The durable transfer
state, remote meeting ID and cleanup receipt remain for navigation and diagnostics.
Repeated release is safe; pending/failed packages reject release. The normal
manual “forget uploaded transfer” operation can later remove that small receipt.
