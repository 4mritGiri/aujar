# ADR 0003: Aujar Link, one connection between all your devices

- Status: accepted, 28 December 2026. [Step 1](#steps) is written. [What to decide](#what-to-decide) lists the choices that are the
  owner's; the rest follows from them.

## Context

Aujar should replace the usual notes apps, and work across Linux, Windows and Android (later
macOS) the way Apple's devices work together: connect once, then notes, files and the clipboard
are simply there.

Today there are three separate ways, each with its own setup:

| Way | Carries | Between | Weak points |
|---|---|---|---|
| Sync folder (`notes/sync.rs`) | Notes, kept files, optionally the vault | Computers | Needs Syncthing, a cloud folder or a USB stick |
| Phone Wi-Fi sync (`notes/sync/wifi.rs`) | Notes | A phone and a computer | Same Wi-Fi, app open; a lost phone keeps the folder's key |
| Mouse Borders | Mouse, clipboard, files | Up to 4 computers | One shared key: a computer cannot be removed on its own; no phones |

The merging of notes is good and stays. Each device writes only its own list (its *sheet*),
contents never change once written, versions are compared by clocks, and two edits of one note are
merged. What is missing is a common way to carry those files, and to say who belongs.

## Decision

Build **Aujar Link**: every device has its own key, the devices form one *group*, and any two that
can reach each other exchange what is new. There is no main computer and no account.

### 1. Keys

| Key | Belongs to | Used for |
|---|---|---|
| Device key (X25519) | One device; never leaves it | Proving who calls; receiving a group key |
| Signing key (Ed25519) | One device; never leaves it | Signing its own sheet and the member list |
| Group key (32 random bytes, numbered) | All members | Encrypting sheets and contents, as the folder key does now |

- On computers the keys are in a file only the user can read (`0600`), as the sync key is today.
  On Android the file with them is encrypted with a key that the Android Keystore wraps.
- Whoever can read a device's disk as its user can also read its notes. Link does not change that;
  disk encryption and the phone's screen lock do.

### 2. Who belongs: the member list

The list names every device: its two public keys, name, kind, and whether it may change the list.
It also holds the current group key, wrapped for each member separately. It is numbered, names the
list before it, and is signed by a device that was allowed to change that one.

- **Computers may add and remove devices; phones may not** (decision 2). A stolen phone can then
  not let anyone in or throw anyone out.
- A device accepts only a list that follows from the one it has.
- Two computers may change the list at the same time. Then: additions from both are kept, a removal
  in either counts, and the next list says so with a new group key.
- What a device added or removed at the same time as the others removed *it* does not count: it may
  be a stolen one that lets somebody in. Devices it really added are connected again.
- If two computers removed *each other*, Aujar does not guess. The remaining devices stop taking
  list changes and ask the user which one to keep.

### 3. Connecting a device

**With a camera (phone):** the computer shows a QR code for two minutes. It holds the computer's
addresses and a random 160-bit one-time secret, and no key of the notes. Each side then proves that it
knows the secret, with an HMAC over the hash of this one connection: it fits no other, so somebody
in the middle cannot pass it on. The code lets in only a phone, never a device that may change the
list. A wrong guess does not close the door for the right phone.

**Without a camera (computer to computer):** both screens show the same 6 digits and the user
compares them. Each side must fix its random part *before* it sees the other's, so someone in the
middle gets one guess in a million and cannot try many.

In both cases the computer then asks *"Add Pixel 8 to your devices?"*, and nothing is given out
before the user says yes. This closes a gap of today's phone code, where whoever is fastest gets
the notes.

### 4. A connection

- Noise `IK` (X25519, ChaCha20-Poly1305, SHA-256) with the device keys, from the `snow` library
  that Mouse Borders already uses. Each side knows exactly which device the other is.
- Each connection has fresh keys (forward secrecy): recorded traffic cannot be read later with a
  stolen device key. Nothing private is put in the first message, which is weaker by design.
- The first thing exchanged is the number of the member list. A caller that is not in it is told
  only that, and the connection ends.
- TCP and UDP port **15120**, beside 15110 so that old phones keep working. Finding each other uses
  the UDP question of today, keyed, so others on the Wi-Fi cannot tell which group it is.
- As today: only private addresses, a size limit before a caller is known, a limit on calls.
- Both sides say which protocol versions and abilities they have. No common version gives a plain
  message naming the device to update.

### 5. Notes

Every device has its own full, encrypted copy of what the sync folder holds now. Link carries
files between these copies; the merging code reads its local copy as it reads the folder today.
Because any member can pass on any file, the phone can bring the laptop's changes to the desktop.

That needs one addition. Today nothing says which of two sheets of the same device is newer, except
a time of day, which can be wrong. So a sheet gets:

- **a revision**, one higher each time. A device never replaces a sheet by one with a lower one;
- **a signature** of the device it belongs to, so that no member can write in another's name;
- **the oldest Aujar that can read it**, so that a small addition does not stop older devices.

A device put back from a backup would count from an old number again. A higher number alone does not
show that, as it may have written much since. So the signature also covers the last runs of the program
that wrote the sheet, each with its first number: a sheet that does not follow from the one a
device has is refused. Its owner sees this, takes a new identity in the sheets, gives what it changed
since the backup new numbers, and merges as a new device. Without this, edits would be lost silently.
Notes that were changed often since an old backup can come out as two notes beside each other.

Unchanged: deleted notes, the question when many notes vanish, clean-up after 7 days, and the
vault, which goes along only when turned on, as a file that still needs its master password.

Two people typing in the same note at the same moment is **not** part of this. Changes are merged
after a pause in typing.

### 6. A lost device

1. On any computer: *Settings, Devices, Remove*. Aujar makes a list without the device and a new
   group key, wrapped only for those that stay.
2. The others take the new list at their next connection, and refuse the lost one from then on.
   A device that has not yet heard would still answer it; the screen shows who has not.
3. Everything written afterwards uses the new key. Old contents are not encrypted again: the lost
   device had them already.
4. If the lost device calls, it is shown the signed list and stops. A **phone** deletes its notes and
   keys. A **computer** asks whether to keep or delete its notes: it could have been removed by a stolen
   computer, and then the notes of all others would be gone. Deleting is a courtesy, **not
   protection**: a thief can keep the device offline.

What cannot be undone: the notes that were on it can be read by whoever gets past its lock. If the
vault went along, its file is there too, protected by the master password only, so the passwords in
it should be changed. The screen says this in these words.

If a **computer** is stolen while unlocked, the thief could remove the others. The way out is to
start a new group from a device still at hand and connect the rest again. No notes are lost.

If **all** devices are lost, the notes are gone unless there is a backup. Link is not a backup: a
deletion travels too.

### 7. Clipboard and files

- **Files and photos** go to a device that the user picks, over the connection, and are not kept in
  the group's store. Safety is as in Mouse Borders: written as `.part`, checked by SHA-256, never
  overwriting, with limits on number and size.
- **Clipboard** between computers is automatic when turned on. What a password manager marks as
  secret is never sent.
- **Android does not let an app read the clipboard in the background** (since Android 10). From the
  phone it is therefore one tap: *Send clipboard*, or *Share, Aujar*.
- Mouse Borders keeps its own process, key and ports. Its file sending stays until Link does it
  better; there must not be two for long.

### 8. Away from home: a relay

Devices on different networks need a computer between them that both can reach. The relay is a
small program that stores and passes on encrypted files. To the group it is a member without the
group key: it can hold sheets and contents, not read them.

- It must **store**, not only pass on. Otherwise the phone and laptop would have to be on at the
  same moment, which is not how iCloud feels.
- It sees addresses, times, sizes and the number of devices. It can lose or delay files, and cannot
  forge them.
- What it stores is protected by the group key and has no forward secrecy.
- Anyone can run their own. Whether the project also runs one is decision 3.

Until then, a VPN of the user's own may already be enough: an address typed in by hand will be
allowed, also when it is not a private one.

### 9. Where the code goes

- `modules/link`: protocol, member list and pairing as plain Rust without network or screen, so the
  same code runs on computers, in the phone's WebView and in tests. Network code sits beside it.
- On computers it runs in `aujar-ui`, which already starts in the background at login and holds the
  phone server today. Nothing in it depends on GPUI, so it can move to the daemon.
- On Android it is a native library from the start (`apps/aujar-phone-link`), so that it also runs while
  the app is closed: first planned as step 4, brought forward so that nothing is built twice. It
  carries the files into a folder of the app; the page puts the notes together from there, as it does
  with any sync folder. While the page is closed the phone still passes on what others wrote.
- Android wants a notification for that (a foreground service of the type `connectedDevice`). A call wakes
  a sleeping phone, so without news computers call phones every five minutes and not every twenty
  seconds, and a phone whose screen is off calls as seldom.
- Processors with 32 bits have no such library; they connect in the old way.

### 10. From today's sync to Link

- Nothing is switched silently. The folder and the phone's Wi-Fi sync keep working beside Link for
  at least two releases.
- *Move to Link* keeps the clocks of all notes, so devices that were in sync stay in sync and no
  copies appear. The old folder is left as it is; the user deletes it.
- A device uses the folder **or** Link, not both.
- Phones connect once more, because they need a key of their own.

## Steps

Each step is useful alone and is released before the next begins.

| Step | What | Done when |
|---|---|---|
| 1 | Link on the same Wi-Fi: devices, removing, notes | Two computers and a phone in one group; a change is on the others within 5 seconds while Aujar is open; removing works; moved from the folder without a copy or a loss |
| 2 | Files, photos, clipboard | A 1 GB file survives a broken connection; a photo is shared from the phone in two taps |
| 3 | Phone notifications on the computer, with answers; battery; ringing the phone | A message is answered on the computer; what an app marks as private is not shown |
| 4 | Media keys, the phone as touchpad and keyboard | A film on the laptop is paused from the sofa |
| 5 | Messages, calls, the phone's files, commands that the user has set up | KDE Connect can be taken off |
| 6 | Relay | Phone on mobile data and laptop at home agree, also when they are never on together |
| 7 | The vault on the phone; going on with a note on another device; macOS on real machines, signed | The macOS build is only tested in CI today |

Steps 3 to 5 are what KDE Connect does. They came in before the relay when the owner decided to replace it.
From then on a device can do more than read notes, so each ability is asked for on its own, on the device that
gives it, and is off at first. Google Play lets few apps read messages and calls; installed by hand it is possible.

An iPhone app is not promised. It needs an Apple developer account and a Mac, and iOS limits
background work more than Android does.

## What to decide

| # | Question | Proposed | Otherwise |
|---|---|---|---|
| 1 | Is the order above right? | Yes, decided with the steps above | Relay before files, if use away from home matters more |
| 2 | May phones add and remove devices? | No | Yes helps people without a computer, but a stolen unlocked phone could then throw out the others |
| 3 | Who runs the relay? | Only self-hosted at first | A public one is easier for users, and costs money, care and legal duties |
| 4 | Does a removed device delete its notes? | Yes; a computer asks first (see [6](#6-a-lost-device)) | No: notes stay on a device that was given away |
| 5 | Is a recovery code on paper wanted? | Later, with the relay | Without a relay there is nothing to recover from |

2 and 4 were decided as proposed. The others can wait.

## Consequences

- One setup in place of three, and a lost device can be removed without starting again.
- Every device holds the notes twice, readable and encrypted. Pictures and scans make this the main
  cost, above all on phones.
- The member list and the sheet format are hard to change once released. They get version numbers
  and stored examples that every later release must still read.
- One new library, `ed25519-dalek` (BSD-3-Clause, already allowed by `deny.toml`). Version 3 shares its
  curve code with `snow`.
- A phone with an older app, which syncs in the old way, goes along through its computer. It has
  only the first key, so it cannot connect any more once a device was removed.
- Firewalls: Windows asks once; on Linux with `ufw` or `firewalld` the port must be opened. Guest
  Wi-Fi often keeps devices apart; then only the relay or a VPN helps.
- `docs/THREAT_MODEL.md` gets rows for a stolen phone, a stolen computer, a member that lies, the
  relay, and someone between two devices while they connect.
- This is our own protocol made of known parts. It should be reviewed by someone else before v1.0.

## Rejected

- **Speaking the protocol of KDE Connect:** its app would work at once, but it knows only pairs of devices and
  no notes, and a lost phone has to be removed on every computer. It can run beside Aujar.
- **Only the folder and Syncthing:** works, but every user must set up a second program, and there
  is no clipboard, sending or removing.
- **A server with accounts:** simplest for users, but the project would hold people's data and pay
  for it, and nothing would work without the internet.
- **One shared key, as in Mouse Borders:** simple, but removing one device means connecting all again.
- **TLS with certificates:** does the same as Noise with more parts, and is hard to run in the WebView.
- **A library for live editing (CRDT):** needed for typing together, which is not a goal. The notes'
  format would have to change.
- **Peer-to-peer libraries (libp2p, iroh):** they would help with step 3 and bring many
  dependencies. To be looked at again before the relay is written.

## Validation

Tried before writing this, in a throwaway project:

- `snow` 0.10 does the `IK` handshake (144 bytes in two messages) and wraps a group key for a device
  that is offline (80 bytes); another device cannot open it. `ed25519-dalek` 2.2 signs and refuses
  changed data.
- Both **build** for the phone's `wasm32-unknown-unknown` with `getrandom`'s `wasm_js`, which the
  phone app already uses. They were not yet **run** in a WebView.

Before step 1 is released:

- Tests with many simulated devices that connect, disconnect, forward, are put back from a backup
  and edit at random: all end with the same notes and none lost.
- Tests for each attack above: old sheet, forged sheet, removed device, two lists at once, someone
  in the middle while connecting. Fuzzing of everything read before a caller is known.
- By hand on real machines: Linux, Windows and an Android phone. *Run on real Windows machines* is
  still open in the [roadmap](../ROADMAP.md).
