# 1003: A server keeps state per profile and a session per device

- Status: Proposed

## Context

`AppState` assumes one person at one window: one open profile, one data scope, one unlocked vault,
one import in progress, one AI turn (`app/src-tauri/src/state.rs`). On a server shared by a phone
and a computer, opening a profile on one would open it on the other, and two imports would
overwrite each other. The host also tells the window that data changed (`data:changed`) and how a
refresh is going (`market:progress`) through Tauri events, which reach no remote client.

## Decision

- **State per profile, shared by every device**: the store, the vault once unlocked, the refresh
  job and its status, the settings that describe the portfolio.
- **A session per device**: which profile it is on, its data scope, its import in progress, its AI
  turn and that turn's pending consents. A session belongs to a device token (ADR-1002).
- **What is shared and what is the device's own.** Shared per profile: dashboards, user periods and
  hidden presets, market sources, AI settings. Per device: data scope, current screen, language,
  theme. Selecting one account on the phone leaves the computer on the whole portfolio.
- **Events are pushed to every device on the profile** over Server-Sent Events
  (`GET /api/events`): `data:changed` and `market:progress`, so a transaction entered on the phone
  redraws the computer's dashboard.
- **Unlocking is the profile's, not the device's.** A protected profile unlocked from one device is
  unlocked for every authenticated device until it is locked or the server restarts; a refresh
  passes over a locked profile. "Remember on this server" — the data key written beside the
  profile, as "remember on this device" writes it to the keychain (ADR-0048) — exists and is off
  by default.

## Alternatives

- **One state for the whole server.** Least change, but every device would steer every other.
- **Unlock per device.** Each device would hold its own key in the server's memory for the same
  database, and the nightly refresh could never run.
- **Auto-lock after inactivity.** Safer against an unattended unlocked server, but it defeats the
  nightly refresh; the owner can lock explicitly instead.
- **WebSocket instead of SSE.** Two-way is not needed: every request already goes over
  `POST /api/<command>`.

## Consequences

- The frontend's `ui` blob in `settings.json` holds both shared fields (dashboards) and device
  fields (theme). The file is not split: the server lays the device's theme and language over
  what a command reads and takes them out of what it stores, so upstream's settings stay as
  they are.
- On the desktop alone nothing changes: one device is one session.
- An unlocked profile on a compromised server is readable until the server restarts; that is the
  cost of the nightly refresh.
