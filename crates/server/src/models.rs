// SPDX-License-Identifier: LicenseRef-Proprietary
//! The model table as the program keeps it: the store holds it, and the rule
//! of thumb fills it the first time. The environment offers the one model the
//! settings name, and the table answers each job with its model.
use thread_flow_ports::Store;
use thread_flow_ports::host::Model;
use thread_flow_service::model_table::{ModelTable, Offered};

use crate::doers::{CODE, PRICE};

/// The name the store keeps the model table under.
pub const SETTING: &str = thread_flow_service::model_table::SETTING;

/// The model the settings offer, with its price and its code mark. No model
/// named leaves nothing to offer, and then the table holds no row.
///
/// # Errors
///
/// A line for a price that is not a number of 0 or more.
pub fn offered(
    model: Option<&Model>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<Offered>, String> {
    let Some(model) = model else {
        return Ok(Vec::new());
    };
    let price = match env(PRICE).filter(|text| !text.is_empty()) {
        Some(text) => text
            .parse::<f64>()
            .map_err(|_| format!("{PRICE} {text:?} is not a number"))?,
        None => 0.0,
    };
    Ok(vec![Offered {
        model: model.clone(),
        input: price,
        output: price,
        hosted: true,
        code: env(CODE).is_some_and(|text| text == "1"),
    }])
}

/// The table the store keeps, filled by the rule of thumb when the store
/// holds none, and kept when it fills one.
///
/// # Errors
///
/// Words for a store that cannot read or keep the table, or for a table the
/// store holds that is not one.
pub fn load(
    store: &mut dyn Store,
    offered: &[Offered],
    catalog: Option<&thread_flow_inference::Catalog>,
) -> Result<ModelTable, String> {
    let table = unpriced(store, offered)?;
    let table = match catalog {
        Some(catalog) => priced(&table, catalog)?,
        None => table,
    };
    keep(store, &table)?;
    Ok(table)
}

/// The table the store keeps, or the rule of thumb's first fill when it
/// holds none, before any price is read into it.
///
/// # Errors
///
/// Words for a store that cannot read the table, or for a table the store
/// holds that is not one.
pub fn unpriced(store: &dyn Store, offered: &[Offered]) -> Result<ModelTable, String> {
    let kept = store
        .setting(SETTING)
        .map_err(|err| format!("the model table: {err}"))?;
    Ok(match kept {
        None => ModelTable::first_fill(offered),
        Some(body) => {
            let text =
                String::from_utf8(body).map_err(|err| format!("the stored model table: {err}"))?;
            let table = ModelTable::from_json(&text)?;
            if table.is_empty() && !offered.is_empty() {
                ModelTable::first_fill(offered)
            } else {
                table
            }
        }
    })
}

/// The provider whose models the price catalog prices.
pub const PRICED_BY_CATALOG: &str = "openrouter";

/// Whether any row of `table` takes its price from the catalog, so the
/// program needs one: a table of models on the device or another host
/// reads none, and starts with no network (`C-offline`).
#[must_use]
pub fn needs_catalog(table: &ModelTable) -> bool {
    table
        .rows()
        .iter()
        .any(|row| row.model.provider == PRICED_BY_CATALOG)
}

/// Keeps `table` under [`SETTING`].
///
/// # Errors
///
/// Words for a store that cannot keep it, or a table the JSON writer
/// refuses.
fn keep(store: &mut dyn Store, table: &ModelTable) -> Result<(), String> {
    let text = table.to_json()?;
    store
        .keep_setting(SETTING, text.as_bytes())
        .map_err(|err| format!("the model table: {err}"))
}

/// The name the store keeps the price catalog under.
pub const CATALOG: &str = "model-catalog";

/// How many seconds a cached catalog may be old before the program reads a
/// new one: seven days.
pub const CATALOG_AGE: u64 = 7 * 24 * 60 * 60;

/// The catalog the store keeps, when it holds one.
///
/// # Errors
///
/// Words for a store that cannot read it, or text that is not a catalog.
pub fn kept_catalog(store: &dyn Store) -> Result<Option<thread_flow_inference::Catalog>, String> {
    let Some(body) = store
        .setting(CATALOG)
        .map_err(|err| format!("the price catalog: {err}"))?
    else {
        return Ok(None);
    };
    let text = String::from_utf8(body).map_err(|err| format!("the price catalog: {err}"))?;
    thread_flow_inference::Catalog::from_json(&text).map(Some)
}

/// Keeps `catalog` under [`CATALOG`].
///
/// # Errors
///
/// Words for a store that cannot keep it, or a catalog the JSON writer
/// refuses.
pub fn keep_catalog(
    store: &mut dyn Store,
    catalog: &thread_flow_inference::Catalog,
) -> Result<(), String> {
    let text = catalog.to_json()?;
    store
        .keep_setting(CATALOG, text.as_bytes())
        .map_err(|err| format!("the price catalog: {err}"))
}

/// Whether `catalog` is older than [`CATALOG_AGE`], read `now` seconds after
/// 1970. A catalog with no readable time is stale.
#[must_use]
pub fn stale(catalog: &thread_flow_inference::Catalog, now: u64) -> bool {
    let Ok(read) = catalog.fetched.parse::<u64>() else {
        return true;
    };
    now.saturating_sub(read) >= CATALOG_AGE
}

/// The table with each row's price read from `catalog`, where the catalog
/// states the row's model. The source and the time it was read go on the row,
/// so the person reads where a price came from.
///
/// # Errors
///
/// Words for a table the rows cannot make, which a catalog's own prices never
/// change.
pub fn priced(
    table: &ModelTable,
    catalog: &thread_flow_inference::Catalog,
) -> Result<ModelTable, String> {
    let mut entries = Vec::with_capacity(table.rows().len());
    for row in table.rows() {
        let mut row = row.clone();
        if row.model.provider == PRICED_BY_CATALOG
            && let Some(price) = catalog.price(&row.model.model)
        {
            row.input = price.input;
            row.output = price.output;
            row.price_source = Some(catalog.source.clone());
            row.price_fetched = Some(catalog.fetched.clone());
        }
        entries.push(row);
    }
    ModelTable::new(entries).map_err(|why| format!("the priced table: {why:?}"))
}

/// Reads the catalog from `source`, tells `tracer`, and answers with what it
/// says. A read that fails leaves no catalog: the last one the store kept
/// stays where it is.
#[must_use]
pub fn read(
    client: &reqwest::Client,
    runtime: tokio::runtime::Handle,
    tracer: &crate::trace::Tracer,
    fetched: &str,
    source: &str,
) -> Option<thread_flow_inference::Catalog> {
    let at = std::time::Instant::now();
    let Ok(uri) = source.parse::<reqwest::Url>() else {
        return None;
    };
    let answer = runtime.block_on(async {
        let answer = client
            .get(uri.clone())
            .header("user-agent", "thread-flow")
            .send()
            .await
            .ok()?;
        let status = answer.status().as_u16();
        let body = answer.text().await.ok()?;
        Some((status, body))
    });
    let Some((status, body)) = answer else {
        tracer.sent(
            "",
            &crate::inner::network::sent(
                "GET",
                Some(&uri),
                None,
                Some(String::from("no answer")),
                at,
            ),
        );
        return None;
    };
    tracer.sent(
        "",
        &crate::inner::network::sent("GET", Some(&uri), Some(status), None, at),
    );
    match thread_flow_inference::Catalog::from_openrouter(&body, fetched) {
        Ok(catalog) => Some(catalog),
        Err(why) => {
            crate::run::note(
                crate::log::Level::Warn,
                &format!("the price catalog was not read: {why}"),
            );
            None
        }
    }
}

/// Why `model` cannot run, or none when it can: thread-flow ships no profile
/// by its provider's name, or the profile needs a key and the environment
/// holds none of the variables it names. `profiles` are the ones thread-flow
/// ships, and `env` the person's environment.
#[must_use]
pub fn unready(
    model: &Model,
    profiles: &[thread_flow_inference::Profile],
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let Some(profile) = profiles.iter().find(|one| one.name == model.provider) else {
        let names: Vec<&str> = profiles.iter().map(|one| one.name.as_str()).collect();
        return Some(format!(
            "thread-flow ships no profile named {}; it ships {}",
            model.provider,
            names.join(", ")
        ));
    };
    let keyed = thread_flow_inference::profiles::keys(std::slice::from_ref(profile), env);
    if profile.key_env.is_empty() || keyed.contains_key(&profile.name) {
        None
    } else {
        Some(format!(
            "no key for {}: set {}",
            profile.name,
            profile.key_env.join(" or ")
        ))
    }
}
