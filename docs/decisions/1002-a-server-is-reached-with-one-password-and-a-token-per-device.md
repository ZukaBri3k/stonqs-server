# 1002: A server is reached with one password and a token per device

- Status: Proposed

## Context

A server (ADR-1001) has one owner, who may keep several profiles on it, and is reachable from the
internet. Everything it answers is a complete brokerage history. The owner wants to set the access
password the way self-hosted services usually are: in the container's environment.

## Decision

- **One owner, one access password**, read at start from `STONQS_PASSWORD` (plain) or
  `STONQS_PASSWORD_HASH` (an Argon2id PHC string). A plain password is hashed in memory at start and
  never written by the server; the environment stays the only source of truth. A server with
  neither variable refuses to start — there is no first-run page a stranger could claim.
- **The password is exchanged once for a token per device.** `POST /api/login` with the password
  answers a random token; the server keeps only its hash, with the device's name and last use. The
  owner can list devices and revoke one. Failed logins are rate-limited per address.
- **Changing the password revokes every token**: each token is bound to a fingerprint of the
  password hash, so a new password set in the environment and a restart log every device out.
- **Where a token lives**: in a browser, an `HttpOnly`, `Secure`, `SameSite=Strict` cookie, never
  readable by script; in the desktop app, the OS keychain, read by the Rust host that relays calls
  (ADR-1001).
- **TLS is the host's job, and the client insists on it.** The server speaks plain HTTP and is
  meant to sit behind a TLS proxy (Caddy in the example compose file). A client refuses an
  `http://` address unless it is loopback or a private-network address.
- The access password is separate from a profile's password (ADR-0048/0049): the first lets a
  device talk to the server, the second unlocks a profile's data (ADR-1003).

## Alternatives

- **The password on every request (basic auth).** Nothing to store server-side, but the password
  crosses on every call and lives in every client, and losing a phone means changing it everywhere.
- **The hash written to the server's data on first start.** Two sources of truth: a password
  changed in the environment would silently not apply.
- **User accounts.** Several owners per server is not a need; profiles already separate portfolios.

## Consequences

- A plain `STONQS_PASSWORD` can be read by whoever can inspect the container; `STONQS_PASSWORD_HASH`
  exists for an owner who minds.
- Logging out a lost phone is one revocation; logging out everything is a password change.
- A misconfigured proxy that serves plain HTTP on the internet is refused by every client rather
  than silently used.
