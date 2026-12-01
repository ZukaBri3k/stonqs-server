# 1007: One image, two ports

- Status: Proposed

## Context

The server (ADR-1001) answers the API and serves the web frontend. Some owners will want only the
API, for the desktop app, and no web interface on the internet. Two origins — a page on one port
calling an API on another — would bring CORS and weaken the session cookie (ADR-1002).

## Decision

- **One container image**, built from one commit: the `sq-server` binary and the frontend bundle,
  tagged with the workspace version.
- **Two listeners.** The web port serves the frontend and relays `/api/*` to the API in the same
  process, so the browser sees one origin. The API port serves only `/api/*`, for the desktop app.
  An owner who wants no web interface does not publish the web port; `STONQS_WEB=false` does not
  open it at all.
- **`/data` has the desktop's layout** (ADR-0047): `profiles.json` and `profiles/<id>/` with the
  database, `settings.json` and `vault.json`. Copying a desktop profile's folder into
  `/data/profiles/` is a valid migration.
- An example `docker-compose.yml` puts Caddy in front of the web port for TLS (ADR-1002).

## Alternatives

- **A frontend image and a server image.** The choice of shipping the web interface becomes a
  choice of image, but the two must be versioned together and the frontend image has to relay the
  API anyway to keep one origin.
- **One port with both.** No way to keep the web interface off the internet short of a proxy rule.

## Consequences

- The image carries the frontend whether it is used or not.
- A desktop app and the web can be pointed at the same server at once.
