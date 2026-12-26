# Optional single sign-on

Register a confidential OAuth authorization-code client at one trusted provider
such as Authelia or Authentik. Use S256 PKCE, client_secret_basic, scopes
openid and profile, and the exact redirect URI
`https://meetily.example.org/api/v1/oauth/callback`.
Use the provider metadata for authorization_endpoint, token_endpoint and
userinfo_endpoint. The UserInfo endpoint must return JSON with a stable sub.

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
