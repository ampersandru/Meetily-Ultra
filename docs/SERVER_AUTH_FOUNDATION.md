> Historical authentication slice. The current implementation, verification and
> remaining scope are documented in [SERVER_CLIENT_IMPLEMENTATION.md](SERVER_CLIENT_IMPLEMENTATION.md).
> Statements below about unavailable library/browser/inference features describe
> the initial commit, not the current draft.

# Server authentication foundation

This is the first slice of [SERVER_CLIENT_PLAN.md](SERVER_CLIENT_PLAN.md), not the
completed server product. It adds a Tauri-independent Rust authentication server,
multiple accounts, and General Settings > Meetily Server address/login controls.
The desktop continues to use its local library, capture and model configuration.
No existing recording or database is migrated, exposed or uploaded.

## Ownership and data flow

- `server/` is an independent Cargo workspace: Axum HTTP API, SQLite users/sessions,
  bounded blocking Argon2id jobs, loopback listener by default, Docker packaging.
  It does not compile Tauri, audio backends or inference engines.
- `server-client/` is a root workspace library. It sends credentials only to an
  explicitly entered HTTPS URL (HTTP allowed for loopback development), rejects
  URL credentials/query/fragment, disables redirects and bounds response size and
  request duration. Test it separately from desktop/native model builds.
- `frontend/src-tauri/src/server_connection.rs` owns a process-local client. Its
  serialized async session manager prevents account changes during administration.
  Tokens and passwords never cross back to the WebView or enter persisted settings.
  An app restart requires a new login. WebView reload can recover public metadata
  from native state. Remote sessions expire after twelve hours.
- `frontend/src/lib/server-connection.ts` mirrors public DTOs/IPC. The General
  Settings card collects server URL, username and password, clears passwords on
  submit, and saves only the successful address/username profile. Administrators
  can create admin/member users and disable other accounts. Member UI has no
  account administration; the server enforces permissions independently.

The server stores only salted Argon2id password hashes and SHA-256 token digests.
Random 256-bit bearer tokens are returned once to the native process. Sessions
survive server restart, are capped at ten per account, and are invalidated by
logout, expiry or account disabling. The first admin is created atomically on
startup from a password file; subsequent starts never reset an existing account.
There is no public registration/bootstrap route or default password.

Hashing uses two permits, acquired before `spawn_blocking`; the blocking closure
owns its permit through completion even if its HTTP request disappears. A global
30-attempt/minute login budget bounds authentication abuse without trusting proxy
headers. Unknown usernames still verify a dummy Argon2 hash. The global budget can
temporarily affect all users under attack; per-source limits at the reverse proxy
and a more granular limiter remain future work.

Capabilities return a distinct `user:<id>` scope and explicitly report unavailable
remote-library/upload/inference features. Future caches must also include server
identity. This does not prove meeting-level isolation: there are no remote meeting
APIs yet. Private owner-scoped content and explicit sharing are required before
those APIs ship. Account administration must not implicitly grant content access.

## Run locally

From the repository root, create a private password file containing a unique
password of 12–1024 UTF-8 bytes, then set:

```powershell
$env:MEETILY_ADMIN_USERNAME = 'admin'
$env:MEETILY_ADMIN_PASSWORD_FILE = 'C:\private\meetily-admin-password.txt'
cargo run --locked --manifest-path server/Cargo.toml
```

The default address is `http://localhost:8179`; data goes to `./server-data`.
`MEETILY_DATA_DIR` changes the storage root and `MEETILY_BIND` changes the listener.
Protect the data directory and secret file using OS permissions. After bootstrap,
remove the bootstrap secret from the deployment configuration. Password reset,
forced password change, re-enable, MFA and account recovery are not implemented;
preserve administrator access and backups during this preview.

In desktop General settings, enter the URL and administrator login, then create
separate member accounts. Each person signs in with their own credentials. The
card explicitly says that meeting storage and recording remain local in this slice.

## Docker preview

Create `server/secrets/admin-password.txt` (ignored by Git), then run:

