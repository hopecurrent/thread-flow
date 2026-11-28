// SPDX-License-Identifier: LicenseRef-Proprietary
//! The two doer sources there are now: the person, and
//! the person's characters, one for each model the person allows.

use thread_flow_ports::{DoerId, DoerInfo, DoerSource, Slots};

/// What every character can do, whatever its model.
pub const CHARACTER_CAPABILITIES: [&str; 3] =
    ["write text", "read and change files", "run local scripts"];

/// What a model the person allows for code can do besides.
pub const CODE_CAPABILITY: &str = "write code";

/// The person as a doer: meets every need, costs their time, and is free
/// unless the person says otherwise.
#[derive(Clone, Debug)]
pub struct PersonDoers {
    free: bool,
    cost: f64,
}

impl PersonDoers {
    /// The person, free now.
    #[must_use]
    pub fn new() -> PersonDoers {
        PersonDoers {
            free: true,
            cost: f64::INFINITY,
        }
    }

    /// Says whether the person is free now.
    pub fn set_free(&mut self, free: bool) {
        self.free = free;
    }

    /// Sets what the person's time costs. It is not a model's price, so the
    /// default is higher than any price, and the person stays pickable.
    pub fn set_cost(&mut self, cost: f64) {
        self.cost = cost;
    }
}

impl Default for PersonDoers {
    fn default() -> PersonDoers {
        PersonDoers::new()
    }
}

impl DoerSource for PersonDoers {
    fn doers(&self, _slots: &Slots) -> Vec<DoerInfo> {
        vec![DoerInfo {
            who: DoerId::Person,
            capabilities: Vec::new(),
            meets_every_need: true,
            free_now: self.free,
            cost: self.cost,
        }]
    }
}

/// Why a model's entry is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadModel {
    /// The price is not a number, or is below 0.
    Price,
    /// The name or the model is empty.
    Empty,
}

/// One character the person allows, as the composition root lists it: its
/// name, its model, and whether the settings allow it for code.
#[derive(Clone, Debug, PartialEq)]
pub struct CharacterModel {
    name: String,
    model: String,
    code: bool,
    price: f64,
}

impl CharacterModel {
    /// A model the person allows. `price` is the model's price per million
    /// output tokens, and `code` says whether the settings allow it for
    /// code.
    ///
    /// # Errors
    ///
    /// [`BadModel`] when `name` or `model` is empty, or `price` is below 0
    /// or not a number.
    pub fn new(
        name: &str,
        model: &str,
        code: bool,
        price: f64,
    ) -> Result<CharacterModel, BadModel> {
        if name.is_empty() || model.is_empty() {
            return Err(BadModel::Empty);
        }
        if !price.is_finite() || price < 0.0 {
            return Err(BadModel::Price);
        }
        Ok(CharacterModel {
            name: name.to_owned(),
            model: model.to_owned(),
            code,
            price,
        })
    }
}

/// The person's characters: one doer for each model the person allows, free
/// when a run slot is.
#[derive(Clone, Debug, Default)]
pub struct CharacterDoers {
    models: Vec<CharacterModel>,
}

impl CharacterDoers {
    /// The characters of `models`.
    #[must_use]
    pub fn new(models: Vec<CharacterModel>) -> CharacterDoers {
        CharacterDoers { models }
    }
}

impl DoerSource for CharacterDoers {
    fn doers(&self, slots: &Slots) -> Vec<DoerInfo> {
        self.models
            .iter()
            .map(|m| {
                let mut capabilities: Vec<String> = CHARACTER_CAPABILITIES
                    .iter()
                    .map(|c| (*c).to_owned())
                    .collect();
                if m.code {
                    capabilities.push(CODE_CAPABILITY.to_owned());
                }
                DoerInfo {
                    who: DoerId::Character {
                        name: m.name.clone(),
                        model: m.model.clone(),
                    },
                    capabilities,
                    meets_every_need: false,
                    free_now: slots.has_room(),
                    cost: m.price,
                }
            })
            .collect()
    }
}
