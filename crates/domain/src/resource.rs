// SPDX-License-Identifier: LicenseRef-Proprietary
//! A resource: one provider profile or character the person owns or may use
//! (`specs/06-resources.md`, section 2.1). The store keeps the body opaque;
//! the core validates the JSON for its kind.

use std::error::Error;
use std::fmt;
use std::time::SystemTime;

/// The largest body a resource may hold, in bytes of UTF-8 JSON.
pub const BODY_BYTES: usize = 16_384;

/// The largest id, in bytes.
pub const ID_BYTES: usize = 64;

/// The largest name, in bytes of UTF-8.
pub const NAME_BYTES: usize = 100;

/// What a resource is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A model endpoint the person may use.
    Provider,
    /// One character the person owns.
    Character,
    /// One mailbox the person connected.
    Mailbox,
    /// A working folder, repository, or document set.
    Folder,
    /// An indexed, rebuildable view over one or more folders.
    Knowledge,
    /// One weave running: an address and the name of its token's variable
    /// (`specs/11-weaves.md`, `WEAVE-kind`).
    Weave,
}

impl Kind {
    /// The word the store keeps.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Kind::Provider => "provider",
            Kind::Character => "character",
            Kind::Mailbox => "mailbox",
            Kind::Folder => "folder",
            Kind::Knowledge => "knowledge",
            Kind::Weave => "weave",
        }
    }

    /// The kind a stored word names.
    ///
    /// # Errors
    ///
    /// [`BadResource::Kind`] when the word names no kind.
    pub fn named(word: &str) -> Result<Kind, BadResource> {
        match word {
            "provider" => Ok(Kind::Provider),
            "character" => Ok(Kind::Character),
            "mailbox" => Ok(Kind::Mailbox),
            "folder" => Ok(Kind::Folder),
            "knowledge" => Ok(Kind::Knowledge),
            "weave" => Ok(Kind::Weave),
            _ => Err(BadResource::Kind(word.to_owned())),
        }
    }
}

/// Where a resource comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// A template the program ships.
    Builtin,
    /// A record the person made or cloned.
    User,
}

impl Source {
    /// The word the store keeps.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Source::Builtin => "builtin",
            Source::User => "user",
        }
    }

    /// The source a stored word names.
    ///
    /// # Errors
    ///
    /// [`BadResource::Source`] when the word names no source.
    pub fn named(word: &str) -> Result<Source, BadResource> {
        match word {
            "builtin" => Ok(Source::Builtin),
            "user" => Ok(Source::User),
            _ => Err(BadResource::Source(word.to_owned())),
        }
    }
}

/// A resource the store keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resource {
    /// What it is.
    pub kind: Kind,
    /// Its stable id.
    pub id: String,
    /// The name a person reads.
    pub name: String,
    /// Where it came from.
    pub source: Source,
    /// Its JSON body, opaque to the store.
    pub body: Vec<u8>,
    /// When it was first written.
    pub created_at: SystemTime,
    /// When it was last written.
    pub updated_at: SystemTime,
}

/// Why a resource was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadResource {
    /// The kind word is not one the store knows.
    Kind(String),
    /// The id is empty, too long, or not a lowercase slug.
    Id(String),
    /// The name is empty, too long, or holds a control character.
    Name(String),
    /// The source word is not one the store knows.
    Source(String),
    /// The body is empty or over the largest size.
    Body(usize),
    /// A time is before 1970.
    Time,
}

impl fmt::Display for BadResource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BadResource::Kind(word) => write!(
                f,
                "the kind {word:?} is not provider, character, mailbox, folder, knowledge, or weave"
            ),
            BadResource::Id(id) => write!(
                f,
                "the id {id:?} is not 1 to {ID_BYTES} lowercase letters, digits, and -, beginning with a letter and not ending with -"
            ),
            BadResource::Name(name) => {
                write!(
                    f,
                    "the name {name:?} is empty, over {NAME_BYTES} bytes, or holds a control character"
                )
            }
            BadResource::Source(word) => write!(f, "the source {word:?} is not builtin or user"),
            BadResource::Body(bytes) => {
                write!(
                    f,
                    "the body is {bytes} bytes, and it must be 1 to {BODY_BYTES}"
                )
            }
            BadResource::Time => write!(f, "a time is before 1970"),
        }
    }
}

impl Error for BadResource {}

impl From<BadResource> for std::io::Error {
    fn from(err: BadResource) -> std::io::Error {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, err.to_string())
    }
}

