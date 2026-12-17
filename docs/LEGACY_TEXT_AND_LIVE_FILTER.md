# Legacy attachment text and live Guest display

Document text extraction accepts strict UTF-8 (with optional BOM), BOM-marked
UTF-16 LE/BE and Windows-1252 / Latin-1 printable text. Invalid UTF-16 and binary
control bytes fail explicitly. No lossy replacement, charset guessing for other
legacy encodings or source-file rewrite occurs. The standalone decoder has
synthetic Unicode, Windows-1252, truncation and binary rejection tests.

The live recorder offers Hide Guest turns. This is display-only, defaults off,
retains named/overlap/You turns, and never changes saved/exported transcripts.
`live-transcript-filter.test.ts` verifies preservation of the original array.

The optional persistent transcription preference Always hide Guest segments initializes each new desktop/browser call; the live checkbox overrides only that call. It remains display-only and preserves original rows/audio/exports. Guest can be unidentified or uncertain speech, noise or hallucination; it is not guaranteed spurious content.
