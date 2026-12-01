# 1004: A file crosses as bytes

- Status: Proposed

## Context

Thirteen commands take a path on the host's machine: imports and their previews
(`import_load_path`, `taxonomy_import_preview_path`, …) and saves (`report_save`,
`transactions_export_save`, `performance_sheet_save`, …). On a server, that path would name a file
on the server's disk — which no client chose and which a client should never be able to name.

## Decision

- **Every file crosses as bytes, in local mode as well as remote.** An import sends the file's
  content; a save answers the content, its suggested name and type, and the client writes it where
  its own dialog says. One code path for both modes, and no command ever names a path.
- Imports are available in remote mode from the first version that writes (ADR-1001, step 3).
- **Sending a local profile to a server** is the same: the client exports a complete copy
  (`Store::export_to`) and uploads it with the profile's settings as a new profile on the server.

## Alternatives

- **Keep paths locally and add byte variants for remote.** Two versions of thirteen commands, and
  the path variants would have to be refused on the server one by one.

## Consequences

- The file dialogs move to the frontend side of every save; the host no longer writes a user's file
  itself.
- Request bodies carry whole files, so the server sets an explicit body limit per command rather
  than one for all.
