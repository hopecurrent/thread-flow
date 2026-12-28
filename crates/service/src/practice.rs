// SPDX-License-Identifier: LicenseRef-Proprietary
//! A practice: importing one into a workspace, cloning it, and expanding a
//! routine into cards (`specs/09-practice.md`).

use std::time::SystemTime;

use thread_flow_domain::entry::Change;
use thread_flow_domain::graph::Edge;
use thread_flow_domain::practice::{
    BadPractice, CardShape, Practice, RequiredKind, RequiredResource, expand,
};
use thread_flow_domain::resource::Source;
use thread_flow_domain::task::Needs;
use thread_flow_ports::Store;

use crate::cards;
use crate::resources::Registry;

/// The shipped practice, read from its data file.
pub const FORGE: &str = include_str!("../../../templates/practices/forge.toml");

/// The shipped `forge` practice, as data. It is builtin, version 1, and
/// read-only until a person clones it.
///
/// # Errors
///
/// Words for the data file that does not read, or for a practice that does not
/// fit.
pub fn forge() -> Result<Practice, String> {
    let practice: Practice =
        toml::from_str(FORGE).map_err(|err| format!("the forge practice: {err}"))?;
    practice.check().map_err(|err| err.to_string())?;
    Ok(practice)
}

/// Imports `practice` into `workspace`, after checking that every resource it
/// requires is there. A practice carries definitions only.
///
/// # Errors
///
/// Words for the first required resource that is missing, for a practice that
/// does not fit, or for a store that refuses the write.
pub fn import(
    store: &mut dyn Store,
    registry: &Registry,
    practice: &Practice,
    workspace: &str,
    now: SystemTime,
) -> Result<Practice, String> {
    let mut imported = practice.clone();
    imported.workspace = workspace.to_owned();
    for required in &imported.resources {
        if !present(registry, *required) {
            return Err(BadPractice::MissingResource(required.words().to_owned()).to_string());
        }
    }
    for required in &imported.templates {
        let found = registry.template(&required.id);
        if found.is_none_or(|template| template.version != required.version) {
            return Err(BadPractice::MissingTemplate(required.id.clone()).to_string());
        }
    }
    let imported = Practice::new(imported, now).map_err(|err| err.to_string())?;
    store
        .keep_practice(&imported)
        .map_err(|err| format!("the practice: {err}"))?;
    Ok(imported)
}

/// Clones `practice` into `workspace` as a user-owned practice. The clone keeps
/// the practice's version and gets its own id and name.
///
/// # Errors
///
/// Words for a practice that does not fit, or for a store that refuses the
/// write.
pub fn clone(
    store: &mut dyn Store,
    practice: &Practice,
    id: &str,
    name: &str,
    workspace: &str,
    now: SystemTime,
) -> Result<Practice, String> {
    let mut copy = practice.clone();
    copy.id = id.to_owned();
    copy.name = name.to_owned();
    copy.workspace = workspace.to_owned();
    copy.source = Source::User;
    let copy = Practice::new(copy, now).map_err(|err| err.to_string())?;
    store
        .keep_practice(&copy)
        .map_err(|err| format!("the practice: {err}"))?;
    Ok(copy)
}

/// Renames a user-owned practice. A builtin practice is read-only.
///
/// # Errors
///
/// Words for a builtin practice, for a name that does not fit, or for a store
/// that refuses the write.
pub fn update(
    store: &mut dyn Store,
    practice: &mut Practice,
    name: &str,
    now: SystemTime,
) -> Result<(), String> {
    practice.update(name, now).map_err(|err| err.to_string())?;
    store
        .keep_practice(practice)
        .map_err(|err| format!("the practice: {err}"))
}

/// Removes a practice's definitions. The cards already made under it stay.
///
/// # Errors
///
/// Words for a store that refuses the write.
pub fn remove(store: &mut dyn Store, workspace: &str, id: &str) -> Result<(), String> {
    store
        .remove_practice(workspace, id)
        .map_err(|err| format!("the practice: {err}"))
}

