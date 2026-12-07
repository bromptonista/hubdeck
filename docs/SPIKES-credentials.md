# Credential keys: spike results (macOS)

Run 2026-12-07 on macOS 27, Apple silicon, Touch ID present (`LAContext.biometryType == touchID`),
Rust 1.99.0, enigo 0.6, security-framework 3.7.0. Spike code lived in a scratch folder, not in the repo.

## Spike 0 (added): can an ad-hoc-signed app create a Keychain item with a user-presence ACL?

**No.** `SecItemAdd` with `SecAccessControl` `kSecAccessControlUserPresence` returns
`-34018 errSecMissingEntitlement` from an ad-hoc-signed (linker-signed) binary, for both the
file-based login keychain and the data-protection keychain (`kSecUseDataProtectionKeychain`).

Keychain-enforced Touch ID needs a real signing identity with a `keychain-access-groups` /
`application-identifier` entitlement and a provisioning profile (Apple Developer account). This Mac
has no code-signing identity (`security find-identity -v -p codesigning`: 0). HubDeck and OpenDeck
both ship ad hoc signed.

Options:

- **A. Keychain-enforced (design as written):** sign with a Developer ID + provisioning profile.
  The OS refuses the read without Touch ID, whatever process asks. Needs an Apple Developer account
  and changes how both apps are built and distributed.
- **B. App-enforced:** plain Keychain item (the existing `keyring` path in `secrets.rs`, readable
  by the app that wrote it without a prompt; other apps get the standard Keychain "allow" dialog),
  read only after `LAContext.evaluatePolicy(.deviceOwnerAuthentication)` succeeds. Works ad hoc
  signed. Weaker: the gate is in our code, so code running as the app (or a modified binary that
  the user re-allows) can skip it.

## Spike 1: does enigo-typed text land in password fields with Secure Event Input on?

Native `NSSecureTextField` (test app built with `swiftc`, field focused, `IsSecureEventInputEnabled()
== true` before typing), canary `Spk1-pw é@#$x`:

| Target | `enigo.text()` | per-key `Key::Unicode` |
|---|---|---|
| `NSSecureTextField` | exact | `spk1-pw a234x` (lossy) |
| `NSTextField` | exact | `spk1-pw a234x` (lossy) |

- Secure Event Input does **not** block `text()` (`CGEventKeyboardSetUnicodeString`). Use `text()`.
- Per-key typing loses shift and non-ASCII on any field: a layout issue, unrelated to secure input.
  Never type secrets key by key.

Safari 27, local page, `enigo.text()` then Return, value read back through `document.title`:

| Safari field | Result |
|---|---|
| `<input type=text>` | exact |
| `<input type=password autocomplete=off>` | exact |
| login form (`autocomplete=current-password`, username field before it) | **nothing typed** |

On the login form, focusing the password field opens Safari's AutoFill menu (Company Portal...,
Passwords..., Suggest New Password). Return picks the first item, which opened the Company Portal
credential-provider dialog; with the menu closed by Escape first, the Safari window still lost key
status and the text went nowhere. So enigo typing works in Safari password fields, but Safari's
AutoFill UI can take the focus on real login forms (seen on this managed Mac with the Company Portal
extension; untested on a Mac without credential-provider extensions). Manual pass: press the key on a
real site's login form, with and without AutoFill turned on for the site.

## Spike 2: does the Touch ID prompt steal focus? (manual, pending)

Needs a finger on the sensor. Pass: press a Password key with TextEdit (or a login form) in front,
touch the sensor, check the text lands in the field that had focus before the prompt.

## Spike 3: canary in logs and profile files

Static audit (HubDeck): no `log::` call prints a binding's params; failed presses log
`"{place}: {message}"`, and no message of the Password path carries the password (unit test
`no_error_carries_the_password`). `core.text` stores its text in the profile JSON by design; the
Password action stores only the Keychain item's name. The runtime canary sweep (press a real key,
grep `~/Library/Logs/dev.hubdeck.app`, the profiles folder and the clipboard) needs a key press on
the hardware: a test copy (`automation`) does not run actions that act on the computer.

## What was built (HubDeck)

- `crates/mh-credential`: `Gate` (confirm the user), `Store` (system credential store by name),
  `Typer` (type in one go), and `type_credential`: name check, saved?, confirm, read, type, wipe
  (`Zeroizing`), then Tab/Return. macOS gate: `LAContext` `deviceOwnerAuthentication` (Touch ID,
  login password as fallback), 60 s limit. Other systems: `NoGate`, which refuses.
- HubDeck action **Password** (`core.credential`): params `credential` (item name, new param kind
  `credential`) and `after`. Runs on its own thread like HTTP keys, one prompt at a time; a cancel
  shows "Not typed" instead of an error corner; a test copy runs nothing. Left out of multi-actions
  and toggles.
- Keychain service `HubDeck credentials`, apart from the `HubDeck` service of integration tokens and
  Live-value tokens, so no other path can read a password without the gate.
- Editor: the Live-value `SecretField` with `credential`: the password is saved exactly as typed
  (no trim), through `credential_set` / `credential_saved`.

Tests: 7 unit tests against mocks (`cargo test -p mh-credential`); macOS integration test, a real
Keychain item typed into an `NSSecureTextField` with Secure Event Input on, clipboard unchanged
(`cargo test -p mh-credential --test macos_secure_field -- --ignored`, passes on this Mac).

Known limits: the gate is app-enforced (Spike 0); the Keychain's own copy of the password and the
copy keyring makes cannot be wiped by us; a password the main thread would type more than 4 s after
the ask is dropped (`keyboard()` stops waiting at 5 s); Safari AutoFill (above); a press with no
field focused types into whatever has the focus.
