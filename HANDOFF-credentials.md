# Handoff: credential keys for the MasterHUB (macOS)

## Goal

Press a MasterHUB key → Touch ID → the stored credential is typed into the focused field.
Nothing secret in profile files, logs, the clipboard or command lines. Ship it in **HubDeck** and in
**OpenDeck** (through the MasterHUB plugin), with automated tests.

## Repos (forks, all build on macOS arm64)

| Repo | Role | Where text typing lives today |
|---|---|---|
| [bromptonista/hubdeck](https://github.com/bromptonista/hubdeck) | standalone app (Tauri, Rust + React) | `core.text` in `app/src-tauri/src/engine/exec.rs`, action list in `engine/actions.rs` |
| [bromptonista/OpenDeck](https://github.com/bromptonista/OpenDeck) | host app (Tauri, Rust + Svelte) | starterpack `Simulate Input`: `plugins/com.amansprojects.starterpack.sdPlugin/src/input_simulation.rs` |
| [bromptonista/opendeck-masterhub](https://github.com/bromptonista/opendeck-masterhub) | MasterHUB device plugin for OpenDeck (Rust, hidapi) | none yet; one file per action in `src/` |

Build steps and toolchain: [BUILD-NOTES-macos.md](BUILD-NOTES-macos.md). Use Rust 1.99 (1.93 fails
HubDeck's release build), pnpm 10 for HubDeck, Deno for OpenDeck.

## Known so far (tested on hardware)

- Both apps type text through `enigo` (`CGEventKeyboardSetUnicodeString`): accents, `@`, newlines OK,
  clipboard untouched.
- Both store action settings as **plain JSON** (`~/Library/Application Support/dev.hubdeck.app/profiles/`,
  `~/Library/Application Support/opendeck/profiles/`). Secrets must never go there.
- OpenDeck's settings fields get macOS smart quotes; anything parsed must survive that.

## Design

- **Storage:** macOS Keychain generic-password items with `SecAccessControl` user presence
  (`kSecAccessControlUserPresence` or `.biometryCurrentSet`). The action stores only a reference
  (service + account). No custom crypto: the Keychain is AES-256 backed by the Secure Enclave, and
  post-quantum schemes cover key exchange and signatures, not this.
- **Read + type:** one shared Rust crate (e.g. `security-framework` or a small Swift helper behind
  an FFI), used by both apps: read → type with enigo → zeroize. Secret never in argv, env, logs or
  the clipboard. Optional: Tab/Return after.
- **Setup UI:** "Save credential" writes the Keychain item; the editor shows the reference only.

## Spikes first (they can sink the design)

1. **Secure input:** does enigo-typed text land in password fields (Safari login form, a native
   `NSSecureTextField`) while Secure Event Input is on?
2. **Focus:** does the Touch ID prompt steal focus from the target field, and does typing still land
   there afterwards? The key is pressed with another app in front.
3. **Logs:** type a canary string with each app's existing text action, then grep their logs and
   profile files for it.

## Tests

- Unit: action logic against a mock keychain and a mock typer (secret reaches the typer only, is
  never logged or serialized).
- Integration (macOS): temporary Keychain item without the biometric ACL, typed into a test app
  with an `NSSecureTextField`; assert the field value.
- Manual on hardware: Touch ID prompt, cancel, wrong finger, locked screen, key pressed with no field
  focused.

## Done when

Both apps have a credential action that passes the tests above, the spikes are written up, and no
secret appears in any file, log or clipboard during a full test run.
