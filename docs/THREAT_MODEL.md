# Threat Model (initial)

**Assets:** user files (rename), clipboard contents, screen contents, window titles, notes, and the passwords in the vault.

**Trust boundary:** the daemon runs as the user and listens on a Unix socket under
`$XDG_RUNTIME_DIR`. Anything that can connect can act as the user.

| Threat | Mitigation | Status |
|---|---|---|
| Other local users connect to the socket | Socket mode `0600` | ✅ |
| Other processes of the same user abuse the daemon | Peer-uid check ✅; per-client capability grants 📅 | 🚧 |
| Oversized / malformed IPC input | 64 KB request cap, JSON parsing, protocol version check | ✅ (5 s read timeout) |
| Client asks the daemon to run arbitrary commands | `Execute` accepts only indexed result ids; `Exec` parsed without a shell; field codes dropped | ✅ |
| Admin needs to restrict features | `/etc/aujar/policy.toml` denied capabilities, fail-closed parsing ([POLICY](POLICY.md)) | ✅ (user can run own daemon; see POLICY limits) |
| Hotkey portal prompts or rebinding abuse | Shortcut is only *requested*; the desktop owns confirmation. Policy can deny `global_hotkeys`. | ✅ |
| Rename escapes target directory | Names with `/`, `\0`, `.`, `..` rejected | ✅ |
| Rename partially applied after failure | Two-phase execution; full rollback | 🚧 |
| Clipboard history leaks secrets | Exclude password managers, encrypt at rest, opt-in | 📅 |
| Malicious plugin | Manifest capabilities, user approval, no in-process native plugins | 📅 |
| Another machine on the network connects and injects input | Noise `XXpsk3` handshake keyed by a generated 160-bit key; machines outside the layout refused; same-subnet filter before the handshake; off by default ([MOUSE_BORDERS](MOUSE_BORDERS.md)) | ✅ |
| Network attacker modifies, replays or floods Mouse Borders traffic | AEAD with strict message counter; unauthenticated frames capped at 512 B; 8 concurrent handshakes, 10 s timeout | ✅ |
| A paired machine misuses access (types, locks, sends files) and nobody notices | Audit log of connections, refusals, control hand-offs, transfers, locks and key changes; contents and keys never logged | ✅ detection, not prevention |
| Paired machine sends a hostile file | Single-component names, no overwrite, `.part` then SHA-256 check, 100 MB cap, never executable | ✅ |
| Local malware reads keystrokes through input devices | Requires the `input` group, which Mouse Borders needs. Mitigation: run only the least-privilege system service and keep your user out of the group | ⚠️ inherent to Linux input access |
| NexDesk integration leaks or mishandles remote-session secrets | NexDesk runs as a separate process; Aujar only starts it and never sees profiles, passwords or the vault; `nexdesk open` is gated by `execute_command`; `AUJAR_NEXDESK_BIN` is read from the daemon's own environment ([NEXDESK](NEXDESK.md)) | ✅ |
| Someone reads the vault file (a stolen disk, a backup, another process) | XChaCha20-Poly1305 with a random key, wrapped by the master password (Argon2id) and by a recovery key shown once; padded, so its size does not tell how many entries it has; `0600` ([NOTES_AND_VAULT](NOTES_AND_VAULT.md)) | ✅ as strong as the master password |
| An unlocked vault is left open | The launcher asks for the master password again before it shows or copies a secret (setting); the Notes & Vault window does not. Locks after 5 minutes without use (setting), on Ctrl+L and on Shift+Esc; secrets are hidden while another window has the focus; keys and entries are wiped from memory | ✅ |
| A copied password stays on the clipboard or in the history | Marked as a password for clipboard managers, kept out of Aujar's history and Mouse Borders, cleared after 30 seconds unless something else was copied | ✅ other clipboard managers may ignore the mark |
| Malware running as the user reads an unlocked vault, or keystrokes | Out of scope: it can do what the user can | ⚠️ inherent |
| Quick notes, their earlier versions, their pictures and files, and the stash are read from the disk | They are not encrypted (`0600`); a note's versions are deleted with it, also when it moves to the vault; private text belongs in the vault | ⚠️ by design |
| The notes are copied to a cloud folder | Off until a folder is chosen; then Aujar says that the copy is not encrypted and asks. One way: nothing is read back but its own list, whose paths cannot leave the folder. The vault is never copied | ⚠️ by choice |
| Someone reads the folder that syncs the notes (the cloud it goes through, a lost USB stick) | Off until a folder is chosen. Everything in it is XChaCha20-Poly1305 under a random key, wrapped by the sync password (Argon2id); names of files are keyed hashes. The number, sizes and times of files are visible. The vault is in it only when that is turned on, after a question, as the file that its master password encrypts already ([NOTES_AND_VAULT](NOTES_AND_VAULT.md#on-several-computers)) | ✅ as strong as the sync password |
| Someone changes, swaps, removes or puts back files in that folder | Each file is authenticated together with its name; older versions are recognized by their clocks and ignored; missing ones are waited for and written again; links are not followed; when many notes vanish at once Aujar asks before it deletes any elsewhere. Whoever controls the folder can stop the sync | ✅ |
| Someone photographs the code that connects a computer | It holds the sync key: with the folder too, they can read the notes, but not the vault. Shown after a question, for two minutes, and hidden by Shift+Esc; as text it is copied like a password | ⚠️ keep it private |
| A website gets at a password in the vault | The page's address comes from the browser, not from the page; a login is given only to its own website and subdomains, one at a time, after a click on it, and Aujar checks the address again. Not in frames of other websites. What is shown lies in a closed shadow root over the page; clicks made by scripts, too early, or on a box that the page faded or covered do nothing. What is filled in, the page can read | ✅ |
| The master password is typed in a browser | Optional. Only in a window of the extension, which pages can neither read nor open without a click on Aujar's list; tried one at a time, each as slow as unlocking in Aujar, and not kept by the browser. A page can draw a window that looks alike, and a compromised browser could read it: *Unlock in Aujar instead* avoids both | ⚠️ by choice |
| A program or another extension asks the vault in a browser's name | Browsers start `aujar` only for Aujar's own extension id. Each is let in once by a person who compares a code; Aujar keeps only a hash of its random token. The socket is `0600` and checks the user. Passwords do not pass through the daemon. A program running as the user could read the token from the browser's profile, and then use the vault while it is unlocked | ⚠️ inherent for the same user |
| The sync key is read from the disk of one computer | It is beside the notes (`0600`), which are readable there too. A computer that was lost keeps what it had: start again with a new folder and password | ⚠️ by design |
| A locked note is read or changed by another program | A lock is against mistakes in the window and in `aujar notes`, not a protection: the file is as readable as before | ⚠️ by design |
| An imported or pasted note names a file outside its folder, or a picture on the web | Notes reach only plain names in `notes/files`; an import copies only pictures inside the chosen folder; pictures on the web are never loaded | ✅ |
| Supply chain | `cargo-deny`, Dependabot, locked builds, signed releases, SBOM | 🚧 |

Report vulnerabilities per [SECURITY.md](../SECURITY.md).
