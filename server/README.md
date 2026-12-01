# sq-server

The self-hosted server of this fork: the Stonqs host's own command functions answered over HTTP,
so one portfolio is reachable from a phone's browser and from several computers. The design is in
[ADR-1001 to ADR-1007](../docs/decisions/README.md#self-hosted-server-this-fork).

**Step 1 of 5 (read-only).** A device can sign in, choose a profile and read every screen.
Writes, imports, locking and plugins answer an error until their steps land.

## Run

```bash
cd app && pnpm install && pnpm build:web        # the frontend, into app/dist-web
cd .. && cargo build --release -p sq-server
STONQS_PASSWORD='a long password' \
STONQS_DATA=./server-data \
STONQS_WEB_ROOT=app/dist-web \
STONQS_API_ADDR=127.0.0.1:8081 \
STONQS_WEB_ADDR=127.0.0.1:8080 \
./target/release/sq-server
```

Then open `http://localhost:8080`. Anywhere but loopback, put a TLS proxy in front: the session
cookie is `Secure`, and the password crosses on login.

## Environment

| Variable | Default | |
|---|---|---|
| `STONQS_PASSWORD` | — | The access password. Hashed in memory at start, never written. |
| `STONQS_PASSWORD_HASH` | — | Instead of the above: an Argon2id PHC string. One of the two is required. |
| `STONQS_DATA` | `/data` | The desktop's data layout: `profiles.json`, `profiles/<id>/`. A desktop profile folder copied into `profiles/` is added to the list at the next start, named after its folder. |
| `STONQS_API_ADDR` | `0.0.0.0:8081` | API only, for the desktop app (bearer token). |
| `STONQS_WEB_ADDR` | `0.0.0.0:8080` | The web app and the same API behind an `HttpOnly` cookie. |
| `STONQS_WEB_ROOT` | `/app/web` | The built frontend (`pnpm build:web`). |
| `STONQS_WEB` | on | `false` does not open the web port at all. |

The server keeps its own files in `$STONQS_DATA/server/`: the devices that signed in (a digest of
each token, never the token, with 32 bits of the password's hash to tell which password issued
it) and the salt a plain password is hashed with. Changing the password signs every device out.

## How it answers

- `GET /api/version` — no login; a client compares it with its own.
- `POST /api/login` `{ password, device }` — a token in the body on the API port, a cookie on the
  web port. Five attempts per address per minute, counted before the check (a right one resets
  them), then `429`. Behind a proxy every request shares the proxy's address.
- `GET /api/session` — the signed-in device and the profile it is on.
- `POST /api/<command>` — the host's command with its camelCase arguments, answered `{ ok }` or
  `{ err }` as Tauri's IPC would. The commands come from the browser host's table
  (`app/src-tauri/examples/browser_host/routes.rs`), which upstream keeps current.

Each profile any device is on gets one host (`AppState`) of its own, opened once and kept; each
device stays on the profile it chose.
