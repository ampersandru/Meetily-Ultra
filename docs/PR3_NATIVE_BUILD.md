# PR #3 native build fixes

The Windows native check exposed three blockers not covered by the TypeScript
check: MCP request method/path borrowed the buffer being extended by body reads;
the summary response match did not handle the new Embeddings variant; and the
embedding client omitted the model path required by `ensure_running`.

The parser now owns header text before reading the body. Generation explicitly
rejects an embedding response rather than treating it as text. Local embedding
startup supplies its selected model path and uses the existing STT/LLM memory
preparation policy. No provider or model selection defaults change.

Regression coverage includes fragmented-body authenticated MCP ping, wrong-token
rejection, and text-generation response type discrimination. These tests use an
empty in-memory DB and loopback test socket, never real meetings or app settings.
Windows CPU native checks pass for the app and llama-helper after the fixes.
CUDA/installer qualification is a separate integration-build step; a TypeScript
pass alone does not establish native runtime support or semantic search quality.
