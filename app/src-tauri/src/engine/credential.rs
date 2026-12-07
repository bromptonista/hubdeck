//! The Password key: Touch ID, then a password saved in the Keychain is typed into the field in
//! front (no clipboard). The binding's `credential` param holds only the item's name; the password
//! lives under its own Keychain service, apart from the integration tokens of `secrets.rs`, so a
//! Live value or a plugin that reads those can never send it anywhere. See `mh-credential`.

use mh_credential::{After, Error, Store, SystemStore, Typer, type_credential, valid_name};
use std::sync::atomic::{AtomicBool, Ordering};
use zeroize::Zeroizing;

pub const ACTION: &str = "core.credential";

const SERVICE: &str = "HubDeck credentials";

/// One prompt at a time: a second press while Touch ID is up does nothing.
static BUSY: AtomicBool = AtomicBool::new(false);

fn store() -> SystemStore {
    SystemStore::new(SERVICE)
}

/// Types through HubDeck's keyboard (enigo, on the main thread on macOS).
struct Keyboard;

impl Typer for Keyboard {
    fn text(&mut self, text: &str) -> Result<(), Error> {
        let text = Zeroizing::new(text.to_string());
        // `keyboard` stops waiting after 5 s, but a busy main thread could still run this later,
        // into whatever has the focus by then: a password typed late is not typed at all
        let asked = std::time::Instant::now();
        super::exec::keyboard(move |e| {
            if asked.elapsed() > std::time::Duration::from_secs(4) {
                return Err(String::new());
            }
            // enigo's errors are fixed words, but say nothing anyway: the password is in this call
            enigo::Keyboard::text(e, &text).map_err(|_| String::new())
        })
        .map_err(|_| Error::Typing)
    }

    fn press(&mut self, key: After) -> Result<(), Error> {
        let key = match key {
            After::Tab => enigo::Key::Tab,
            After::Return => enigo::Key::Return,
            After::Nothing => return Ok(()),
        };
        super::exec::keyboard(move |e| enigo::Keyboard::key(e, key, enigo::Direction::Click).map_err(|e| e.to_string())).map_err(|_| Error::Typing)
    }
}

/// A press of a Password key. Blocks while the user answers the prompt: run it beside the deck.
pub fn press(params: &serde_json::Value) -> Result<Option<String>, String> {
    let p = |k| super::actions::param_str(params, k);
    let name = p("credential").trim();
    if name.is_empty() {
        return Err("save the password first".into());
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return Ok(None);
    }
    let gate = mh_credential::system_gate();
    let result = type_credential(&*gate, &store(), &mut Keyboard, name, After::from_param(p("after")), "type a saved password");
    BUSY.store(false, Ordering::SeqCst);
    match result {
        Ok(()) => {
            // keys sent to an app that runs as administrator never arrive: say so
            if let Some(reason) = super::elevated::blocked_reason() {
                return Err(reason);
            }
            Ok(None)
        }
        Err(Error::NotConfirmed) => Ok(Some("Not typed".into())),
        Err(e) => Err(e.to_string()),
    }
}

/// Save the password of a Password key (`name` is the binding's `credential` param, made up by the
/// editor); an empty password deletes it. Kept exactly as typed: no trimming.
#[tauri::command]
pub fn credential_set(name: String, password: Zeroizing<String>) -> Result<(), String> {
    if !valid_name(&name) {
        return Err(Error::BadName.to_string());
    }
    store().set(&name, &password).map_err(|e| e.to_string())
}

/// Whether a password is saved under this name.
#[tauri::command]
pub fn credential_saved(name: String) -> bool {
    valid_name(&name) && store().has(&name)
}
