// SPDX-License-Identifier: LicenseRef-Proprietary
//! Characters and the cast: a character is a named resource the
//! person owns, with a model, a context, tool types and their settings,
//! capabilities, and a session. The person names the cast and assigns the
//! character; the core may suggest by capability and availability. A
//! character is not a security boundary: the core checks every action against
//! the role's rules and the person's grants. The conductor is a character's
//! name, not a field here.

use crate::doers::{self, Record, Strategy, Suggestion};
use crate::permissions::Permissions;
use crate::roles::Role;
use crate::sessions;
use std::path::{Path, PathBuf};
use thread_flow_ports::{DoerId, DoerInfo};

/// The most bytes in one capability.
pub const CAPABILITY_BYTES: usize = 200;

/// Why a character cannot be made.
#[derive(Clone, Debug, PartialEq)]
pub enum BadCharacter {
    /// The name is empty, holds a control character, or holds a path
    /// separator.
    Name(String),
    /// The model is empty.
    Model,
    /// A capability is empty, holds a control character, or is too long.
    Capability(String),
    /// The cost is not a number, or is below 0.
    Cost(f64),
}

/// A character: a named resource the person owns.
#[derive(Clone, Debug, PartialEq)]
pub struct Character {
    name: String,
    model: String,
    capabilities: Vec<String>,
    cost: f64,
    free_now: bool,
}

impl Character {
    /// A character with `capabilities`, which fits every role whose needs
    /// they all meet. It costs `cost` and is free now.
    ///
    /// # Errors
    ///
    /// [`BadCharacter`] when the name, the model, a capability, or the cost
    /// is not allowed.
    pub fn new(
        name: &str,
        model: &str,
        capabilities: Vec<String>,
        cost: f64,
    ) -> Result<Character, BadCharacter> {
        if !safe_name(name) {
            return Err(BadCharacter::Name(name.to_owned()));
        }
        if model.trim().is_empty() {
            return Err(BadCharacter::Model);
        }
        if !cost.is_finite() || cost < 0.0 {
            return Err(BadCharacter::Cost(cost));
        }
        for capability in &capabilities {
            let bad = capability.trim().is_empty()
                || capability.len() > CAPABILITY_BYTES
                || capability.chars().any(char::is_control);
            if bad {
                return Err(BadCharacter::Capability(capability.clone()));
            }
        }
        Ok(Character {
            name: name.to_owned(),
            model: model.to_owned(),
            capabilities,
            cost,
            free_now: true,
        })
    }

    /// The person's name for it.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The model it runs.
    #[must_use]
    pub fn model(&self) -> &str {
        &self.model
    }

    /// What it can do.
    #[must_use]
    pub fn capabilities(&self) -> &[String] {
        &self.capabilities
    }

    /// What it costs, a relative number: 0 is cheapest.
    #[must_use]
    pub fn cost(&self) -> f64 {
        self.cost
    }

    /// Whether it is free now.
    #[must_use]
    pub fn free_now(&self) -> bool {
        self.free_now
    }

    /// Says whether it is free now.
    pub fn set_free(&mut self, free: bool) {
        self.free_now = free;
    }

    /// The character's session, which it owns: its state, kept in the data
    /// folder.
    #[must_use]
    pub fn session(&self, data: &Path) -> Session {
        Session::new(sessions::character_file(data, self.name()))
    }

    /// Whether its capabilities meet every need of `role`.
    #[must_use]
    pub fn fits(&self, role: Role) -> bool {
        role.needs().iter().all(|need| self.has(need))
    }

    /// The roles its capabilities fit, in the undertaking's order.
    #[must_use]
    pub fn roles(&self) -> Vec<Role> {
        Role::ALL
            .into_iter()
            .filter(|role| self.fits(*role))
            .collect()
    }

    fn has(&self, need: &str) -> bool {
        self.capabilities
            .iter()
            .any(|capability| capability.eq_ignore_ascii_case(need))
    }

    /// The character as a doer source names it.
    #[must_use]
    pub fn doer(&self) -> DoerInfo {
        DoerInfo {
            who: DoerId::Character {
                name: self.name.clone(),
                model: self.model.clone(),
            },
            capabilities: self.capabilities.clone(),
            meets_every_need: false,
            free_now: self.free_now,
            cost: self.cost,
        }
    }
}

/// A tool with its state, such as a browser with a page open or a shell with
/// a working directory. The kit holds the tool types and
/// their settings; the session holds the instances and their state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolInstance {
    tool: String,
    state: String,
}

impl ToolInstance {
    /// The tool's name.
    #[must_use]
    pub fn tool(&self) -> &str {
        &self.tool
    }

    /// The state the tool is in.
    #[must_use]
    pub fn state(&self) -> &str {
        &self.state
    }
}

/// A character's session: its state across cards. The
/// character owns it. It holds the memory's file, the tool instances and
/// their state, and the permissions in force.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    memory: PathBuf,
    tools: Vec<ToolInstance>,
    permissions: Permissions,
}

impl Session {
    /// The session whose memory is `memory`, with no tool instance and no
    /// permission in force.
    #[must_use]
    pub fn new(memory: PathBuf) -> Session {
        Session {
            memory,
            tools: Vec::new(),
            permissions: Permissions::none(),
        }
    }

    /// The file that holds the session's memory.
    #[must_use]
    pub fn memory(&self) -> &Path {
        &self.memory
    }

