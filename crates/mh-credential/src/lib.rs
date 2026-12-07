//! Credential keys: a key press asks the user to confirm (Touch ID on macOS), then types a saved
//! password into the field in front, without the clipboard.
//!
//! The password lives in the system's credential store ([`Store`]), under a name; the action's
//! settings hold only that name. [`type_credential`] is the one path from the store to the keyboard:
//! confirm, read, type, wipe. No error it returns contains the password, and nothing here logs.
//!
//! The confirmation is enforced by this code ([`Gate`]), not by the Keychain: an item the Keychain
//! itself locks behind Touch ID needs a signed app with a keychain entitlement, and HubDeck and
//! OpenDeck are signed ad hoc (`-34018 errSecMissingEntitlement`, docs/SPIKES-credentials.md).
//! A [`Store`] that the system locks itself can take [`Gate`]'s place later.

use zeroize::Zeroizing;

#[cfg(target_os = "macos")]
mod touchid;
#[cfg(target_os = "macos")]
pub use touchid::TouchId;

/// What to press after the password.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum After {
    #[default]
    Nothing,
    Tab,
    Return,
}

impl After {
    /// `"tab"`, `"return"`; anything else is nothing.
    pub fn from_param(s: &str) -> Self {
        match s {
            "tab" => After::Tab,
            "return" => After::Return,
            _ => After::Nothing,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The user cancelled the confirmation or it failed (wrong finger too many times).
    NotConfirmed,
    /// The confirmation cannot run here (no Touch ID and no password set, not supported).
    NoConfirmation(String),
    /// No password is saved under this name.
    NotSaved,
    /// The credential store failed.
    Store(String),
    /// Typing failed (no Accessibility permission, the keyboard did not answer).
    Typing,
    /// The name is not one this crate makes.
    BadName,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotConfirmed => write!(f, "not confirmed: nothing typed"),
            Error::NoConfirmation(why) => write!(f, "cannot confirm it is you: {why}"),
            Error::NotSaved => write!(f, "save the password first"),
            Error::Store(why) => write!(f, "credential store: {why}"),
            Error::Typing => write!(f, "could not type (allow the app under Privacy & Security > Accessibility)"),
            Error::BadName => write!(f, "the credential name may use letters, digits, - and _"),
        }
    }
}

impl std::error::Error for Error {}

/// Asks the person at the computer to confirm before a password is read.
pub trait Gate {
    /// Blocks until the user confirms (`Ok`) or not. `reason` is shown in the prompt.
    fn confirm(&self, reason: &str) -> Result<(), Error>;
}

/// Where passwords are kept, by name.
pub trait Store {
    fn get(&self, name: &str) -> Result<Zeroizing<String>, Error>;
    /// Saves the password; an empty one deletes it.
    fn set(&self, name: &str, password: &str) -> Result<(), Error>;
    fn has(&self, name: &str) -> bool;
}

/// Types into the app in front.
pub trait Typer {
    /// Types `text` in one go (macOS: `CGEventKeyboardSetUnicodeString`). Never key by key: that
    /// loses capitals and accents on some layouts.
    fn text(&mut self, text: &str) -> Result<(), Error>;
    fn press(&mut self, key: After) -> Result<(), Error>;
}

/// Names are made by the editor, e.g. `c8f3k2a1x`: letters, digits, `-` and `_`, up to 64.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Confirm, read, type, wipe. The password exists only between the read and the end of this call.
pub fn type_credential(gate: &dyn Gate, store: &dyn Store, typer: &mut dyn Typer, name: &str, after: After, reason: &str) -> Result<(), Error> {
    if !valid_name(name) {
        return Err(Error::BadName);
    }
    // before the prompt: no Touch ID for a key that has nothing to type
    if !store.has(name) {
        return Err(Error::NotSaved);
    }
    gate.confirm(reason)?;
    let password = store.get(name)?;
    typer.text(&password)?;
    drop(password);
    if after != After::Nothing {
        typer.press(after)?;
    }
    Ok(())
}

/// The system's credential store (macOS Keychain, Windows Credential Manager) under one service,
/// e.g. `"HubDeck credentials"`: a separate service from the app's other tokens, so nothing that
/// reads those can reach a password without the [`Gate`].
pub struct SystemStore {
    pub service: String,
}

impl SystemStore {
    pub fn new(service: impl Into<String>) -> Self {
        Self { service: service.into() }
    }

    fn entry(&self, name: &str) -> Result<keyring::Entry, Error> {
        if !valid_name(name) {
            return Err(Error::BadName);
        }
        keyring::Entry::new(&self.service, name).map_err(|e| Error::Store(e.to_string()))
    }
}

impl Store for SystemStore {
    fn get(&self, name: &str) -> Result<Zeroizing<String>, Error> {
        match self.entry(name)?.get_password() {
            Ok(p) if p.is_empty() => Err(Error::NotSaved),
            Ok(p) => Ok(Zeroizing::new(p)),
            Err(keyring::Error::NoEntry) => Err(Error::NotSaved),
            // keyring's errors name the platform failure, never the password
            Err(e) => Err(Error::Store(e.to_string())),
        }
    }

    fn set(&self, name: &str, password: &str) -> Result<(), Error> {
        let entry = self.entry(name)?;
        if password.is_empty() {
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(e) => Err(Error::Store(e.to_string())),
            }
        } else {
            entry.set_password(password).map_err(|e| Error::Store(e.to_string()))
        }
    }

    fn has(&self, name: &str) -> bool {
        // reading the item is the only way to know; the copy is wiped at once
        self.get(name).is_ok()
    }
}

