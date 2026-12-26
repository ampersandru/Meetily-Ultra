# Optional single sign-on

Register a confidential OAuth authorization-code client at one trusted provider
such as Authelia or Authentik. Use S256 PKCE, client_secret_basic, scopes
openid and profile, and the exact redirect URI
`https://meetily.example.org/api/v1/oauth/callback`.
Use the provider metadata for authorization_endpoint, token_endpoint and
userinfo_endpoint. The UserInfo endpoint must return JSON with a stable sub.

## Account settings

In the browser or connected desktop, open **Settings → Account**. Sign out
revokes the current Meetily session. On desktop this also clears remembered
credentials and switches back to the local library. It does not sign out other
devices or terminate the identity provider session.

Administrators can select **Enable single sign-on**, enter the public HTTPS
origin (no path), provider URLs and client credentials, then use **Link account**
to associate each exact provider subject with an existing active account.
Confirm the displayed callback URL matches the provider registration before
saving. Check the mapping again when changing providers. Test in a private
browser window before ending the original administrator session.

Changes apply to the entire server immediately. Existing Meetily sessions stay
valid. Pending browser flows and desktop handoff tickets are discarded.
The admin API at GET/PUT /api/v1/admin/oauth uses a revision to reject stale
saves. Reload Account to fetch the latest revision. The secret is never returned.
Leave it blank to keep the database secret when updating account links. Enter
a new secret when changing client ID or provider endpoints.

The server stores UI-managed provider settings, including the client secret,
in plaintext in its SQLite database. Restrict access to the database and its
backups. Disabling SSO removes the active configuration and leaves password
login enabled. UI settings, including disabled status, take precedence over
the optional file on subsequent starts. Saving over a mounted file requires
entering the secret again and does not modify the file.

## Optional file bootstrap

Set MEETILY_PUBLIC_ORIGIN=https://meetily.example.org and
MEETILY_OAUTH_CONFIG=/run/secrets/meetily-oauth.json. Mount that file read-only
outside the web root, restrict access and restart the server. Example file

```json
{
  "authorize": "https://id.example.org/authorize",
  "token": "https://id.example.org/token",
  "userinfo": "https://id.example.org/userinfo",
  "client_id": "meetily",
  "client_secret": "replace-me",
  "subjects": {"provider-sub-for-this-client": "existing-meetily-user-uuid"}
}
```

Use the user's ID from the administrator GET /api/v1/users response. Confirm the
provider subject for this specific client before linking. Rebuild this mapping
if switching provider. Password login remains enabled. Roles stay in Meetily.
Removing a mapping blocks future sign-ins, so disable the account to revoke
access immediately. Sign-out ends the Meetily session only.

The browser uses a five-minute cookie-bound state. Desktop opens the system
browser and receives a verifier-bound, single-use 60-second ticket on a random
IPv4 loopback port. Keep the browser on the same machine. No provider tokens
are persisted. Pending flows live on one server process and expire on restart.
Avoid logging callback queries at the proxy. The proxy must pass API routes
through to Meetily without replacing responses with interactive HTML.

server/src/oauth.rs tests a simulated provider, replay, missing cookies,
incorrect verifier and role isolation. server-client/src/browser.rs tests
loopback filtering. Real provider and packaged desktop acceptance remain open.


## Settings tests

The server OAuth tests exercise administrator access, secret redaction and
reuse, endpoint changes, stale revisions, reload and disabling. The isolated
server-account frontend tests cover the member sign-out path in both modes
and admin subject editing with a retained secret.

## Sign-out lifecycle

Both app layouts consume library changes from the in-memory session immediately.
Only initialization and explicit retries restore a session over HTTP. An earlier
status request cannot restore an account after logout, and settings render
nothing if the session disappears before navigation. Session expiry also clears
the in-memory account. The settings navigation regression test forces a render
during logout and resolves an older session lookup afterward. A local Chrome
smoke test with the production export, synthetic account and delayed /me
confirmed the login screen remained visible, /me returned 401 and the page
reported no uncaught exceptions.
