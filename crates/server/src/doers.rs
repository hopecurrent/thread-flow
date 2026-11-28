// SPDX-License-Identifier: LicenseRef-Proprietary
//! The doer sources the program gives the core: the person, and the person's
//! characters.
//!
//! The model's price is not asked of rig's catalog yet: it comes from the
//! settings, `THREAD_FLOW_MODEL_PRICE`, the price per million output tokens,
//! and the practice model costs 0. A model with no price given counts as 0.
//! The settings mark a model as allowed for code with
//! `THREAD_FLOW_CODE_MODEL=1`.

use thread_flow_ports::{DoerSource, Slots};
use thread_flow_service::doer_sources::{CharacterDoers, CharacterModel, PersonDoers};
use thread_flow_service::model_table::{Entry, Offered};

/// The environment variable that holds the model's price, read by
/// [`crate::models::offered`].
pub const PRICE: &str = "THREAD_FLOW_MODEL_PRICE";

/// The environment variable that marks the model as allowed for code, read
/// by [`crate::models::offered`].
pub const CODE: &str = "THREAD_FLOW_CODE_MODEL";

/// The model's name as the settings give it.
#[must_use]
pub fn model_name(model: &thread_flow_ports::host::Model) -> String {
    format!("{}/{}", model.provider, model.model)
}

/// The two sources: the person, and the character of the model the person
/// allows. The table's `run` row says which model does a card's work, and the
/// settings say whether the person allows that model for code; a model the
/// settings do not offer holds no approval. The character carries both, so
/// the table says nothing about code.
///
/// # Errors
///
/// A line for the person when the character's name is empty.
pub fn sources(
    run: Option<&Entry>,
    offered: &[Offered],
    character: &str,
) -> Result<Vec<Box<dyn DoerSource + Send>>, String> {
    let mut models = Vec::new();
    let chosen = match run {
        Some(row) => Some((&row.model, row.output, approved(offered, row))),
        None => offered
            .first()
            .map(|one| (&one.model, one.output, one.code)),
    };
    if let Some((model, price, code)) = chosen {
        let entry =
            CharacterModel::new(character, &model_name(model), code, price).map_err(|why| {
                format!("the model's price or the character's name is wrong: {why:?}")
            })?;
        models.push(entry);
    }
    Ok(vec![
        Box::new(PersonDoers::new()),
        Box::new(CharacterDoers::new(models)),
    ])
}

/// Whether the person allows `row`'s model for code: a model the settings do
/// not offer holds no approval.
fn approved(offered: &[Offered], row: &Entry) -> bool {
    offered
        .iter()
        .find(|one| one.model == row.model)
        .is_some_and(|one| one.code)
}

/// The person's cast, read from the shared registry.
pub struct RegistryDoers {
    registry: std::sync::Arc<std::sync::Mutex<thread_flow_service::resources::Registry>>,
}

impl RegistryDoers {
    /// A source over `registry`.
    #[must_use]
    pub fn new(
        registry: std::sync::Arc<std::sync::Mutex<thread_flow_service::resources::Registry>>,
    ) -> RegistryDoers {
        RegistryDoers { registry }
    }
}

impl DoerSource for RegistryDoers {
    fn doers(&self, slots: &Slots) -> Vec<thread_flow_ports::DoerInfo> {
        self.registry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .doers(*slots)
    }
}

/// The sources the running program gives the core: the person and the cast.
#[must_use]
pub fn sources_of(
    registry: std::sync::Arc<std::sync::Mutex<thread_flow_service::resources::Registry>>,
) -> Vec<Box<dyn DoerSource + Send>> {
    vec![
        Box::new(PersonDoers::new()),
        Box::new(RegistryDoers::new(registry)),
    ]
}