/// A gate for systems without one yet: always refuses.
pub struct NoGate;

impl Gate for NoGate {
    fn confirm(&self, _reason: &str) -> Result<(), Error> {
        Err(Error::NoConfirmation("credential keys need Touch ID (macOS) for now".into()))
    }
}

/// The gate of this system.
pub fn system_gate() -> Box<dyn Gate + Send + Sync> {
    #[cfg(target_os = "macos")]
    return Box::new(TouchId);
    #[cfg(not(target_os = "macos"))]
    Box::new(NoGate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    const SECRET: &str = "Canary-pw é@#$x 1";

    struct MockGate(Result<(), Error>, RefCell<u32>);
    impl Gate for MockGate {
        fn confirm(&self, _: &str) -> Result<(), Error> {
            *self.1.borrow_mut() += 1;
            self.0.clone()
        }
    }

    #[derive(Default)]
    struct MockStore {
        items: RefCell<HashMap<String, String>>,
        reads: RefCell<u32>,
    }
    impl Store for MockStore {
        fn get(&self, name: &str) -> Result<Zeroizing<String>, Error> {
            *self.reads.borrow_mut() += 1;
            self.items.borrow().get(name).cloned().map(Zeroizing::new).ok_or(Error::NotSaved)
        }
        fn set(&self, name: &str, p: &str) -> Result<(), Error> {
            self.items.borrow_mut().insert(name.into(), p.into());
            Ok(())
        }
        fn has(&self, name: &str) -> bool {
            self.items.borrow().contains_key(name)
        }
    }

    #[derive(Default)]
    struct MockTyper {
        typed: Vec<String>,
        pressed: Vec<After>,
        fail: bool,
    }
    impl Typer for MockTyper {
        fn text(&mut self, t: &str) -> Result<(), Error> {
            if self.fail {
                return Err(Error::Typing);
            }
            self.typed.push(t.into());
            Ok(())
        }
        fn press(&mut self, k: After) -> Result<(), Error> {
            self.pressed.push(k);
            Ok(())
        }
    }

    fn store() -> MockStore {
        let s = MockStore::default();
        s.set("c1", SECRET).unwrap();
        s
    }

    #[test]
    fn confirmed_types_the_password_once_then_the_key() {
        let (gate, store, mut typer) = (MockGate(Ok(()), RefCell::new(0)), store(), MockTyper::default());
        type_credential(&gate, &store, &mut typer, "c1", After::Return, "type it").unwrap();
        assert_eq!(typer.typed, [SECRET]);
        assert_eq!(typer.pressed, [After::Return]);
        assert_eq!(*gate.1.borrow(), 1);
    }

    #[test]
    fn not_confirmed_reads_and_types_nothing() {
        let (gate, store, mut typer) = (MockGate(Err(Error::NotConfirmed), RefCell::new(0)), store(), MockTyper::default());
        assert_eq!(type_credential(&gate, &store, &mut typer, "c1", After::Tab, "r"), Err(Error::NotConfirmed));
        assert_eq!(*store.reads.borrow(), 0, "the password is not read before the user confirms");
        assert!(typer.typed.is_empty() && typer.pressed.is_empty());
    }

    #[test]
    fn nothing_saved_asks_for_nothing() {
        let (gate, store, mut typer) = (MockGate(Ok(()), RefCell::new(0)), store(), MockTyper::default());
        assert_eq!(type_credential(&gate, &store, &mut typer, "other", After::Nothing, "r"), Err(Error::NotSaved));
        assert_eq!(*gate.1.borrow(), 0, "no prompt for an empty key");
    }

    #[test]
    fn bad_names_are_refused_before_anything() {
        let (gate, store, mut typer) = (MockGate(Ok(()), RefCell::new(0)), store(), MockTyper::default());
        for name in ["", "a b", "../x", &"x".repeat(65)] {
            assert_eq!(type_credential(&gate, &store, &mut typer, name, After::Nothing, "r"), Err(Error::BadName));
        }
        assert_eq!(*gate.1.borrow(), 0);
    }

    #[test]
    fn no_error_carries_the_password() {
        let (gate, store) = (MockGate(Ok(()), RefCell::new(0)), store());
        let mut typer = MockTyper { fail: true, ..Default::default() };
        let err = type_credential(&gate, &store, &mut typer, "c1", After::Nothing, "r").unwrap_err();
        assert_eq!(err, Error::Typing);
        let shown = [
            err.to_string(),
            format!("{err:?}"),
            Error::NotConfirmed.to_string(),
            Error::NotSaved.to_string(),
            Error::BadName.to_string(),
            Error::NoConfirmation("x".into()).to_string(),
            Error::Store("x".into()).to_string(),
        ];
        for s in shown {
            assert!(!s.contains(SECRET) && !s.contains("Canary"), "{s}");
        }
    }

    #[test]
    fn after_from_param() {
        assert_eq!(After::from_param("tab"), After::Tab);
        assert_eq!(After::from_param("return"), After::Return);
        assert_eq!(After::from_param(""), After::Nothing);
        assert_eq!(After::from_param("\u{201c}tab\u{201d}"), After::Nothing, "smart quotes are not a key");
    }

    #[test]
    fn no_gate_refuses() {
        assert!(matches!(NoGate.confirm("r"), Err(Error::NoConfirmation(_))));
    }
}
