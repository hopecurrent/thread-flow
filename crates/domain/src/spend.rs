// SPDX-License-Identifier: LicenseRef-Proprietary
//! What the models cost, summed from the entries: for each key, today, this
//! week from Monday, and this month, all UTC; and for each character, this
//! month. The status screen and the command-line
//! program both read it, so it is worked out once here.

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::entry::{Change, Entry, Writer};
use crate::usage::Usage;

const DAY_SECS: u64 = 86_400;

/// The spend of one key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeySpend {
    /// The provider, as the model's name begins.
    pub key: String,
    /// Since midnight, UTC.
    pub today: Usage,
    /// Since Monday's midnight, UTC.
    pub week: Usage,
    /// Since the first of the month, UTC.
    pub month: Usage,
}

/// The spend of one character this month, UTC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterSpend {
    /// The character's name.
    pub name: String,
    /// Since the first of the month, UTC.
    pub month: Usage,
}

/// What the models cost.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spend {
    /// Each key that spent anything this month, by name.
    pub keys: Vec<KeySpend>,
    /// Each character that spent anything this month, by name.
    pub characters: Vec<CharacterSpend>,
}

impl Spend {
    /// Whether no model request was recorded this month.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty() && self.characters.is_empty()
    }
}

/// The UTC day `days` after 1970-01-01 as its year, month, and day of the
/// month (Hinnant, *chrono-Compatible Low-Level Date Algorithms*,
/// `civil_from_days`).
fn civil(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

/// The UTC day `now` falls in, as days since 1970-01-01.
fn day_of(now: SystemTime) -> u64 {
    now.duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
        / DAY_SECS
}

/// The starts of `now`'s UTC day, week from Monday, and month, each as days
/// since 1970-01-01.
fn periods(now: SystemTime) -> (u64, u64, u64) {
    let today = day_of(now);
    // 1970-01-01 was a Thursday, day 3 of a week that starts on Monday. The
    // first days of 1970 fall in a week that starts before the epoch, and a
    // day count cannot go below zero: the epoch's own day starts that week.
    let week = today.saturating_sub((today + 3) % 7);
    let (_, _, day) = civil(today);
    (today, week, today - (day - 1))
}

/// What the models cost, from every request's entry.
#[must_use]
pub fn of(entries: &[Entry], now: SystemTime) -> Spend {
    let (today, week, month) = periods(now);
    let mut keys: BTreeMap<String, [Usage; 3]> = BTreeMap::new();
    let mut characters: BTreeMap<String, Usage> = BTreeMap::new();
    for entry in entries {
        let Change::Use { used, .. } = &entry.change else {
            continue;
        };
        let day = day_of(entry.at);
        if day < month {
            continue;
        }
        let key = used.model.split('/').next().unwrap_or_default().to_owned();
        let sums = keys.entry(key).or_default();
        sums[2].add(&used.usage);
        if day >= week {
            sums[1].add(&used.usage);
        }
        if day >= today {
            sums[0].add(&used.usage);
        }
        if let Writer::Character(name) = &entry.writer {
            characters.entry(name.clone()).or_default().add(&used.usage);
        }
    }
    Spend {
        keys: keys
            .into_iter()
            .map(|(key, [today, week, month])| KeySpend {
                key,
                today,
                week,
                month,
            })
            .collect(),
        characters: characters
            .into_iter()
            .map(|(name, month)| CharacterSpend { name, month })
            .collect(),
    }
}
