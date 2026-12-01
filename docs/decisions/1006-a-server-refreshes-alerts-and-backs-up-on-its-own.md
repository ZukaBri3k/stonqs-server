# 1006: A server refreshes, alerts and backs up on its own

- Status: Proposed

## Context

On the desktop, quotes are refreshed when the app starts or is asked (ADR-0014), alerts fire into
OS notifications, and a backup is whatever the user copies. A server is always on, and a phone
opening the app should find fresh figures without starting a refresh itself. Copying a live SQLite
file in WAL mode can give a torn copy.

## Decision

- **The server refreshes every unlocked profile once a day**, at a configurable hour, besides the
  refreshes clients ask for. A locked profile is passed over (ADR-1003).
- **The AI assistant runs on the server** (it already lives in the host, ADR-0037), with provider
  keys in the server-side profile vault.
- **Alerts are evaluated on the server**; a crossing is shown when a device next connects. No push
  notifications.
- **Nightly backups**: each unlocked profile is copied with `Store::export_to` (encrypted when the
  profile is) into `/data/backups/<profile>/`, keeping 14 by default. A locked profile's files are
  already encrypted and are copied as files. The owner can also download a backup from the app.

## Alternatives

- **Refresh only when a client asks.** Nothing runs unattended, but the phone opens on yesterday's
  figures.
- **Push notifications.** They need Apple's and Google's services and a native build.
- **Backups left to the host.** Simple to state, easy to get wrong with WAL.

## Consequences

- The server makes network requests on its own, to the market sources the profile chose.
- Backups take disk space proportional to profiles × 14.
