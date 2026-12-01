# 1005: Plugins are off on a server

- Status: Proposed

## Context

A plugin (ADR-0070) is a stranger's code: file readers and writers are WASM components run by the
host (ADR-0086), widgets and screens are pages served by the host through the `stonqs-plugin`
scheme into a frame with no origin (ADR-0083/0084). On a server, readers would run on the server,
and anyone holding a device token could install one. The widget scheme is served by the local Tauri
host and has no remote counterpart.

## Decision

- **No plugin is installed, listed or run in remote mode** in the first version. Plugin commands
  answer that plugins are unavailable on a server.
- A tile or a theme naming a plugin behaves as when the plugin is removed (ADR-0083): the tile
  stays and says so, the theme falls back to its base.
- A plugin's document in `plugin_state` stays in the profile untouched, ready for when plugins
  return.

## Alternatives

- **Plugins installed only from the server's own disk**, never through the API: whoever can write
  there already controls the server, so it adds no risk. Kept as the way plugins come back later;
  it also needs the widget pages relayed from the server, which the first version does without.
- **Plugins on each client, not on the server.** Readers would have to run where the data is not.

## Consequences

- A profile sent from a desktop that uses plugins loses their tiles and readers on the server until
  plugins return.
