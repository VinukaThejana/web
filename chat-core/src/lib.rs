//! Saved, end-to-end encrypted chat for vinuka.dev, on MLS (RFC 9420) through
//! OpenMLS. The web, iOS and Android clients all run this one state machine.
//! It does no I/O: a client feeds it the relay's frames, sends the frames it
//! returns, and keeps [`Room::save`]'s bytes, encrypted, after every call.
//!
//! - Every device has its own signature key. A room link carries no key.
//! - A new device asks to join. A member approves it after comparing its
//!   safety code, which adds it to the MLS group.
//! - Removing a device changes the group's keys. A member's device also
//!   replaces its own keys once a day, so a stolen key stops being useful.
//! - The relay orders and keeps ciphertext for 30 days. MLS deletes each
//!   message key after use, so this state keeps the history it has read. A new
//!   device reads nothing from before it was approved.
//!
//! The relay is not trusted with content. It can still see who connects, when,
//! and how much they send, and it can drop or delay frames.

use std::collections::HashMap;

use base64::{Engine, engine::general_purpose::STANDARD as B64};
use openmls::prelude::{
    tls_codec::{Deserialize as _, Serialize as _},
    *,
};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::{OpenMlsProvider, random::OpenMlsRand};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

mod ffi;

#[cfg(not(target_arch = "wasm32"))]
uniffi::setup_scaffolding!();

const SUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;
/// Messages are padded to a multiple of this, so lengths say less.
const PADDING: usize = 256;
/// A member's device replaces its own keys when it last did so this long ago.
const UPDATE_AFTER_MS: u64 = 24 * 60 * 60 * 1000;
/// How long, how many and how much history a device keeps.
const HISTORY_MS: u64 = 30 * 24 * 60 * 60 * 1000;
const HISTORY_ITEMS: usize = 1000;
const HISTORY_BYTES: usize = 30 * 1024 * 1024;

/// What went wrong, in words a person can read.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the saved chat state can't be read")]
    State,
    #[error("that frame can't be read")]
    Frame,
    #[error("that request is gone")]
    NoRequest,
    #[error("that device's request doesn't match who it says it is")]
    Impostor,
    #[error("only a signed-in member can do that")]
    NotMember,
    #[error("this device isn't in the room yet")]
    NotJoined,
    #[error("wait for the last change to finish")]
    Busy,
    #[error("encryption failed: {0}")]
    Mls(String),
}

fn mls(error: impl std::fmt::Debug) -> Error {
    Error::Mls(format!("{error:?}"))
}

/// Signed in, or here with a guest link. Guests can only read and talk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Member,
    Guest,
}

/// What a device's MLS credential says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Who {
    name: String,
    role: Role,
}

impl Who {
    fn of(credential: &Credential) -> Option<Self> {
        let basic = BasicCredential::try_from(credential.clone()).ok()?;
        serde_json::from_slice(basic.identity()).ok()
    }
}

#[derive(Serialize, Deserialize)]
struct Identity {
    who: Who,
    key: SignatureKeyPair,
}

/// A new device identity named `name`, to keep, encrypted, and open rooms
/// with. The name is cut to 40 characters, as tickets cut it.
pub fn new_identity(name: &str, role: Role) -> Result<Vec<u8>, Error> {
    let key = SignatureKeyPair::new(SUITE.signature_algorithm()).map_err(mls)?;
    let who = Who {
        name: name.chars().take(40).collect(),
        role,
    };
    serde_json::to_vec(&Identity { who, key }).map_err(|_| Error::State)
}

/// A message this device has read or sent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub seq: u64,
    pub id: String,
    /// From the sender's MLS credential, not from the relay.
    pub from: String,
    pub role: Role,
    /// Unix milliseconds.
    pub at: u64,
    /// The client's payload; null when it couldn't be decrypted.
    pub payload: Value,
    pub mine: bool,
}

