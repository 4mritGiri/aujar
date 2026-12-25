# integrations

Sources that belong to Aujar but are not compiled with it.

| Path | What | How it is used |
|---|---|---|
| `nexdesk/` | [NexDesk](https://github.com/4mritGiri/nexdesk), remote-access suite (git submodule) | Built separately with `scripts/build-nexdesk.sh`; started by `modules/nexdesk` as a separate process. See [docs/NEXDESK.md](../docs/NEXDESK.md). |
| `browser/` | The browser extension that fills in passwords from the vault (Manifest V3, no build step) | Embedded in `aujar`, which writes it out with `aujar browser install`. See [docs/NOTES_AND_VAULT.md](../docs/NOTES_AND_VAULT.md#passwords-in-browsers). |

Add the submodule once with `scripts/add-nexdesk-submodule.sh`. After cloning Aujar, fetch it with
`git submodule update --init`.

This directory is listed under `exclude` in the root `Cargo.toml`: Aujar's workspace never builds
or lints anything in here.
