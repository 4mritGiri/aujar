# Handing the extension in at Mozilla

Firefox keeps only add-ons that Mozilla has signed. Signing is free and needs a Mozilla account; it
cannot be done by a script here. Everything to paste is below. Read the texts first: they are said in
your name.

## Before

1. A release of Aujar with the vault and the extension in it. v0.2.1 has neither, and a reviewer has to
   be able to install one.
2. A Firefox account, with two-step sign-in: <https://addons.mozilla.org/developers/>
3. The file to upload:

   ```sh
   just extension
   ```

   It writes `target/extension/aujar-passwords.xpi`. Mozilla does not take the same version twice:
   raise `version` in `integrations/browser/manifest.json` for each upload.

## Two ways

| | On this site (recommended) | On your own |
| --- | --- | --- |
| Who can find it | Everyone, at addons.mozilla.org | Nobody: you get a signed file to give out |
| Updates | By themselves | By hand, each time |
| Texts and pictures | Needed, below | Not needed |

Steps: **Submit a New Add-on** › choose the way › upload the file › the validator should show no errors
(the two warnings are about Chrome and Android) › platform: **Firefox** only, not Android, which
cannot start programs › source code: **No**, nothing in it is minified or generated › the texts.

A person at Mozilla may look at it later and ask something by email.

## Texts

**Name:** Aujar Passwords

**Summary** (at most 250 characters)

> Fills in passwords, one-time codes, cards and addresses from the Aujar vault on your own computer,
> suggests strong passwords and saves new ones. Needs the free Aujar app. No account and no server.

**Description**

> Aujar Passwords connects Firefox with the encrypted vault of Aujar, a free and open-source launcher
> for Linux, Windows and macOS.
>
> You need the Aujar app: https://github.com/4mritGiri/aujar. The add-on does nothing without it.
>
> • Your logins stand under the fields of their website. One click fills them in.
> • One-time codes too. When a website shows a QR code to set them up, the add-on reads it for you.
> • A strong password is suggested where you choose a new one, and new logins can be saved.
> • Cards and addresses fill in checkout pages, also in the frames of payment services, after telling
>   you whose they are.
>
> Nothing is filled in by itself: only after your click, and a login only on its own website.
> Everything stays on your computer. The add-on has no server, no account, no ads and no statistics.
>
> To set it up: in Aujar open Notes & Vault › Settings › Vault & Privacy › Browsers › Set Up. Then
> press the add-on's button, choose Connect, and compare the code that both show.

**Categories:** Privacy & Security

**Support website:** <https://github.com/4mritGiri/aujar/issues>

**Support email:** your choice. It is shown to everyone.

**License:** Apache License 2.0

**This add-on has a privacy policy:** yes

> Aujar Passwords sends nothing to its makers or to anyone on the internet.
>
> To do its work it talks to one program: the Aujar app on the same computer, which you install and
> which asks you before it lets a browser in. These are exchanged with it:
>
> • the address of a page, or of a frame in it, with fields for a sign-in, a code, a card or an address,
>   to find what fits;
> • the login, one-time code, card or address you choose, to fill it in;
> • the user name and password you sign in with, to offer to save them. They are kept in the browser's
>   memory for at most three minutes, unless you save them;
> • a picture of the open tab, only when you press "Scan a QR code". It is read on your computer and not
>   kept;
> • the master password or PIN, if you type it in the add-on's own window to unlock the vault. It is not
>   kept.
>
> The add-on keeps one thing in the browser: a random key by which Aujar knows this browser again.
> Removing the add-on deletes it.
>
> The vault is an encrypted file on your computer. How the Aujar app treats it is described at
> https://github.com/4mritGiri/aujar/blob/master/docs/NOTES_AND_VAULT.md.

**Data collection:** already declared in the manifest, as Mozilla counts what goes to a program on
the same computer: sign-in data, visited pages, payment data, names and addresses, website content.

**Notes for reviewers**

> The add-on is an interface to a local program, through native messaging (host dev.aujar.vault). It
> makes no network requests. Source: https://github.com/4mritGiri/aujar/tree/master/integrations/browser.
> The files are uploaded as they are there, except that the "key" line for Chrome is taken out of the
> manifest.
>
> To test: install Aujar from https://github.com/4mritGiri/aujar/releases, start it, and run "aujar
> browser install". Run "aujar vault", choose a master password and add a login with a website. Press
> the add-on's button, Connect, and allow it in Aujar.
>
> Permissions: nativeMessaging to talk to Aujar; storage for the random key of this browser and for a
> login that is being offered for saving; activeTab for the picture of the tab when the user asks to read
> a QR code. The content scripts run on all websites, and in frames, because sign-in and card fields
> can be on any; in a frame of another website they only answer to the add-on's own window.

## Pictures

In this folder, 1280 × 800, made with invented data:

| File | Caption |
| --- | --- |
| `1-sign-in.png` | Your logins stand under the fields of their website |
| `2-strong-password.png` | A strong password for a new account |
| `3-save.png` | New and changed passwords can be saved |
| `4-card.png` | Cards and addresses fill in checkout pages |
| `5-one-time-codes.png` | Reads the QR code for one-time codes |

## After

When it is signed, the links in Aujar's settings and in `docs/NOTES_AND_VAULT.md` should lead to its page
at addons.mozilla.org. Its id stays `vault@aujar.dev`, so Aujar lets it in without a change.
