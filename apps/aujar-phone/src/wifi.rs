//! Calls to a computer on the same Wi-Fi. The app carries the bytes; what they are is only known
//! here (`aujar_vault::notes::sync::wifi`).

use crate::failed;
use aujar_vault::notes::sync::wifi::{self, Ask, Call, Invite, Link, Welcome};
use wasm_bindgen::prelude::*;

/// A computer to call, and the call.
#[wasm_bindgen]
pub struct Wifi {
    invite: Invite,
    call: Option<Call>,
    link: Option<Link>,
}

#[wasm_bindgen]
impl Wifi {
    /// `known` is the text of the QR code, or what [`Wifi::keep`] gave.
    #[wasm_bindgen(constructor)]
    pub fn new(known: &str) -> Result<Wifi, JsError> {
        let invite = Invite::read(known)
            .or_else(|| serde_json::from_str(known).ok())
            .ok_or_else(|| failed("This is not the code of a computer, or not all of it"))?;

        Ok(Self {
            invite,
            call: None,
            link: None,
        })
    }

    pub fn keep(&self) -> Result<String, JsError> {
        serde_json::to_string(&self.invite).map_err(failed)
    }

    pub fn addresses(&self) -> Vec<String> {
        self.invite
            .addresses
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    pub fn port(&self) -> u16 {
        self.invite.port
    }

    /// To send to the whole network when the computer is not where it was.
    pub fn find(&self) -> Vec<u8> {
        self.invite.find()
    }

    /// `answer` came from `address`: call it there from now on, if it is that computer.
    pub fn found(&mut self, address: &str, answer: &[u8]) -> bool {
        let Some((port, address)) = self
            .invite
            .found(answer)
            .zip(address.parse().ok())
            .filter(|(_, address)| wifi::is_near(*address))
        else {
            return false;
        };

        self.invite.port = port;
        self.at(address);
        true
    }

    fn at(&mut self, address: std::net::Ipv4Addr) {
        self.invite.addresses.retain(|known| *known != address);
        self.invite.addresses.insert(0, address);
        self.invite.addresses.truncate(4);
    }

    /// It answered at `address`: try that one first.
    pub fn reached(&mut self, address: &str) {
        if let Ok(address) = address.parse() {
            self.at(address);
        }
    }

    /// The first thing to send in a call.
    pub fn hello(&mut self) -> Result<Vec<u8>, JsError> {
        let call = self.invite.call().map_err(failed)?;
        let hello = call.hello.clone();

        self.link = None;
        self.call = Some(call);
        Ok(hello)
    }

    /// The answer to it.
    pub fn answered(&mut self, answer: &[u8]) -> Result<(), JsError> {
        let call = self
            .call
            .take()
            .ok_or_else(|| failed("Nobody was called"))?;

        self.link = Some(call.answered(answer).map_err(failed)?);
        Ok(())
    }

    fn say(&mut self, ask: &Ask) -> Result<Vec<u8>, JsError> {
        let link = self
            .link
            .as_mut()
            .ok_or_else(|| failed("Nobody was called"))?;

        link.seal(&ask.to_bytes()).map_err(failed)
    }

    pub fn join(&mut self, name: &str) -> Result<Vec<u8>, JsError> {
        self.say(&Ask::Join(name.to_owned()))
    }

    pub fn list(&mut self, folder: &str) -> Result<Vec<u8>, JsError> {
        self.say(&Ask::List(folder.to_owned()))
    }

    pub fn read(&mut self, paths: Vec<String>) -> Result<Vec<u8>, JsError> {
        self.say(&Ask::Read(paths))
    }

    pub fn write(&mut self, path: &str, bytes: Vec<u8>) -> Result<Vec<u8>, JsError> {
        self.say(&Ask::Write(path.to_owned(), bytes))
    }

    pub fn leave(&mut self) -> Result<Vec<u8>, JsError> {
        self.say(&Ask::Leave)
    }

    /// What the computer said. `undefined` when it cannot be from it: the call is over.
    pub fn open(&mut self, sealed: &[u8]) -> Result<Option<Vec<u8>>, JsError> {
        let Some(said) = self.link.as_mut().and_then(|link| link.open(sealed)) else {
            self.link = None;
            return Ok(None);
        };

        wifi::read_answer(&said)
            .map(|rest| Some(rest.to_vec()))
            .map_err(failed)
    }

    /// Let in: how to call from now on is kept here. Gives the computer's name, the folder's key
    /// file and the code for it.
    pub fn welcome(&mut self, said: &[u8]) -> Result<Vec<JsValue>, JsError> {
        let welcome: Welcome = serde_json::from_slice(said).map_err(failed)?;

        self.invite = welcome.next(&self.invite);
        self.link = None;
        Ok(vec![
            welcome.name.into(),
            js_sys::Uint8Array::from(welcome.lock.as_slice()).into(),
            welcome.code.reveal().into(),
        ])
    }
}

/// The files that were read, `null` for one that is not there. Fewer than asked for: the rest has
/// to be asked for again.
#[wasm_bindgen(js_name = filesOf)]
pub fn files_of(said: &[u8]) -> Result<Vec<JsValue>, JsError> {
    let files = wifi::read_files(said).ok_or_else(|| failed("The answer is not complete"))?;

    Ok(files
        .into_iter()
        .map(|file| {
            file.map_or(JsValue::NULL, |file| {
                js_sys::Uint8Array::from(file.as_slice()).into()
            })
        })
        .collect())
}
