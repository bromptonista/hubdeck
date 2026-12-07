//! The whole path on a real Mac: a Keychain item (no Touch ID: the gate here always confirms) is
//! typed with enigo into a native NSSecureTextField while Secure Event Input is on, and the field
//! ends up holding exactly the password, with the clipboard untouched.
//!
//! Needs a logged-in GUI session and Accessibility permission for the process that runs it, and
//! takes the keyboard focus for a few seconds:
//!
//! ```sh
//! cargo test -p mh-credential --test macos_secure_field -- --ignored
//! ```
#![cfg(target_os = "macos")]

use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use mh_credential::{After, Error, Gate, Store, SystemStore, Typer, type_credential};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

const SERVICE: &str = "mh-credential integration test";
const NAME: &str = "itest";
// a canary, not a secret: capitals, accents, symbols and a space
const PASSWORD: &str = "Canary-Itest é@#$x 9";

struct Yes;
impl Gate for Yes {
    fn confirm(&self, _: &str) -> Result<(), Error> {
        Ok(())
    }
}

struct Real(Enigo);
impl Typer for Real {
    fn text(&mut self, t: &str) -> Result<(), Error> {
        self.0.text(t).map_err(|_| Error::Typing)
    }
    fn press(&mut self, k: After) -> Result<(), Error> {
        let key = match k {
            After::Tab => Key::Tab,
            After::Return => Key::Return,
            After::Nothing => return Ok(()),
        };
        self.0.key(key, Direction::Click).map_err(|_| Error::Typing)
    }
}

#[test]
#[ignore = "drives the real keyboard and Keychain: run with --ignored on a Mac"]
fn password_lands_in_a_secure_text_field() {
    let dir = std::env::temp_dir().join("mh-credential-itest");
    std::fs::create_dir_all(&dir).unwrap();
    let app = dir.join("secure_field");
    let src = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/secure_field.swift");
    let built = Command::new("swiftc").args(["-O", src, "-o"]).arg(&app).status().expect("swiftc");
    assert!(built.success(), "swiftc failed");

    let clipboard = || Command::new("pbpaste").output().map(|o| o.stdout).unwrap_or_default();
    let clip_before = clipboard();

    let store = SystemStore::new(SERVICE);
    store.set(NAME, PASSWORD).unwrap();

    let mut child = Command::new(&app).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let ready = lines.next().unwrap().unwrap();
    assert!(ready.starts_with("READY secureInput=true"), "the secure field has the focus: {ready}");

    let typed = type_credential(&Yes, &store, &mut Real(Enigo::new(&Settings::default()).unwrap()), NAME, After::Return, "test");
    let result = lines.next().unwrap().unwrap();
    let _ = child.wait();
    store.set(NAME, "").unwrap();
    assert!(!store.has(NAME), "the test item is gone");

    typed.unwrap();
    assert_eq!(clipboard(), clip_before, "the clipboard is not touched");
    assert_eq!(result, format!("RESULT[return] secureInput=false value=<{PASSWORD}>"));
}