/// Expands one routine and writes one card per step, with the routine's links.
/// Every card records the practice and routine version that made it.
///
/// # Errors
///
/// Words for a practice or routine that does not fit, for a card the ledger
/// refuses, or for a store that refuses the write.
pub fn use_routine(
    store: &mut dyn Store,
    practice: &Practice,
    routine: &str,
    now: SystemTime,
) -> Result<Vec<u64>, String> {
    let shapes = expand(practice, routine).map_err(|err| err.to_string())?;
    let mut board = cards::load(store).map_err(|err| err.text)?;
    let mut made = Vec::with_capacity(shapes.len());
    for shape in &shapes {
        let id = thread_flow_domain::graph::TaskId::numbered(board.graph.ids().len() as u64);
        let add = Change::Add {
            terms: shape.terms.clone(),
            done_when: shape.done_when,
            doer: shape.doer.clone(),
        };
        cards::write(
            store,
            &mut board.graph,
            thread_flow_domain::entry::Writer::Person,
            now,
            add,
        )
        .map_err(|err| err.text)?;
        if !shape.evidence.is_empty() {
            let brief = format!("Cite: {}", shape.evidence.join(", "));
            let change = Change::Brief { task: id, brief };
            cards::write(
                store,
                &mut board.graph,
                thread_flow_domain::entry::Writer::Person,
                now,
                change,
            )
            .map_err(|err| err.text)?;
        }
        if !shape.needs.is_empty() {
            let needs = Needs::new(shape.needs.clone()).map_err(|err| err.0)?;
            let change = Change::Needs { task: id, needs };
            cards::write(
                store,
                &mut board.graph,
                thread_flow_domain::entry::Writer::Person,
                now,
                change,
            )
            .map_err(|err| err.text)?;
        }
        if let Some(waits) = shape.waits {
            let Some(&to) = made.get(waits) else {
                return Err(format!(
                    "the step {:?} waits on a card that was not made",
                    shape.step
                ));
            };
            let link = Change::Link {
                from: id,
                kind: Edge::WaitsOn,
                to: thread_flow_domain::graph::TaskId::numbered(to),
            };
            cards::write(
                store,
                &mut board.graph,
                thread_flow_domain::entry::Writer::Person,
                now,
                link,
            )
            .map_err(|err| err.text)?;
        }
        if let Some(part_of) = shape.part_of {
            let Some(&to) = made.get(part_of) else {
                return Err(format!(
                    "the step {:?} is part of a card that was not made",
                    shape.step
                ));
            };
            let link = Change::Link {
                from: id,
                kind: Edge::PartOf,
                to: thread_flow_domain::graph::TaskId::numbered(to),
            };
            cards::write(
                store,
                &mut board.graph,
                thread_flow_domain::entry::Writer::Person,
                now,
                link,
            )
            .map_err(|err| err.text)?;
        }
        let change = Change::Practice {
            task: id,
            practice: shape.practice.clone(),
        };
        cards::write(
            store,
            &mut board.graph,
            thread_flow_domain::entry::Writer::Person,
            now,
            change,
        )
        .map_err(|err| err.text)?;
        made.push(id.number());
    }
    Ok(made)
}

/// Whether `registry` holds the required resource.
///
/// A folder is not a resource the app holds any more (0034), so a practice that
/// asks for one is not refused here.
fn present(registry: &Registry, required: RequiredResource) -> bool {
    match required.kind {
        RequiredKind::Mailbox => registry.mailboxes().iter().any(|mailbox| mailbox.enabled),
        RequiredKind::Budget => false,
        RequiredKind::Folder => true,
    }
}

/// One card's shape, re-exported for a caller that expands without writing.
pub use thread_flow_domain::practice::expand as expand_routine;
/// The shape a routine's step makes.
pub type Shape = CardShape;