/// A message waiting to come back from the relay.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Outgoing {
    id: String,
    at: u64,
    payload: Value,
    /// The ciphertext and the epoch it was made for, once encrypted.
    body: Option<(String, u64)>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    room: String,
    /// The last log entry handled.
    cursor: u64,
    joined: bool,
    /// Which creation of the room this group came from.
    genesis: Option<String>,
    /// This device's unconfirmed commit, or room creation.
    commit: Option<String>,
    /// The key package waiting for approval.
    join: Option<String>,
    /// When this device last replaced its keys.
    updated_at: u64,
    /// A member took this device out, or turned it down. It doesn't ask
    /// again by itself: forgetting the room does, as a new device.
    #[serde(default)]
    removed: bool,
    #[serde(default)]
    denied: bool,
    history: Vec<Item>,
    outbox: Vec<Outgoing>,
    /// OpenMLS's storage, written whole so it never half-updates.
    storage: Vec<(String, String)>,
}

#[derive(Debug, Clone, Deserialize)]
struct Request {
    rid: String,
    from: String,
    role: Role,
    body: String,
}

#[derive(Debug, Deserialize)]
struct Entry {
    seq: u64,
    kind: String,
    epoch: u64,
    id: String,
    at: u64,
    body: String,
    welcome: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Frame {
    /// First after `hello`: which room this is and where its epochs stand.
    Room {
        genesis: Option<String>,
        epoch: Option<u64>,
    },
    Entry(Entry),
    Request(Request),
    Resolved {
        rid: String,
    },
    /// The end of the replay.
    Synced,
    Created {
        id: String,
    },
    Stale {
        id: String,
    },
    Denied,
    #[serde(other)]
    Other,
}

/// What a call asks of the client: frames to send, and messages to add.
#[derive(Debug, Default, Serialize)]
pub struct Output {
    pub send: Vec<String>,
    pub added: Vec<Item>,
}

impl Output {
    fn frames(send: Vec<String>) -> Self {
        Self {
            send,
            added: Vec::new(),
        }
    }
}

/// One room on one device.
pub struct Room {
    identity: Identity,
    provider: OpenMlsRustCrypto,
    saved: Saved,
    group: Option<MlsGroup>,
    /// The relay's genesis and epoch, as last told.
    relay: (Option<String>, Option<u64>),
    synced: bool,
    requests: Vec<Request>,
}

fn random_id() -> String {
    let bytes: [u8; 16] = OpenMlsRustCrypto::default()
        .rand()
        .random_array()
        .expect("the OS random number generator failed");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 30 digits of SHA-256, in six groups, to read aloud and compare.
fn code(label: &str, bytes: &[u8]) -> String {
    let hash = Sha256::new()
        .chain_update(label.as_bytes())
        .chain_update(bytes)
        .finalize();
    hash.chunks(4)
        .take(6)
        .map(|c| {
            format!(
                "{:05}",
                u32::from_be_bytes([c[0], c[1], c[2], c[3]]) % 100_000
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn wire(message: &MlsMessageOut) -> Result<String, Error> {
    Ok(B64.encode(message.tls_serialize_detached().map_err(mls)?))
}

fn unwire(body: &str) -> Result<MlsMessageIn, Error> {
    let bytes = B64.decode(body).map_err(|_| Error::Frame)?;
    MlsMessageIn::tls_deserialize_exact(bytes).map_err(mls)
}

fn commit_frame(id: &str, epoch: u64, commit: &MlsMessageOut) -> Result<String, Error> {
    Ok(json!({"t": "commit", "id": id, "epoch": epoch, "body": wire(commit)?}).to_string())
}

impl Room {
    /// Opens `room` for `identity` with the state [`Room::save`] gave last.
    pub fn open(identity: &[u8], room: &str, state: Option<&[u8]>) -> Result<Self, Error> {
        let identity: Identity = serde_json::from_slice(identity).map_err(|_| Error::State)?;
        let saved = match state {
            Some(bytes) => serde_json::from_slice::<Saved>(bytes).map_err(|_| Error::State)?,
            None => Saved {
                room: room.to_owned(),
                ..Saved::default()
            },
        };
        if saved.room != room {
            return Err(Error::State);
        }
        let provider = OpenMlsRustCrypto::default();
        {
            let mut values = provider
                .storage()
                .values
                .write()
                .map_err(|_| Error::State)?;
            for (k, v) in &saved.storage {
                values.insert(
                    B64.decode(k).map_err(|_| Error::State)?,
                    B64.decode(v).map_err(|_| Error::State)?,
                );
            }
        }
        let group = if saved.joined {
            MlsGroup::load(provider.storage(), &GroupId::from_slice(room.as_bytes()))
                .map_err(mls)?
        } else {
            None
        };
        Ok(Self {
            identity,
            provider,
            saved,
            group,
            relay: (None, None),
            synced: false,
            requests: Vec::new(),
        })
    }

    /// Everything to keep. Store it encrypted, and replace the old copy in
    /// one step.
    pub fn save(&mut self) -> Result<Vec<u8>, Error> {
        let values: HashMap<Vec<u8>, Vec<u8>> = self
            .provider
            .storage()
            .values
            .read()
            .map_err(|_| Error::State)?
            .clone();
        self.saved.storage = values
            .iter()
            .map(|(k, v)| (B64.encode(k), B64.encode(v)))
            .collect();
        serde_json::to_vec(&self.saved).map_err(|_| Error::State)
    }

    /// Messages retained in the local snapshot.
    pub fn history(&self) -> &[Item] {
        &self.saved.history
    }

    /// The frame to send when a socket opens.
    pub fn connected(&mut self) -> Output {
        self.synced = false;
        self.requests.clear();
        Output::frames(vec![
            json!({"t": "hello", "after": self.saved.cursor}).to_string(),
        ])
    }

    /// Handles one frame from the relay. Frames this doesn't know, such as
    /// presence, change nothing. `now` is Unix milliseconds.
    pub fn handle(&mut self, frame: &str, now: u64) -> Result<Output, Error> {
        let mut out = Output::default();
        match serde_json::from_str::<Frame>(frame).map_err(|_| Error::Frame)? {
            Frame::Room { genesis, epoch } => {
                // A group from another creation of this room is no use.
                if self.saved.joined && self.saved.genesis != genesis && genesis.is_some() {
                    self.leave();
                }
                self.relay = (genesis, epoch);
            }
            Frame::Entry(entry) => self.entry(entry, now, &mut out)?,
            Frame::Request(request) => {
                self.requests.retain(|r| r.rid != request.rid);
                if self.identity.who.role == Role::Member {
                    self.requests.push(request);
                }
            }
            Frame::Resolved { rid } => self.requests.retain(|r| r.rid != rid),
            Frame::Synced => self.synced(now, &mut out)?,
            Frame::Created { id } => {
                if self.saved.commit.as_ref() == Some(&id) {
                    self.saved.commit = None;
                    self.relay = (Some(id), Some(0));
                    self.flush(&mut out)?;
                }
            }
            Frame::Stale { id } => self.stale(&id, &mut out)?,
            Frame::Denied => {
                self.saved.denied = true;
                self.saved.join = None;
            }
            Frame::Other => {}
        }
        Ok(out)
    }

    /// Queues `payload` (JSON) and encrypts it now if the room is ready.
    pub fn send(&mut self, payload: &str, now: u64) -> Result<Output, Error> {
        if self.group.is_none() {
            return Err(Error::NotJoined);
        }
        let payload = serde_json::from_str(payload).map_err(|_| Error::Frame)?;
        self.saved.outbox.push(Outgoing {
            id: random_id(),
            at: now,
            payload,
            body: None,
        });
        let mut out = Output::default();
        self.flush(&mut out)?;
        Ok(out)
    }

    /// Adds the device that sent request `rid`. Compare its safety code first.
    pub fn approve(&mut self, rid: &str) -> Result<Output, Error> {
        self.member_change()?;
        let request = self
            .requests
            .iter()
            .find(|r| r.rid == rid)
            .ok_or(Error::NoRequest)?
            .clone();
        let (key_package, who) = self.check(&request)?;
        // The credential must say what the relay's ticket says.
        if who.name != request.from || who.role != request.role {
            return Err(Error::Impostor);
        }
        let group = self.group.as_mut().ok_or(Error::NotJoined)?;
        let epoch = group.epoch().as_u64();
        // A device that lost its place (it was away past the log's 30 days)
        // asks again while still in the group: replace its old entry.
        let key = key_package.leaf_node().signature_key().as_slice();
        let old = group.members().find(|m| m.signature_key == key);
        let (commit, welcome) = if let Some(old) = old {
            let messages = group
                .swap_members(
                    &self.provider,
                    &self.identity.key,
                    &[old.index],
                    &[key_package],
                )
                .map_err(mls)?;
            (messages.commit, messages.welcome)
        } else {
            let (commit, welcome, _) = group
                .add_members(&self.provider, &self.identity.key, &[key_package])
                .map_err(mls)?;
            (commit, welcome)
        };
        let id = random_id();
        self.saved.commit = Some(id.clone());
        Ok(Output::frames(vec![
            json!({"t": "commit", "id": id, "epoch": epoch, "body": wire(&commit)?,
                   "welcome": wire(&welcome)?, "resolves": rid})
            .to_string(),
        ]))
    }

    /// Turns down request `rid`.
    pub fn deny(&mut self, rid: &str) -> Result<Output, Error> {
        if self.identity.who.role != Role::Member {
            return Err(Error::NotMember);
        }
        self.requests.retain(|r| r.rid != rid);
        Ok(Output::frames(vec![
            json!({"t": "deny", "rid": rid}).to_string(),
        ]))
    }

    /// Removes the device with safety code `device`, changing the keys.
    pub fn remove(&mut self, device: &str) -> Result<Output, Error> {
        self.member_change()?;
        let group = self.group.as_mut().ok_or(Error::NotJoined)?;
        let own = group.own_leaf_index();
        let index = group
            .members()
            .find(|m| m.index != own && code("device", &m.signature_key) == device)
            .map(|m| m.index)
            .ok_or(Error::NoRequest)?;
        let epoch = group.epoch().as_u64();
        let (commit, _, _) = group
            .remove_members(&self.provider, &self.identity.key, &[index])
            .map_err(mls)?;
        let id = random_id();
        self.saved.commit = Some(id.clone());
        Ok(Output::frames(vec![commit_frame(&id, epoch, &commit)?]))
    }

    /// What to show: where this device stands, who is in the group, who is
    /// waiting, and the codes to compare.
    pub fn view(&self) -> Value {
        let status = match &self.group {
            _ if !self.synced => "connecting",
            Some(_) => "ready",
            None if self.saved.denied => "denied",
            None if self.saved.removed => "removed",
            None => "waiting",
        };
        let devices: Vec<Value> = self
            .group
            .iter()
            .flat_map(|group| {
                let own = group.own_leaf_index();
                group.members().filter_map(move |m| {
                    let who = Who::of(&m.credential)?;
                    Some(
                        json!({"device": code("device", &m.signature_key), "name": who.name,
                                "role": who.role, "me": m.index == own}),
                    )
                })
            })
            .collect();
        let requests: Vec<Value> = self
            .requests
            .iter()
            .filter_map(|r| {
                let (key_package, _) = self.check(r).ok()?;
                let key = key_package.leaf_node().signature_key().as_slice();
                Some(json!({"rid": r.rid, "name": r.from, "role": r.role,
                            "device": code("device", key)}))
            })
            .collect();
        json!({
            "status": status,
            "my_code": code("device", self.identity.key.public()),
            "room_code": self.group.as_ref()
                .map(|g| code("room", g.epoch_authenticator().as_slice())),
            "devices": devices,
            "requests": requests,
            "sending": self.saved.outbox.len(),
            "busy": self.saved.commit.is_some(),
        })
    }

    fn check(&self, request: &Request) -> Result<(KeyPackage, Who), Error> {
        let bytes = B64.decode(&request.body).map_err(|_| Error::Frame)?;
        let key_package = KeyPackageIn::tls_deserialize_exact(bytes)
            .map_err(mls)?
            .validate(self.provider.crypto(), ProtocolVersion::Mls10)
            .map_err(mls)?;
        let who = Who::of(key_package.leaf_node().credential()).ok_or(Error::Impostor)?;
        Ok((key_package, who))
    }

    fn member_change(&self) -> Result<(), Error> {
        if self.identity.who.role != Role::Member {
            return Err(Error::NotMember);
        }
        if !self.synced || self.group.is_none() {
            return Err(Error::NotJoined);
        }
        if self.saved.commit.is_some() {
            return Err(Error::Busy);
        }
        Ok(())
    }

    fn credential(&self) -> Result<CredentialWithKey, Error> {
        let identity = serde_json::to_vec(&self.identity.who).map_err(|_| Error::State)?;
        Ok(CredentialWithKey {
            credential: BasicCredential::new(identity).into(),
            signature_key: self.identity.key.public().into(),
        })
    }

    /// Drops the group and its keys; the history read so far stays.
    fn leave(&mut self) {
        if let Some(mut group) = self.group.take() {
            // Nothing to do if it was never stored.
            let _ = group.delete(self.provider.storage());
        }
        self.saved.joined = false;
        self.saved.genesis = None;
        self.saved.commit = None;
        self.saved.join = None;
        // Ciphertext for the old group can't be sent to a new one.
        self.saved.outbox.iter_mut().for_each(|o| o.body = None);
    }

    fn synced(&mut self, now: u64, out: &mut Output) -> Result<(), Error> {
        self.synced = true;
        self.trim(now);
        // A creation the relay never took, or a group left behind because its
        // commits expired: start over.
        if self
            .group
            .as_ref()
            .is_some_and(|g| Some(g.epoch().as_u64()) != self.relay.1)
        {
            self.leave();
        }
        if let Some(group) = &mut self.group {
            // A commit still pending after the replay never reached the relay.
            group
                .clear_pending_commit(self.provider.storage())
                .map_err(mls)?;
            self.saved.commit = None;
            if self.identity.who.role == Role::Member
                && now.saturating_sub(self.saved.updated_at) > UPDATE_AFTER_MS
            {
                self.update_keys(now, out)?;
            }
            self.flush(out)?;
        } else if self.relay.1.is_none() && self.identity.who.role == Role::Member {
            self.create(now, out)?;
        } else if !self.saved.removed && !self.saved.denied {
            self.ask(out)?;
        }
        Ok(())
    }

    fn create(&mut self, now: u64, out: &mut Output) -> Result<(), Error> {
        let config = MlsGroupCreateConfig::builder()
            .ciphersuite(SUITE)
            .use_ratchet_tree_extension(true)
            .padding_size(PADDING)
            .build();
        let group = MlsGroup::new_with_group_id(
            &self.provider,
            &self.identity.key,
            &config,
            GroupId::from_slice(self.saved.room.as_bytes()),
            self.credential()?,
        )
        .map_err(mls)?;
        let id = random_id();
        self.group = Some(group);
        self.saved.removed = false;
        self.saved.joined = true;
        self.saved.genesis = Some(id.clone());
        self.saved.commit = Some(id.clone());
        self.saved.updated_at = now;
        out.send.push(json!({"t": "create", "id": id}).to_string());
        Ok(())
    }

    /// Asks to join, with a fresh key package unless one is waiting.
    fn ask(&mut self, out: &mut Output) -> Result<(), Error> {
        if self.saved.join.is_none() {
            let bundle = KeyPackage::builder()
                .build(
                    SUITE,
                    &self.provider,
                    &self.identity.key,
                    self.credential()?,
                )
                .map_err(mls)?;
            let bytes = bundle.key_package().tls_serialize_detached().map_err(mls)?;
            self.saved.join = Some(B64.encode(bytes));
        }
        out.send
            .push(json!({"t": "join", "body": self.saved.join}).to_string());
        Ok(())
    }

    fn update_keys(&mut self, now: u64, out: &mut Output) -> Result<(), Error> {
        let group = self.group.as_mut().ok_or(Error::NotJoined)?;
        let epoch = group.epoch().as_u64();
        let bundle = group
            .self_update(
                &self.provider,
                &self.identity.key,
                LeafNodeParameters::default(),
            )
            .map_err(mls)?;
        let id = random_id();
        self.saved.commit = Some(id.clone());
        self.saved.updated_at = now;
        out.send.push(commit_frame(&id, epoch, bundle.commit())?);
        Ok(())
    }

    /// Encrypts what is queued for the current epoch and sends it.
    fn flush(&mut self, out: &mut Output) -> Result<(), Error> {
        // Not before the replay ends, or while a commit is unconfirmed.
        if !self.synced || self.saved.commit.is_some() {
            return Ok(());
        }
        let Some(group) = &mut self.group else {
            return Ok(());
        };
        let epoch = group.epoch().as_u64();
        for message in &mut self.saved.outbox {
            if message.body.as_ref().is_none_or(|(_, e)| *e != epoch) {
                let inner = json!({"at": message.at, "p": message.payload});
                let sealed = group
                    .create_message(
                        &self.provider,
                        &self.identity.key,
                        inner.to_string().as_bytes(),
                    )
                    .map_err(mls)?;
                message.body = Some((wire(&sealed)?, epoch));
            }
            let body = message.body.as_ref().map(|(body, _)| body);
            out.send.push(
                json!({"t": "msg", "id": message.id, "epoch": epoch, "body": body}).to_string(),
            );
        }
        Ok(())
    }

    fn stale(&mut self, id: &str, out: &mut Output) -> Result<(), Error> {
        if self.saved.commit.as_deref() == Some(id) {
            self.saved.commit = None;
            if self.saved.genesis.as_deref() == Some(id) {
                // Someone else created the room first.
                self.leave();
                return self.ask(out);
            }
            if let Some(group) = &mut self.group {
                group
                    .clear_pending_commit(self.provider.storage())
                    .map_err(mls)?;
            }
        }
        self.flush(out)
    }

    fn entry(&mut self, entry: Entry, now: u64, out: &mut Output) -> Result<(), Error> {
        if entry.seq <= self.saved.cursor {
            return Ok(());
        }
        self.saved.cursor = entry.seq;
        match entry.kind.as_str() {
            "commit" => self.commit(entry, out),
            "msg" => self.message(entry, now, out),
            _ => Ok(()),
        }
    }

    fn commit(&mut self, entry: Entry, out: &mut Output) -> Result<(), Error> {
        let Some(group) = &mut self.group else {
            return self.welcome(entry, out);
        };
        let epoch = group.epoch().as_u64();
        if self.saved.commit.as_ref() == Some(&entry.id) {
            group.merge_pending_commit(&self.provider).map_err(mls)?;
            self.saved.commit = None;
        } else if entry.epoch == epoch {
            group
                .clear_pending_commit(self.provider.storage())
                .map_err(mls)?;
            self.saved.commit = None;
            let protocol = unwire(&entry.body)?
                .try_into_protocol_message()
                .map_err(mls)?;
            let processed = group
                .process_message(&self.provider, protocol)
                .map_err(mls)?;
            // Only a member's device may change the group.
            let allowed = matches!(processed.sender(), Sender::Member(_))
                && Who::of(processed.credential()).is_some_and(|w| w.role == Role::Member);
            match processed.into_content() {
                ProcessedMessageContent::StagedCommitMessage(staged) if allowed => {
                    let gone = staged.self_removed();
                    group
                        .merge_staged_commit(&self.provider, *staged)
                        .map_err(mls)?;
                    if gone {
                        self.leave();
                        self.saved.removed = true;
                        self.saved.outbox.clear();
                    }
                }
                _ => return Err(Error::Mls("a change that isn't allowed".into())),
            }
        }
        self.flush(out)
    }

    /// Joins from the welcome of an approval, if it is for this device.
    fn welcome(&mut self, entry: Entry, out: &mut Output) -> Result<(), Error> {
        let (Some(welcome), Some(_)) = (entry.welcome, &self.saved.join) else {
            return Ok(());
        };
        let MlsMessageBodyIn::Welcome(welcome) = unwire(&welcome)?.extract() else {
            return Err(Error::Frame);
        };
        let config = MlsGroupJoinConfig::builder()
            .use_ratchet_tree_extension(true)
            .padding_size(PADDING)
            .build();
        // Fails for a welcome meant for another device.
        let Ok(staged) = StagedWelcome::new_from_welcome(&self.provider, &config, welcome, None)
        else {
            return Ok(());
        };
        let group = staged.into_group(&self.provider).map_err(mls)?;
        if group.group_id().as_slice() != self.saved.room.as_bytes() {
            return Err(Error::Mls("a welcome to another room".into()));
        }
        self.group = Some(group);
        self.saved.joined = true;
        self.saved.join = None;
        self.saved.genesis = self.relay.0.clone();
        self.saved.removed = false;
        self.saved.denied = false;
        self.flush(out)
    }

    fn message(&mut self, entry: Entry, now: u64, out: &mut Output) -> Result<(), Error> {
        let Some(group) = &mut self.group else {
            return Ok(());
        };
        if entry.epoch != group.epoch().as_u64() {
            return Ok(());
        }
        // MLS can't decrypt a device's own messages: keep what was queued.
        let own = self.saved.outbox.iter().position(|o| {
            o.id == entry.id && o.body.as_ref().is_some_and(|(body, _)| *body == entry.body)
        });
        let item = if let Some(index) = own {
            let message = self.saved.outbox.remove(index);
            Item {
                seq: entry.seq,
                id: message.id,
                from: self.identity.who.name.clone(),
                role: self.identity.who.role,
                at: message.at,
                payload: message.payload,
                mine: true,
            }
        } else {
            let mut item = Item {
                seq: entry.seq,
                id: entry.id,
                from: "Unknown".into(),
                role: Role::Guest,
                at: entry.at,
                payload: Value::Null,
                mine: false,
            };
            let opened = unwire(&entry.body)
                .and_then(|m| m.try_into_protocol_message().map_err(mls))
                .and_then(|m| group.process_message(&self.provider, m).map_err(mls));
            if let Ok(processed) = opened {
                if let Some(who) = Who::of(processed.credential()) {
                    item.from = who.name;
                    item.role = who.role;
                }
                if let ProcessedMessageContent::ApplicationMessage(message) =
                    processed.into_content()
                    && let Ok(mut inner) = serde_json::from_slice::<Value>(&message.into_bytes())
                {
                    item.at = inner["at"].as_u64().unwrap_or(entry.at);
                    item.payload = inner["p"].take();
                }
            }
            item
        };
        self.saved.history.push(item);
        self.trim(now);
        if let Some(kept) = self.saved.history.last().filter(|i| i.seq == entry.seq) {
            out.added.push(kept.clone());
        }
        Ok(())
    }

    fn trim(&mut self, now: u64) {
        let history = &mut self.saved.history;
        history.retain(|i| now.saturating_sub(i.at) <= HISTORY_MS);
        let mut bytes = 0;
        let kept = history
            .iter()
            .rev()
            .take(HISTORY_ITEMS)
            .take_while(|i| {
                bytes += i.payload.to_string().len();
                bytes <= HISTORY_BYTES
            })
            .count();
        history.drain(..history.len() - kept);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restored_member_resumes_without_approval_and_replays_only_once() {
        let identity = new_identity("Vinuka", Role::Member).unwrap();
        let mut room = Room::open(&identity, "test-room", None).unwrap();
        let now = 1_800_000_000_000;
        let creation = room.handle(r#"{"t":"synced"}"#, now).unwrap();
        let create: Value = serde_json::from_str(&creation.send[0]).unwrap();
        let genesis = &create["id"];
        let created = json!({"t":"created", "id": genesis});
        room.handle(&created.to_string(), now).unwrap();
        let sent = room.send(r#"{"kind":"text","text":"hello"}"#, now).unwrap();
        let msg: Value = serde_json::from_str(&sent.send[0]).unwrap();
        let snapshot = room.save().unwrap();
        let mut restored = Room::open(&identity, "test-room", Some(&snapshot)).unwrap();
        restored.connected();
        let header = json!({"t":"room","genesis":genesis,"epoch":0});
        restored.handle(&header.to_string(), now).unwrap();
        let entry = json!({"t":"entry","seq":1,"kind":"msg","epoch":0,
            "id":msg["id"],"at":now,"body":msg["body"]})
        .to_string();
        assert_eq!(restored.handle(&entry, now).unwrap().added.len(), 1);
        assert!(restored.handle(&entry, now).unwrap().added.is_empty());
        let synced = restored.handle(r#"{"t":"synced"}"#, now).unwrap();
        assert!(synced.send.is_empty());
        assert_eq!(restored.view()["status"], "ready");
        assert_eq!(restored.history()[0].payload["text"], "hello");
        assert_eq!(restored.view()["sending"], 0);
    }

    #[test]
    fn expired_message_is_neither_retained_nor_displayed() {
        let identity = new_identity("Vinuka", Role::Member).unwrap();
        let mut room = Room::open(&identity, "test-room", None).unwrap();
        let now = 1_800_000_000_000;
        room.handle(r#"{"t":"synced"}"#, now).unwrap();
        let entry = json!({"t":"entry","seq":1,"kind":"msg","epoch":0,
            "id":"old","at":now-HISTORY_MS-1,"body":""});
        let result = room.handle(&entry.to_string(), now).unwrap();
        assert!(result.added.is_empty());
        assert!(room.history().is_empty());
    }
}