    /// The tool instances, in the order the session set them.
    #[must_use]
    pub fn tools(&self) -> &[ToolInstance] {
        &self.tools
    }

    /// The state of `tool`, when the session holds an instance of it.
    #[must_use]
    pub fn tool(&self, tool: &str) -> Option<&str> {
        self.tools
            .iter()
            .find(|instance| instance.tool == tool)
            .map(|instance| instance.state.as_str())
    }

    /// Puts `state` on `tool`, adding the instance when the session has none.
    pub fn set_tool(&mut self, tool: &str, state: &str) {
        match self.tools.iter_mut().find(|instance| instance.tool == tool) {
            Some(instance) => instance.state = state.to_owned(),
            None => self.tools.push(ToolInstance {
                tool: tool.to_owned(),
                state: state.to_owned(),
            }),
        }
    }

    /// The permissions in force.
    #[must_use]
    pub fn permissions(&self) -> &Permissions {
        &self.permissions
    }

    /// Puts `permissions` in force.
    pub fn set_permissions(&mut self, permissions: Permissions) {
        self.permissions = permissions;
    }
}

/// Whether `name` works as a character's name and as a file's name.
fn safe_name(name: &str) -> bool {
    !name.trim().is_empty()
        && !name.chars().any(char::is_control)
        && !name.contains(['/', '\\'])
        && name != "."
        && name != ".."
}

/// Why a character cannot join the cast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotAdded {
    /// The cast already has a character with this name.
    Name(String),
}

/// The person's characters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cast {
    characters: Vec<Character>,
}

impl Cast {
    /// A cast of no characters.
    #[must_use]
    pub fn new() -> Cast {
        Cast::default()
    }

    /// A cast of `characters`.
    ///
    /// # Errors
    ///
    /// [`NotAdded`] when two characters share a name.
    pub fn with(characters: Vec<Character>) -> Result<Cast, NotAdded> {
        let mut cast = Cast::new();
        for character in characters {
            cast.add(character)?;
        }
        Ok(cast)
    }

    /// Adds one character.
    ///
    /// # Errors
    ///
    /// [`NotAdded`] when the cast already has a character with this name.
    pub fn add(&mut self, character: Character) -> Result<(), NotAdded> {
        if self.get(character.name()).is_some() {
            return Err(NotAdded::Name(character.name().to_owned()));
        }
        self.characters.push(character);
        Ok(())
    }

    /// The character with this name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Character> {
        self.characters.iter().find(|c| c.name() == name)
    }

    /// Every character, in the order added.
    #[must_use]
    pub fn all(&self) -> &[Character] {
        &self.characters
    }

    /// The characters whose capabilities fit `role`.
    #[must_use]
    pub fn fitting(&self, role: Role) -> Vec<&Character> {
        self.characters.iter().filter(|c| c.fits(role)).collect()
    }

    /// Suggests a character for `role` on a card with `needs`: filter by the
    /// role's needs and the card's, score the rest, bind by `strategy`. The
    /// person takes the suggestion, names another, or leaves the card with no
    /// character.
    #[must_use]
    pub fn suggest(
        &self,
        role: Role,
        needs: &[String],
        record: &Record,
        strategy: Strategy,
    ) -> Suggestion {
        let mut all: Vec<String> = role.needs().iter().map(|need| (*need).to_owned()).collect();
        all.extend(needs.iter().cloned());
        let doers: Vec<DoerInfo> = self.characters.iter().map(Character::doer).collect();
        doers::choose(&all, &doers, record, strategy)
    }

    /// Assigns `character` to `role` for `card`, when the character fits the
    /// role.
    ///
    /// # Errors
    ///
    /// [`NotAssigned`] when the cast has no such character, or its
    /// capabilities miss a need of the role.
    pub fn assign(
        &self,
        card: u64,
        role: Role,
        character: &str,
    ) -> Result<Assignment, NotAssigned> {
        let who = self
            .get(character)
            .ok_or_else(|| NotAssigned::NoSuchCharacter(character.to_owned()))?;
        if !who.fits(role) {
            return Err(NotAssigned::DoesNotFit {
                role,
                character: character.to_owned(),
            });
        }
        Ok(Assignment {
            card,
            role,
            character: character.to_owned(),
        })
    }
}

/// Why a character cannot be assigned to a role.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotAssigned {
    /// The cast has no such character.
    NoSuchCharacter(String),
    /// The character's capabilities miss a need of the role.
    DoesNotFit {
        /// The role.
        role: Role,
        /// The character.
        character: String,
    },
}

/// The person's naming of the character that fills a role for a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assignment {
    /// The card.
    pub card: u64,
    /// The role.
    pub role: Role,
    /// The character's name.
    pub character: String,
}

/// What a run joins: the character's session, the card's log, and the role's
/// instructions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joined {
    /// The character's session: its state across cards.
    pub session: Session,
    /// The card's log file: the card's own entries.
    pub log: PathBuf,
    /// The role's instructions: its work and rules, in order.
    pub instructions: Vec<String>,
}

/// Joins a character's session, a card's log, and a role's instructions into
/// one run.
#[must_use]
pub fn join(data: &Path, character: &Character, card: u64, role: Role) -> Joined {
    let mut instructions = vec![role.work().to_owned()];
    instructions.extend(role.rules().iter().map(|rule| (*rule).to_owned()));
    Joined {
        session: character.session(data),
        log: sessions::file(data, card),
        instructions,
    }
}
