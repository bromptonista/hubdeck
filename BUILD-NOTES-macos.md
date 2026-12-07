# Building and testing HubDeck on macOS: notes

Notes from building this fork from source and testing it on a real Cooler Master MasterHUB, 2026-12-07.
Upstream: [Przemotar/hubdeck](https://github.com/Przemotar/hubdeck), v0.2.5 (no source changes in this fork).

## Machine

- macOS 27.0.1, Apple silicon (arm64)
- Node 25.6.1, pnpm 10.34.9 (installed with `npm install -g pnpm@10`; Node 25 no longer ships corepack)
- Rust: see below

## Build

```sh
cd app
pnpm install --frozen-lockfile
RUSTUP_TOOLCHAIN=1.99.0 pnpm tauri build --bundles app
```

The app lands in `target/release/bundle/macos/HubDeck.app` (about 27 MB). `--bundles app` skips the
`.dmg`. No signing or notarisation keys are needed: Tauri signs the bundle ad hoc (`signingIdentity: "-"`).

### Rust version

- **Rust 1.93.1 fails** the release build: `error[E0463]: can't find crate for phf_macros` and
  `... for zerofrom_derive`, although both proc-macro dylibs are built. Not investigated further; the
  release profile (`lto = true`, `panic = "abort"`, `codegen-units = 1`) with an older toolchain is the
  likely cause.
- **Rust 1.99.0 builds** with no changes. The README asks for 1.90 or later and CI uses current
  stable, so use a recent stable toolchain.

## Install

```sh
ditto target/release/bundle/macos/HubDeck.app /Applications/HubDeck.app
open /Applications/HubDeck.app
```

To type text or send shortcuts, macOS needs HubDeck allowed under System Settings > Privacy &
Security > Accessibility. A copy moved to /Applications may need to be allowed again.

## Hardware test

Modules attached: Base, 15xKey, Dial, 3xKnob, 2xRoller.

- macOS lists every module under its built-in generic HID driver (`AppleUserHIDEventDriver`,
  vendor `0x2516`); no extra driver is needed.
- HubDeck found the 15-key, Dial, 3-knob and 2-roller modules and drew them where they sit; the
  base shows as the edge lighting.
- A key with the **Text** action typed this into TextEdit exactly, with no clipboard use:

  ```
  HubDeck test é ü test@example.com
  Line two 2026-12-07
  ```

  Accented letters, `@`, a line break and the `{date}` placeholder all worked.

## Compared with OpenDeck

Tested the same day: OpenDeck 2.14.3 built from source, with
[KamilKobylarek/opendeck-masterhub](https://github.com/KamilKobylarek/opendeck-masterhub) 0.2.0.

- Its **Simulate Input** action typed `OpenDeck test é ü test@example.com` correctly.
- Text is written as `[t("...")]`. On macOS the field turns straight quotes into curly ones, which
  the action can't parse. Turn off Smart Quotes for the field first (right-click > Substitutions).
- It found the 15-key, Dial and 3-knob modules. The 2-roller module did not show in macOS's USB
  list at that point either, so it was probably not attached yet.
