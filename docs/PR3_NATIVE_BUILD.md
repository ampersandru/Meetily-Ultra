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


## Windows MCP regression-response framing
The installer gate intermittently failed at the test client's `read_to_end` with
Winsock 10054. That client waited for TCP closure even after the server's framed
HTTP response was complete. Tests now read/validate headers and exactly
Content-Length bytes, retain the five-second deadline and await the server task.
They still fail on connection errors before completion, truncated bodies, wrong
status, wrong JSON-RPC ID/result or missing authentication. Authenticated fragmented
requests repeat 16 times; duplex regressions prove response completion while the
writer is still open and rejection of a truncated body. No production MCP endpoint,
authentication behavior or application feature is changed by this test correction.

Executed qualification: the full CUDA native suite passed in normal parallel mode (515 passed, 16 opt-in tests ignored). Ten additional parallel MCP-module runs passed, exercising 160 fragmented authenticated requests plus wrong-token, open-connection completion and truncated-body checks.
