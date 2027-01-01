//! The same calls for every client, with JSON text for what a call returns:
//! `{"send": [frames], "added": [messages]}`, [`Room::view`] or the history.
//! Browsers reach them through `wasm-bindgen`, iOS and Android through UniFFI.

use crate::{Error, Output, Role, Room, new_identity};

fn output(result: Result<Output, Error>) -> Result<String, Error> {
    result.and_then(|out| serde_json::to_string(&out).map_err(|_| Error::State))
}

fn role(guest: bool) -> Role {
    if guest { Role::Guest } else { Role::Member }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    use super::*;

    fn js<T>(result: Result<T, Error>) -> Result<T, JsError> {
        result.map_err(|e| JsError::new(&e.to_string()))
    }

    /// Creates a device identity for encrypted local storage.
    #[wasm_bindgen(js_name = newIdentity)]
    pub fn new_device(name: &str, guest: bool) -> Result<Vec<u8>, JsError> {
        js(new_identity(name, role(guest)))
    }

    /// Browser binding for one room.
    #[wasm_bindgen]
    pub struct Chat(Room);

    #[wasm_bindgen]
    impl Chat {
        /// Opens a new or saved room.
        #[wasm_bindgen(constructor)]
        pub fn new(identity: &[u8], room: &str, state: Option<Vec<u8>>) -> Result<Chat, JsError> {
            js(Room::open(identity, room, state.as_deref())).map(Chat)
        }

        /// Starts replay from the saved cursor.
        pub fn connected(&mut self) -> Result<String, JsError> {
            js(output(Ok(self.0.connected())))
        }

        /// Applies a relay frame at the supplied Unix time in milliseconds.
        pub fn handle(&mut self, frame: &str, now: f64) -> Result<String, JsError> {
            js(output(self.0.handle(frame, now as u64)))
        }

        /// Queues a JSON payload for delivery.
        pub fn send(&mut self, payload: &str, now: f64) -> Result<String, JsError> {
            js(output(self.0.send(payload, now as u64)))
        }

        /// Approves a pending device after checking its code.
        pub fn approve(&mut self, rid: &str) -> Result<String, JsError> {
            js(output(self.0.approve(rid)))
        }

        /// Declines a pending request.
        pub fn deny(&mut self, rid: &str) -> Result<String, JsError> {
            js(output(self.0.deny(rid)))
        }

        /// Removes a device from the group.
        pub fn remove(&mut self, device: &str) -> Result<String, JsError> {
            js(output(self.0.remove(device)))
        }

        /// Returns the room status and devices as JSON.
        pub fn view(&self) -> String {
            self.0.view().to_string()
        }

        /// Returns the locally retained messages as JSON.
        pub fn history(&self) -> Result<String, JsError> {
            js(serde_json::to_string(self.0.history()).map_err(|_| Error::State))
        }

        /// Serializes room state for encrypted storage.
        pub fn save(&mut self) -> Result<Vec<u8>, JsError> {
            // The browser commits Output.added alongside this snapshot as
            // individual encrypted records. Native clients keep a single blob.
            self.0.saved.history.clear();
            js(self.0.save())
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod native {
    use std::sync::{Arc, Mutex, MutexGuard};

    use super::*;

    /// Failure reported to a native client.
    #[derive(Debug, thiserror::Error, uniffi::Error)]
    pub enum ChatFailure {
        #[error("{reason}")]
        Failed { reason: String },
    }

    impl From<Error> for ChatFailure {
        fn from(error: Error) -> Self {
            Self::Failed {
                reason: error.to_string(),
            }
        }
    }

    /// A new device identity, to keep encrypted.
    #[uniffi::export]
    pub fn new_device(name: String, guest: bool) -> Result<Vec<u8>, ChatFailure> {
        Ok(new_identity(&name, role(guest))?)
    }

    /// One room on this device; see the crate's [`Room`].
    #[derive(uniffi::Object)]
    pub struct Chat(Mutex<Room>);

    impl Chat {
        fn room(&self) -> MutexGuard<'_, Room> {
            // A panic aborts, so the lock is never left poisoned.
            self.0.lock().unwrap_or_else(|e| e.into_inner())
        }
    }

    #[uniffi::export]
    impl Chat {
        /// Opens a new or saved room.
        #[uniffi::constructor]
        pub fn open(
            identity: Vec<u8>,
            room: String,
            state: Option<Vec<u8>>,
        ) -> Result<Arc<Self>, ChatFailure> {
            let room = Room::open(&identity, &room, state.as_deref())?;
            Ok(Arc::new(Self(Mutex::new(room))))
        }

        /// Starts replay from the saved cursor.
        pub fn connected(&self) -> Result<String, ChatFailure> {
            Ok(output(Ok(self.room().connected()))?)
        }

        /// Applies a relay frame at the supplied Unix time in milliseconds.
        pub fn handle(&self, frame: String, now: u64) -> Result<String, ChatFailure> {
            Ok(output(self.room().handle(&frame, now))?)
        }

        /// Queues a JSON payload for delivery.
        pub fn send(&self, payload: String, now: u64) -> Result<String, ChatFailure> {
            Ok(output(self.room().send(&payload, now))?)
        }

        /// Approves a pending device after checking its code.
        pub fn approve(&self, rid: String) -> Result<String, ChatFailure> {
            Ok(output(self.room().approve(&rid))?)
        }

        /// Declines a pending request.
        pub fn deny(&self, rid: String) -> Result<String, ChatFailure> {
            Ok(output(self.room().deny(&rid))?)
        }

        /// Removes a device from the group.
        pub fn remove(&self, device: String) -> Result<String, ChatFailure> {
            Ok(output(self.room().remove(&device))?)
        }

        /// Returns the room status and devices as JSON.
        pub fn view(&self) -> String {
            self.room().view().to_string()
        }

        /// Returns the locally retained messages as JSON.
        pub fn history(&self) -> Result<String, ChatFailure> {
            Ok(serde_json::to_string(self.room().history()).map_err(|_| Error::State)?)
        }

        /// Serializes room state for encrypted storage.
        pub fn save(&self) -> Result<Vec<u8>, ChatFailure> {
            Ok(self.room().save()?)
        }
    }
}