impl Resource {
    /// A new resource written at `now`.
    ///
    /// # Errors
    ///
    /// [`BadResource`] when the id, name, or body is not allowed.
    pub fn new(
        kind: Kind,
        id: &str,
        name: &str,
        source: Source,
        body: Vec<u8>,
        now: SystemTime,
    ) -> Result<Resource, BadResource> {
        let resource = Resource {
            kind,
            id: id.to_owned(),
            name: name.to_owned(),
            source,
            body,
            created_at: now,
            updated_at: now,
        };
        resource.check()?;
        Ok(resource)
    }

    /// A resource as the store read it, with its two times.
    ///
    /// # Errors
    ///
    /// [`BadResource`] when a part is not allowed.
    pub fn restore(
        kind: Kind,
        id: &str,
        name: &str,
        source: Source,
        body: Vec<u8>,
        created_at: SystemTime,
        updated_at: SystemTime,
    ) -> Result<Resource, BadResource> {
        let mut resource = Resource::new(kind, id, name, source, body, created_at)?;
        resource.updated_at = updated_at;
        resource.check()?;
        Ok(resource)
    }

    /// Puts `name` and `body` in place of what the resource held, and says
    /// it was written at `now`. The kind, id, source, and creation time stay.
    ///
    /// # Errors
    ///
    /// [`BadResource`] when the name or body is not allowed.
    pub fn update(
        &mut self,
        name: &str,
        body: Vec<u8>,
        now: SystemTime,
    ) -> Result<(), BadResource> {
        let candidate = Resource {
            name: name.to_owned(),
            body,
            updated_at: now,
            ..self.clone()
        };
        candidate.check()?;
        self.name = candidate.name;
        self.body = candidate.body;
        self.updated_at = now;
        Ok(())
    }

    /// Whether every part is one the store allows.
    ///
    /// # Errors
    ///
    /// [`BadResource`] for the first part that is not.
    pub fn check(&self) -> Result<(), BadResource> {
        if !slug(&self.id) {
            return Err(BadResource::Id(self.id.clone()));
        }
        if self.name.trim().is_empty()
            || self.name.len() > NAME_BYTES
            || self.name.chars().any(char::is_control)
        {
            return Err(BadResource::Name(self.name.clone()));
        }
        if self.body.is_empty() || self.body.len() > BODY_BYTES {
            return Err(BadResource::Body(self.body.len()));
        }
        if self
            .created_at
            .duration_since(SystemTime::UNIX_EPOCH)
            .is_err()
            || self
                .updated_at
                .duration_since(SystemTime::UNIX_EPOCH)
                .is_err()
        {
            return Err(BadResource::Time);
        }
        Ok(())
    }
}

/// Whether `id` is a resource id.
///
/// # Errors
///
/// [`BadResource::Id`] when it is not.
pub fn check_id(id: &str) -> Result<(), BadResource> {
    if slug(id) {
        Ok(())
    } else {
        Err(BadResource::Id(id.to_owned()))
    }
}

/// Whether `name` is a resource name.
///
/// # Errors
///
/// [`BadResource::Name`] when it is not.
pub fn check_name(name: &str) -> Result<(), BadResource> {
    if name.trim().is_empty() || name.len() > NAME_BYTES || name.chars().any(char::is_control) {
        Err(BadResource::Name(name.to_owned()))
    } else {
        Ok(())
    }
}

/// Whether `body` is a resource body.
///
/// # Errors
///
/// [`BadResource::Body`] when it is empty or over the largest size.
pub fn check_body(body: &[u8]) -> Result<(), BadResource> {
    if body.is_empty() || body.len() > BODY_BYTES {
        Err(BadResource::Body(body.len()))
    } else {
        Ok(())
    }
}

/// The resource id made from a name a person reads: its ASCII letters and
/// digits in lowercase, each other run of characters one `-`, beginning at
/// the first letter, at most [`ID_BYTES`], and not ending with `-`. A name
/// with no ASCII letter makes the empty id, which [`check_id`] refuses.
#[must_use]
pub fn id_from_name(name: &str) -> String {
    let mut id = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if !id.is_empty() || c.is_ascii_alphabetic() {
                id.push(c.to_ascii_lowercase());
            }
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
        if id.len() >= ID_BYTES {
            break;
        }
    }
    id.truncate(ID_BYTES);
    id.trim_end_matches('-').to_owned()
}

/// Whether `id` is a lowercase slug.
fn slug(id: &str) -> bool {
    let bytes = id.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= ID_BYTES
        && bytes[0].is_ascii_lowercase()
        && bytes[bytes.len() - 1] != b'-'
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}
