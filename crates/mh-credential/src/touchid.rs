//! The macOS gate: LocalAuthentication's device-owner check, Touch ID with the login password as
//! the fallback (the same as the Keychain's `kSecAccessControlUserPresence`).

use crate::{Error, Gate};
use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSError, NSString};
use objc2_local_authentication::{LAContext, LAError, LAPolicy};
use std::time::Duration;

/// Longest wait for the user; then the prompt is closed.
const WAIT: Duration = Duration::from_secs(60);

pub struct TouchId;

impl Gate for TouchId {
    /// Blocks the calling thread (never the main thread: the prompt's answer arrives on another
    /// queue, but an app waiting on its main thread cannot draw meanwhile).
    fn confirm(&self, reason: &str) -> Result<(), Error> {
        let policy = LAPolicy::DeviceOwnerAuthentication;
        // SAFETY: LAContext is a plain Objective-C object made and used on this thread; the block
        // only sends on a channel, which is Send.
        unsafe {
            let context = LAContext::new();
            context.canEvaluatePolicy_error(policy).map_err(|e| Error::NoConfirmation(e.localizedDescription().to_string()))?;
            let (tx, rx) = std::sync::mpsc::channel::<Result<(), isize>>();
            let reply = RcBlock::new(move |ok: Bool, error: *mut NSError| {
                let code = if error.is_null() { LAError::AuthenticationFailed.0 } else { (*error).code() };
                let _ = tx.send(if ok.as_bool() { Ok(()) } else { Err(code) });
            });
            context.evaluatePolicy_localizedReason_reply(policy, &NSString::from_str(reason), &reply);
            match rx.recv_timeout(WAIT) {
                Ok(Ok(())) => Ok(()),
                Ok(Err(code)) => Err(refused(code)),
                Err(_) => {
                    context.invalidate();
                    Err(Error::NotConfirmed)
                }
            }
        }
    }
}

fn refused(code: isize) -> Error {
    match LAError(code) {
        LAError::PasscodeNotSet => Error::NoConfirmation("set a login password first".into()),
        LAError::NotInteractive => Error::NoConfirmation("no one can answer the prompt now".into()),
        // cancelled, wrong finger, the screen locked meanwhile, another app took over
        _ => Error::NotConfirmed,
    }
}
