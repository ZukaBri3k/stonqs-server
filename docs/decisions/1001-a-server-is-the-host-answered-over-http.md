# 1001: A server is the host, answered over HTTP

- Status: Proposed

## Context

Stonqs is a desktop application over a local database (ADR-0013, ADR-0047). The owner of this fork
wants the same portfolio on a phone and on more than one computer, without giving up the app's
engine or its figures. Upstream presents "no account, no server" as a feature, so this work lives
in a fork that keeps merging upstream; its records are numbered from 1001 so they never collide
with upstream's.

Most of the way there already exists. The frontend reaches the host only through `app/src/lib/api/`,
commands are thin functions over `sq-core`, and `app/src-tauri/examples/browser_host` already
answers the real command functions over HTTP (`POST /__host/<command>`) for `pnpm dev:browser` and
e2e. That example is a development tool: one thread, no authentication, no body limit, a throwaway
demo profile, and about 91 of 213 commands refused as `DESKTOP_ONLY` (49 take an `AppHandle`,
17 run on Tauri's async runtime, 13 take a local path, the rest touch the keychain or profiles).

## Decision

- **A thin client, not replication.** A self-hosted server owns the profiles' databases and runs
  the commands; a client renders what it is answered. There is no copy of the database on a client
  in remote mode, so there is nothing to merge and no conflict to resolve, and no offline use.
- **One more workspace member, `server/` (`sq-server`)**, beside `cli/`. It depends on `sq-app`'s
  library and `sq-core`; neither knows it exists. Living in the workspace, it shares
  `version.workspace` and the `Cargo.lock`, so it is always built against the code the app is.
- **The wire is the command catalogue**: `POST /api/<command>` with the command's camelCase
  arguments, answered `{ "ok": … }` or `{ "err": UiError }` as `browser_host` does today;
  `GET /api/version`; `GET /api/events` for pushed events (ADR-1003). Client and server must be
  the **same version**: a client checks `/api/version` on connecting and says which side to update
  instead of failing on a renamed argument.
- **Existing files change as little as possible**, so upstream merges stay small: commands that
  need an `AppHandle` are made generic over what they emit to rather than moved, and new code goes
  into `server/`.
- **The web frontend is served by the server** and is the phone client of the first version, added
  to a home screen from the browser. A native mobile build is deferred.
- **The desktop app reaches a server through its own Rust host.** A server is an entry in the
  profile picker; in it, the frontend still invokes IPC and the host relays each call over HTTPS
  (`ureq`), holding the device token in the OS keychain. No JavaScript holds the token and the API
  needs no CORS.
- **Built in steps that each stand alone**: (1) reads on the web — auth, sessions, transport,
  served frontend; (2) writes and pushed events; (3) files as bytes and sending a local profile to
  the server; (4) lock/unlock, vault, AI, the server's own jobs, backups, the image; (5) the desktop
  app's remote entry, then possibly a native mobile build.

## Alternatives

- **Local-first replication.** Offline everywhere, but every one of 44 tables would need change
  tracking and tombstones, every edit a conflict rule, and every schema migration a story for
  devices on different versions. Far more work for a portfolio that is read far more than written.
- **A separate repository for the server.** Nearly every server feature changes `app/src-tauri`
  too, so each would be two coordinated commits and the version rule would be kept by hand.
- **A stable, versioned public API.** Clients of other versions would keep working, at the price
  of a second contract to maintain over 213 commands that change every release.
- **Exposing `browser_host` as it is.** It has no authentication and trusts every request.

## Consequences

- In remote mode the app needs the server: no server, no portfolio.
- The server's owner can read every unprotected profile it holds; ADR-1003 keeps the profile
  password and SQLCipher for the disk and the backups.
- A server and its clients are upgraded together.
- `browser_host` stays the development tool it is; the server is written beside it, not from it in
  place.
