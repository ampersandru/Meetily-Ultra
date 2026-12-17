# Attachments, document retrieval and group dashboards

`attachments.rs` owns app-managed copies with exactly one meeting/group owner.
Migration 20261213010000 adds attachments and separately versioned passage vectors;
meeting attachments inherit their current group through a SQL join. Direct group
attachments remain independent. Deleting a selected attachment cascades its passage
records and removes only a UUID-owned app storage directory, never the original.
Owner deletion cascades metadata; orphaned managed copies are not yet garbage-collected.

Document Indexing is below Image and Video Indexing. Missing local text embedding
models are prepared natively before enabling; PDF/Office parsers are bundled, so
there is no Python/Java/Office prerequisite download. Existing visual activation
prepares the projector/OCR models as before. New document attachments auto-index
when enabled. Image/video attachments use the visual backend's existing switches.
Remote embeddings send extracted passages or derived frames to the configured server.

`document_parser.rs` independently adapts the passage/page/slide/sheet recipe from
[VectorDash retrieval](https://github.com/ampersandru/VectorDash/blob/main/docs/RETRIEVAL.md).
PDF embedded text is extracted per page; DOCX includes body/header/footer text;
PPTX retains numeric slide order; XLSX retains worksheet labels, cell addresses,
shared strings and cached values, without executing formulas/macros or following
external relationships. Text passages overlap (1,800 characters / 180 overlap).
Legacy DOC/XLS/PPT and other unsupported formats are filename-only. Scanned PDFs
without embedded text require the optional page-image setting for visual matching; PDF page OCR is not implemented.

Parsing uses the same executable's `--meetily-extract-document` mode before any
Tauri, database, model or app-session initialization. The parent owns/kills the
parser after 60 seconds and bounds stdout to 32 MB. Input document limit: 64 MB;
OOXML: 10,000 entries, 8 MB per entry, 64 MB total selected XML, compression ratio
250; entities/DTDs are rejected. Text cap: 16 MB / 20,000 passages / 5,000 PDF pages.
PDF internal allocations are not a strict process-memory sandbox. PDFs/Office are
never opened as executable content during indexing. The native parser dependencies
are pinned in Cargo.lock (`pdf-extract` 0.12.1 / `quick-xml` 0.39.4).

Search currently bounds a scope to 20,000 candidate passages and the attachment
list to 2,000 rows; it is not an unlimited corpus-recall guarantee. Disabling new
indexing retains already indexed evidence; group selection or Delete excludes it.

Native attachment batches retain ownership after a WebView closes. Index/delete
share a serial lock; queued/indexing IDs are not re-admitted. Activity checkpoints
apply cooperative pause/cancel between safe stages, not within inference/writes.
Interrupted statuses become retryable on startup. Replacement chunks commit in one
transaction; failed parsing/inference retains the previous index. Media caches use
owned temporary generations; success retains referenced previews and removes only
unreferenced generated directories. Videos embed sampled frames only, never audio,
using the existing GPU/CPU FFmpeg route, duplicate suppression and optional OCR.
Retained-frame budget is 2,000 per attachment, 1 GB generated frame bytes.

Search, meeting/group Ask AI, workspace Ask AI and MCP use shared `retrieve` SQL
scope predicates before ranking/truncation, the active model identity/dimension,
and page/slide/sheet/time references. The strongest matching passage/frame per
attachment is retained before the result limit, preventing long files from filling
every result slot. General search blends attachments with meeting results instead
of appending them beyond an already-full limit, and adds Attachments selected by
default. MCP exposes `search_attachments` with optional meeting/group scope and adds
attachment evidence to `search_meetings`. Meeting AI gets its attachments only;
group AI gets direct + inherited attachments with `ai_enabled=1`. Group selection
does not remove files from other search/AI scopes. Workspace citations preserve
attachment/group identity for correct source links. All retrieved content remains
untrusted evidence; excerpts are bounded, not complete-file claims.

Meeting Search opens from the control beside Translate; Attachments is the right
panel tab after Ask AI. The shared attachment panel supports upload, previews,
meeting links for inherited files, select-all and batch Index/Delete. Group Search
includes its meetings and attachments with three search modes. GroupLayout persists
per-group order, visibility, collapsed state and size in WebView local storage.
Drag/drop reorders widgets; pointer resize and width controls change grid spans;
ResizeObserver-derived row spans densely reflow neighbors within the available
window. Narrow widths stack widgets in one column. Defaults place Search after Time
and Attachments after group AI. Reset restores this order and visibility.

Qualification uses generated PDF/Office/text fixtures and controlled embedding
vectors; no private documents, databases, model binaries or diagnostics are committed.
Native tests cover extraction locations, entity rejection, scoped selection before
limits, deselected AI evidence, cascading deletion and managed-path guards. UI tests
cover default batch selection, group AI selection, search modes and layout storage.
Actual GPU media indexing and macOS document-worker execution need physical checks.

Executed on Windows: 75 frontend test files ran in separate Bun processes;
standalone TypeScript passed. The locked release CUDA native suite passed 504
checks, with 15 opt-in hardware/model tests ignored. Generated fixtures exercised
real PDF text extraction, DOCX body/header/footer, numeric PPTX slide order, XLSX
shared strings/cached values, scoped keyword and controlled semantic retrieval,
selection isolation, result diversity and attachment IPC stack budgets.
The local installer pipeline additionally smoke-checks the newly built executable's
isolated text/Office worker before packaging; that build result is separate from
these tests. No installed-app UI, macOS runtime or production document-corpus
accuracy claim is made by the generated-fixture qualification.


### Layout and meeting-panel corrections
Widget movement uses pointer capture rather than HTML5 drag events: Tauri's native
Windows file-drop handler owns those events, and disabling it would break imports.
Reordering uses the target's original position so moving downward works as well as
upward. Focused handles also support Up/Down arrows. Pointer and keyboard tests
cover persisted ordering. Inactive meeting-panel tabs retain accessible names and
tooltips but show only icons; the selected tab shows its title to fit narrow panels.


### Durable layout preferences
Layouts now load from `group-layouts.json` in Tauri's application settings store,
with one key per group. Existing WebView localStorage layouts migrate when no
native value exists. Hydration must finish before writes or attachment-focus
expansion; serialized explicit saves prevent older resize writes from overwriting
newer state. Done waits for disk saving and stays in edit mode with an error if
saving fails. The Done/Edit control follows visibility controls at the right edge.
Still open defaults to a 420px maximum scrollable content height; explicit user
resizes override that cap. Tests clear WebView storage before remounting to verify
native-store restoration, group isolation, focus after hydration and the cap.
Installed-app restart behavior still requires manual qualification.


### Group annotations and default layouts
`get_group_annotations` joins current group membership, annotations and canonical
transcript segments without loading full transcript documents or using the search
index. GroupBookmarks displays notes/quotes, meeting titles, speakers and timestamp
links; both annotation kinds are selected initially. Local search matches every
query term across these fields. Annotation/transcript changes and group membership
changes reload the panel, with stale responses discarded. The list is scrollable.
SQL qualification covers group isolation, orphan exclusion and moved meetings;
frontend checks cover both filters, search, source links and annotation refresh.

In Edit layout, Set as default layout offers New groups only or All current and
new groups. The native settings store serializes default changes with per-group
writes. New-only snapshots all existing groups (including never-opened groups and
legacy WebView preferences) before replacing the inherited default; apply-all writes
the chosen layout to every current group. New widgets are still appended when
loading old templates. Independent later group edits override the saved default.
Tests cover both scopes and preservation of existing customized/legacy layouts.

Qualification for this addition: seven targeted frontend checks and TypeScript passed; native CUDA tests passed 510 checks with 16 opt-in tests ignored. No installed-app UI check or new installer build was performed.


### Optional PDF page images
Document Indexing includes default-off **Embed PDF page images**. Migration
20261214010000 persists it independently of general image/video indexing. Native
activation requires semantic search and a selected embedding model, then prepares
the local backbone/projector or verifies remote image support before saving opt-in.
Remote PDF pages are sent to the explicitly configured image-capable server.
Uninstalling a required local embedding asset disables this option as well.

PDF attachments retain extracted text passages and additionally rasterize every
page through bundled `hayro` 0.10.0 (pure Rust CPU renderer, no PDF runtime download).
`document_parser::child_main` handles `--meetily-render-pdf` before app/DB setup;
the parent owns/kills it after 180 seconds. Each page is white-background PNG with
a 1,024px longest edge and has its own image vector, page label and managed preview.
Rendering caps input at 64 MB, pages at 5,000 and generated PNGs at 512 MB; child
isolation/timeouts do not provide a strict memory sandbox. PDF syntax/resources may
still exceed child memory. Rendering uses a fresh resource cache per page. Text and
image chunks commit together, preserving the previous index on any failure; owned
temporary previews are discarded on failure. Cooperative pause/cancel checkpoints
are before rendering and between page embeddings. Activity reports each page.

Existing PDFs need manual reindexing to gain page images; disabling the setting
affects subsequent indexing, with existing evidence retained until reindex/delete.
Attachment retrieval already serves these page-specific vectors and previews to
meeting/group/global search and scoped AI/MCP citations. Visual-only evidence is
explicitly labeled; it does not pretend to be extracted text or OCR. Scanned pages
can be matched visually but do not gain searchable text through this setting.
Generated two-page fixtures verify every page renders, bounded nonblank pixels,
and retained page-specific text; malformed-PDF and default-off persistence tests
cover failure/settings behavior. UI tests cover activation and failure rollback.
Real embedding/GPU quality, installed-app flow and macOS rendering remain unqualified.
The pinned renderer requires Rust 1.92+; release workflows already use 1.97.1.
Reference: https://docs.rs/hayro/0.10.0/hayro/ .

Executed qualification: Document Indexing UI checks and TypeScript passed. Native CUDA suite passed 513 checks serially (16 opt-in tests ignored), including the real generated two-page render/text fixture. The initial parallel run passed 511 checks but two existing MCP socket tests reported Windows connection resets; both passed in the serial rerun. No installer build or physical GPU inference test was run for this addition.


### Context-aware attachment drops
The single root Tauri drop listener resolves the current URL at drop time. Meeting
and group detail routes send all dropped paths to `add_attachments`; All meetings
and other routes retain recording import. The native command accepts optional paths
or opens the existing picker when omitted. Both paths validate the same owner,
regular-file/size/count limits and UUID-owned storage, then admit auto-index work
natively according to Document/Image/Video Indexing opt-ins. Dropping does not enable
remote uploads or download models behind disabled settings. The overlay names the
attachment destination, failures never fall through to new meeting import, and an
attachment-change event refreshes the destination panel immediately. Route tests
cover both owners, static-export paths, multi-file drops and failed upload isolation.
Physical native drag/drop and installer verification remain manual checks.

Global search's source filter also provides Select All and Select None. Both
update the same sourceKinds state used by native retrieval and visible results;
Select None sends an explicit empty filter rather than falling back to all types.
The global-search test covers both bulk selections and their native arguments.

Executed qualification: five targeted frontend checks and TypeScript passed. Native CUDA suite passed 513 tests serially with 16 opt-in tests ignored. No installer build or physical drag/drop test was performed for this update.


### Damaged PDF recovery and visual-only results
Text extraction retries structural cross-reference errors by fixing only the final
numeric `startxref` pointer in an in-memory copy, then revalidating/extracting with
the PDF parser. The original source stays untouched. Recovery selects only the
newest traditional xref after all objects; it does not roll back incremental
revisions or reconstruct xref streams. Existing 64 MB/60-second child limits apply.
If that fails, an explicitly enabled PDF page-image option still runs the independent
Hayro renderer (which has its own best-effort xref repair). Successful images commit
with a visible amber Indexed with warning notice: extracted page text is unavailable.
No-text/scanned PDFs receive the same clear qualification. Without visual opt-in,
or if rendering/embedding fails, indexing fails explicitly and previous chunks remain.
Non-PDF errors never take the PDF visual fallback. Warnings are stored in the existing
attachment error field alongside indexed status and cleared by a fully successful
reindex; they are not treated as failed queue items.

Generated regressions corrupt startxref to reproduce the strict-parser failure,
verify recovered text/page images and unchanged source bytes, and cover opt-in,
non-PDF isolation and UI warning presentation. Recovery is best effort; encrypted,
truncated or otherwise unsupported PDFs may still require an external repaired copy.
Workarounds checked against QPDF's documentation: `qpdf input.pdf repaired.pdf`
rewrites structure and attempts recovery by default (warning exit code 3 can still
produce output). Keep the source and inspect the repaired file before re-uploading.
Saving/printing a new PDF copy is another manual option, but may lose forms,
annotations or searchable text. No external repair executable is downloaded/run.
Reference: https://qpdf.readthedocs.io/en/stable/cli.html .

Executed qualification: attachment warning UI checks and TypeScript passed; the final CUDA suite passed 516 tests in parallel with 16 opt-in tests ignored. The generated PDF reproduces the original strict-parser xref failure, recovers both pages' text/images without source changes, and rejects rollback past a newer broken xref-stream revision. Actual user PDFs and physical GPU embedding accuracy were not tested.


### Owner-folder storage and safe meeting selection
New uploads/drops save to `<meeting folder>/attachments/<attachment UUID>/<original filename>`.
Meetings without a folder receive one under the configured recordings location.
Direct group attachments receive a stable, automatically created folder under
`<recordings>/Groups`; the group folder path is persisted independently of group
name/preference changes. Migration 20261214020000 adds group folder_path and an
attachment owner_storage flag. Legacy app-data attachment copies stay readable and
deletable; they are not bulk-moved or duplicated during upgrade. Current owner
folder paths resolve original files, generated previews and indexing caches alike.
Moving a meeting's folder with its contents and updating its folder_path naturally
moves the owner-stored attachments too.

Meeting batch checkboxes default empty, retain only deliberate selection on refresh,
and never write ai_enabled. Meeting/global search and meeting AI remain independent
of those batch checkboxes. Group selection retains its existing AI inclusion meaning.
Delete requires confirmation explicitly mentioning saved files. Native deletion
holds the attachment/index lock, validates the UUID leaf, canonical parent and
symlink/reparse guards, removes only that attachment's directory, then cascades its
DB/index records. A file removal failure leaves the row for retry; a subsequent DB
failure permits a metadata-only retry. The meeting/group folder, recording files,
other attachments and original import source are retained. New group-folder orphan
cleanup after deleting an entire group remains outside attachment deletion.

Generated native fixtures cover existing meeting folders, stable group creation,
managed source/preview paths, cascade deletion and retained sibling/recording files.
UI tests cover empty meeting selection, unchanged AI inclusion and canceled/confirmed
deletion. Physical install, OneDrive/junction behavior and legacy file relocation
remain manual checks; no private attachment data is committed.

Cloud-folder reparse attributes alone are accepted for OneDrive compatibility;
name-surrogate links and canonical redirection outside the owner's attachments
container are rejected. Confirmation snapshots the selected IDs, so later selection
changes cannot change the pending deletion target list.

Executed qualification: both attachment UI tests and TypeScript passed; the final CUDA native suite passed 517 tests in parallel with 16 opt-in tests ignored. File-system checks used temporary generated files, not installed-app recordings. No new installer was built.


Group row/detail menus expose Open Group Local Folder through a native command
that resolves or creates the persisted group folder before asking the OS to open it.
Successful meeting drops select the Attachments panel while preserving playback
query parameters. If navigation changed during upload, the prior meeting's upload
does not redirect the new page. The route helper regression covers that race.

Release qualification: 77 isolated frontend test files, TypeScript and 517 CUDA native tests passed (16 opt-in tests ignored). Group folder opening needs physical OS UI verification. v0.4.2 packages are built separately after merging.

Current server follow-up contracts, tests and limits are documented in
[SERVER_NEXT_PHASE.md](SERVER_NEXT_PHASE.md), including contact transfer, profile
Labs, completion automation, transcript editing/translation and document extraction.