```text
docker compose -f server/compose.yaml up --build -d
```

Compose binds the published port to host loopback. Put a trusted HTTPS reverse
proxy in front before remote access; never expose this HTTP listener directly to
the Internet. The container uses UID/GID 10001, a read-only root filesystem and a
persistent `/data` volume. The build context allowlist excludes models, recordings,
databases, signing files, diagnostic artifacts and the bootstrap secret. GPU
runtime and the meeting web UI are deliberately absent from this authentication
image. Future production images need qualified base-image digests and resource
limits appropriate to inference workloads.

## HTTP contract

All routes except `GET /healthz` and `POST /api/v1/session` require bearer auth.
Responses use `Cache-Control: no-store`; there is no cross-origin browser access
or cookie-session contract yet. Browser login/CSRF protection will be a separate
step when the shared web UI is adapted.

| Route | Behavior |
| --- | --- |
| `POST /api/v1/session` | Username/password login; returns token, public user and Unix expiry seconds |
| `DELETE /api/v1/session` | Revoke current session |
| `GET /api/v1/me` | Current active user |
| `GET /api/v1/capabilities` | API version, user scope, implemented features |
| `GET /api/v1/users` | Admin-only public account list (initial limit 1,000; no password hashes) |
| `POST /api/v1/users` | Admin-only create; username, password, role (`admin`/`member`) |
| `POST /api/v1/users/{id}/disable` | Admin-only disable and revoke sessions; cannot disable self |

Usernames normalize to lowercase ASCII, 3–64 letters/digits/periods/underscores/
hyphens. Disabled users cannot sign in. Body size is bounded at 16 KiB. Errors do
not expose private database paths or stored configuration. Health currently checks
process reachability, not storage readiness or inference health.

## Verification and remaining qualification

```text
cargo test --locked --manifest-path server/Cargo.toml
cargo test --locked -p meetily-server-client
cd frontend
pnpm dlx bun@1.3.10 scripts/test-isolated.mjs
pnpm run build
```

Server tests use temporary synthetic SQLite stores: admin/member authorization,
unique user scopes, disabled users, current-session logout, uniform failed login,
password/token hashes, restart persistence, expiration, session caps, validation,
request size and login-rate limits. HTTP integration tests run a real loopback
listener and the production client for login/admin/revocation and redirect refusal.
The native client has URL/TLS policy tests. Frontend tests cover credential IPC,
password clearing, public-only persistence, account creation and member UI gating.

The PR adds Linux/Windows headless CI plus a Linux Docker build/start/restart smoke
test. Record actual CI results separately from these definitions. No model/audio
fixtures are needed or exercised; no capture, GPU, browser recording, installed
desktop, production container deployment or publication is qualified by these
tests. No version/release change accompanies the foundation.

Local Windows verification for this slice: all five server/API/real-HTTP-client
tests passed, the native client's URL-policy test passed with the desktop lockfile,
all 82 isolated frontend test files passed, and Next production build plus a
subsequent standalone TypeScript check passed. Frontend dependency installation
used pnpm 11.9.0 with the frozen lockfile. The Docker daemon was unavailable here;
container build/start/restore qualification is delegated to the added CI job and
is not claimed as passed. A full Tauri application build and physical desktop
sign-in have not been run for this slice.

## Follow-up: protected remembered sessions and integration tokens

The workspace parity slice optionally remembers native sessions using Windows
DPAPI, macOS Keychain or Linux Secret Service, isolated by install data root.
Passwords never persist and there is no plaintext fallback. Native restoration
revalidates identity/capabilities without redirects. Remembered sessions expire
in 30 days; ordinary logins retain the original 12-hour lifetime. Sign-out records
opt-out and clears/revokes the session. MCP tokens are separately owner-scoped,
revocable, endpoint-restricted and cannot call general REST/admin APIs. See
[SERVER_WORKSPACE_PARITY.md](SERVER_WORKSPACE_PARITY.md) for the current contract
and platform qualification limits; the initial-slice account above is historical.
