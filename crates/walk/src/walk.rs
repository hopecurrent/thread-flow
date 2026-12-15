// SPDX-License-Identifier: LicenseRef-Proprietary
//! One run of the command: the record in, the record out (`WALK-order`). It
//! has the model read what the person typed, checks every value the model
//! gave, and writes what the person is asked next, or says the facts are
//! complete or the person stopped.

use crate::ask::{self, Miss, Reprompt};
use crate::call::Cost;
use crate::find::{self, Bounds, Found, Place, Places};
use crate::form::{self, Fact, Form};
use crate::job::Job;
use crate::read::{self, Heard, Seen, Slot};
use crate::settings::Settings;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;
use thread_flow_inference::Providers;

/// What a run needs beside the record.
pub struct Walk<'a> {
    /// The settings: the model, its price, and the caps.
    pub settings: &'a Settings,
    /// The way to the model.
    pub providers: &'a dyn Providers,
    /// The variable that holds the key when no key is set, so the command
    /// can name it; none when a key is set.
    pub no_key: Option<&'a str>,
    /// Where code may look for the paths an answer could mean.
    pub places: &'a Places,
    /// The jobs a record that names no facts may be walked through.
    pub jobs: &'a [Job],
}

/// What the words read in this run did.
#[derive(Debug, Default)]
struct Did {
    /// Whether there were words to read.
    heard: bool,
    /// The facts that hold a new value.
    changed: Vec<String>,
    /// The facts the words spoke of that hold no value now.
    unsettled: Vec<String>,
    /// Whether the walk moved with no new value: a job chosen, a fact let
    /// go to be given again, or one left out.
    moved: bool,
    /// Whether the thing asked for was not given.
    missed: bool,
    /// The person wants to stop.
    stop: bool,
    /// The person said a plain yes.
    yes: bool,
    /// Why a value was not taken, by code.
    refused: Option<String>,
    /// The model's sentence.
    say: Option<String>,
}

/// What a value the model gave turned out to be.
enum Given {
    /// A value with the fact's form.
    Value(Value),
    /// A place to look.
    At(Place),
    /// Neither, and why.
    Refused(String),
}

/// What the person sees next.
enum Next {
    /// A question, and the sentence beside it.
    Ask(String, Option<String>),
    /// Nothing: every fact is there.
    Complete,
    /// Nothing: the walk ended before that, and why.
    Stopped(String),
}

/// One run, as it goes.
struct Run<'a> {
    walk: &'a Walk<'a>,
    offered: Vec<Place>,
    cost: Cost,
    /// The calls the record had cost before this run.
    before: u64,
    /// The working fields this run does not read, the job, and its facts as
    /// the record holds them.
    working: Map<String, Value>,
    facts: Vec<Fact>,
    confirm: Option<String>,
    have: Map<String, Value>,
    /// The fact last asked for.
    asked: Option<String>,
    /// Whether the person was last asked for a yes.
    confirming: bool,
    /// How often in a row the thing asked for was not given.
    misses: u64,
    /// The place the person said each fact is, by its name.
    looked: Map<String, Value>,
    /// What code found there in this run.
    found: BTreeMap<String, (Place, Found)>,
    /// The facts the person left out.
    skipped: Vec<String>,
    did: Did,
}

impl Walk<'_> {
    /// Runs once over `record`, and answers the record to print.
    ///
    /// # Errors
    ///
    /// Why the command cannot work: a record that is no object or names no
    /// facts to ask for when there is no job, no key when the model is
    /// needed, or the model's wire failing after its tries.
    pub async fn run(&self, record: Value) -> Result<Value, String> {
        let Value::Object(mut record) = record else {
            return Err(String::from("the record is not a JSON object"));
        };
        let mut run = Run::of(self, &mut record)?;
        let answer = (record.get("answered") == Some(&Value::Bool(true))).then(|| {
            let answer = record.get("answer").and_then(Value::as_str);
            answer.unwrap_or_default().to_owned()
        });
        let answered = answer.is_some();
        if run.facts.is_empty() {
            let statement = record
                .get("statement")
                .and_then(Value::as_str)
                .filter(|statement| !statement.trim().is_empty())
                .map(str::to_owned);
            if let Some(words) = answer.clone().or(statement) {
                run.hear(&words).await?;
            }
        } else if let Some(answer) = &answer
            && (run.asked.is_some() || run.confirming)
        {
            run.hear(answer).await?;
        }
        let next = run.next(answered);
        for field in ["answer", "question", "said", "stopped"] {
            record.remove(field);
        }
        record.insert(String::from("answered"), Value::Bool(false));
        record.insert(
            String::from("complete"),
            Value::Bool(matches!(next, Next::Complete)),
        );
        let asking = matches!(next, Next::Ask(..));
        match next {
            Next::Complete => {}
            Next::Ask(question, said) => {
                record.insert(String::from("question"), Value::from(question));
                if let Some(said) = said {
                    record.insert(String::from("said"), Value::from(said));
                }
            }
            Next::Stopped(said) => {
                record.insert(String::from("stopped"), Value::Bool(true));
                record.insert(String::from("said"), Value::from(said));
            }
        }
        record.insert(String::from("cost"), run.cost.written(self.settings));
        let have = std::mem::take(&mut run.have);
        record.insert(String::from("have"), Value::Object(have));
        let typed = answer.filter(|_| run.did.missed);
        record.insert(String::from("walk"), run.written(asking, typed));
        Ok(Value::Object(record))
    }
}

impl<'a> Run<'a> {
    /// The run of `record` as it was left, its working fields taken out.
    fn of(walk: &'a Walk<'a>, record: &mut Map<String, Value>) -> Result<Run<'a>, String> {
        let mut working = match record.remove("walk") {
            Some(Value::Object(working)) => working,
            _ => Map::new(),
        };
        if !working.contains_key("wanted") && walk.jobs.is_empty() {
            return Err(String::from(
                "the record names no facts under `walk.wanted`, and the command was given no job",
            ));
        }
        working.remove("heard");
        let asked = working
            .remove("asked")
            .and_then(|asked| asked.as_str().map(str::to_owned));
        let confirming = working.remove("confirming") == Some(Value::Bool(true));
        let misses = working
            .remove("misses")
            .and_then(|misses| misses.as_u64())
            .unwrap_or(0);
        let looked = match working.remove("looked") {
            Some(Value::Object(looked)) => looked,
            _ => Map::new(),
        };
        let skipped = match working.remove("skipped") {
            Some(Value::Array(skipped)) => skipped
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            _ => Vec::new(),
        };
        let have = match record.get("have") {
            Some(Value::Object(have)) => have.clone(),
            _ => Map::new(),
        };
        let cost = Cost::of(record);
        let mut run = Run {
            walk,
            offered: walk.places.offered(),
            before: cost.calls,
            cost,
            working,
            facts: Vec::new(),
            confirm: None,
            have,
            asked,
            confirming,
            misses,
            looked,
            found: BTreeMap::new(),
            skipped,
            did: Did::default(),
        };
        run.settle()?;
        run.asked = run.asked.take().filter(|asked| {
            run.facts.iter().any(|fact| fact.name == *asked) && !run.have.contains_key(asked)
        });
        Ok(run)
    }

    /// Reads the working fields' facts, when they name any, and keeps in
    /// `have` only the facts wanted whose values have their form
    /// (`WALK-have`).
    fn settle(&mut self) -> Result<(), String> {
        let Some(wanted) = self.working.get("wanted") else {
            return Ok(());
        };
        self.facts = form::wanted(wanted)?;
        self.confirm = self
            .working
            .get("confirm")
            .map(|confirm| form::confirm(confirm, &self.facts))
            .transpose()?;
        let home = self.walk.places.home.as_deref();
        self.have = self
            .facts
            .iter()
            .filter_map(|fact| {
                let value = fact.form.take(self.have.get(&fact.name)?, home).ok()?;
                Some((fact.name.clone(), value))
            })
            .collect();
        self.confirming = self.confirming && self.missing().is_none();
        Ok(())
    }

    /// The first fact that has no value and was not left out.
    fn missing(&self) -> Option<&Fact> {
        self.facts
            .iter()
            .find(|fact| !self.have.contains_key(&fact.name) && !self.skipped.contains(&fact.name))
    }

    /// Reads `words`, what the person typed: for the job when there is none
    /// yet, and otherwise for its facts.
    async fn hear(&mut self, words: &str) -> Result<(), String> {
        self.did.heard = true;
        let words = words.trim();
        let most = self.walk.settings.answer_bytes;
        if words.is_empty() {
            self.did.refused = Some(String::from("That answer was empty."));
            return Ok(());
        }
        if words.len() > most {
            self.did.refused = Some(format!(
                "That answer is too long to read: keep it under {most} bytes."
            ));
            return Ok(());
        }
        if self.facts.is_empty() {
            self.choose(words).await
        } else {
            self.read(words).await
        }
    }

    /// Whether this run may make one more call (`WALK-calls`).
    fn may_call(&self) -> bool {
        self.cost.calls - self.before < self.walk.settings.calls
    }

    /// One call: what the model read, or none and why when its reply is not
    /// the one object asked for.
    async fn call(&mut self, prompt: &str, text: &str) -> Result<Option<Heard>, String> {
        let reply = self.walk.ask(prompt, text, &mut self.cost).await?;
        let heard = read::reply(&reply);
        match &heard {
            None => self.did.refused = Some(String::from("That could not be read.")),
            Some(heard) => {
                self.did.say = heard.sentence();
            }
        }
        Ok(heard)
    }

    /// Has the model choose the job `words` ask for, and takes what the same
    /// words say for its facts (`WALK-choose`).
    async fn choose(&mut self, words: &str) -> Result<(), String> {
        let text = read::choosing(self.walk.jobs, &self.offered, words);
        let Some(heard) = self.call(read::JOB_PROMPT, &text).await? else {
            return Ok(());
        };
        if heard.stop == Some(true) {
            self.did.stop = true;
            return Ok(());
        }
        let job = heard
            .job
            .and_then(|name| self.walk.jobs.iter().find(|job| job.name == name));
        let Some(job) = job else {
            self.did.say.get_or_insert_with(|| {
                String::from("That did not settle which of these you mean.")
            });
            return Ok(());
        };
        self.working
            .insert(String::from("job"), Value::from(job.name.as_str()));
        self.working
            .insert(String::from("wanted"), job.wanted.clone());
        if let Some(confirm) = &job.confirm {
            self.working
                .insert(String::from("confirm"), Value::from(confirm.as_str()));
        }
        self.settle()?;
        self.did.moved = true;
        self.take(heard.slots.unwrap_or_default(), words).await
    }

    /// Has the model read `words` for every fact of the job, and takes what
    /// they say (`WALK-reads-every`, `WALK-takes-all`).
    async fn read(&mut self, words: &str) -> Result<(), String> {
        self.look_again();
        let prompt = if self.confirming {
            read::CONFIRM_PROMPT
        } else {
            read::PROMPT
        };
        let every: Vec<String> = self.facts.iter().map(|fact| fact.name.clone()).collect();
        let text = self.shows(&every, true, words);
        let Some(heard) = self.call(prompt, &text).await? else {
            return Ok(());
        };
        if heard.stop == Some(true) {
            self.did.stop = true;
            return Ok(());
        }
        self.did.yes = heard.yes == Some(true);
        if let Some(again) = heard.again {
            if self.facts.iter().any(|fact| fact.name == again) {
                let held = self.have.remove(&again).is_some();
                let left_out = self.skipped.contains(&again);
                self.skipped.retain(|skipped| *skipped != again);
                self.did.moved = held || left_out;
            } else if again == "job"
                && self.working.contains_key("job")
                && !self.walk.jobs.is_empty()
            {
                return self.another_job(words).await;
            }
        }
        self.take(heard.slots.unwrap_or_default(), words).await?;
        if heard.skip == Some(true) {
            self.skip();
        }
        Ok(())
    }

    /// Lets the job go, and has the model choose again from the same words.
    async fn another_job(&mut self, words: &str) -> Result<(), String> {
        for field in ["job", "wanted", "confirm"] {
            self.working.remove(field);
        }
        self.facts.clear();
        self.confirm = None;
        self.confirming = false;
        self.asked = None;
        self.misses = 0;
        self.looked.clear();
        self.found.clear();
        self.skipped.clear();
        self.did.moved = true;
        self.choose(words).await
    }

    /// Leaves out the fact asked for, when the job can do without it and the
    /// same words did not give it.
    fn skip(&mut self) {
        let Some(asked) = self
            .asked
            .clone()
            .filter(|asked| !self.have.contains_key(asked))
        else {
            return;
        };
        let optional = |fact: &Fact| fact.name == asked && fact.optional;
        if self.facts.iter().any(optional) {
            self.skipped.push(asked);
            self.did.moved = true;
        } else {
            self.did.refused = Some(format!("I cannot go on without the {asked}."));
        }
    }

    /// Lists again what is at each place the person said before, so that an
    /// answer may name one of the paths, or another than the one taken.
    fn look_again(&mut self) {
        for (name, place) in std::mem::take(&mut self.looked) {
            let place = place
                .as_str()
                .and_then(|place| self.walk.places.named(place));
            if let Some(place) = place {
                self.look(&name, place);
            }
        }
    }

    /// Lists what is at `place` for the fact `name`, within what is left of
    /// the candidates one call may list (`WALK-candidates`).
    fn look(&mut self, name: &str, place: Place) {
        self.found.remove(name);
        self.looked.remove(name);
        let Some(fact) = self
            .facts
            .iter()
            .find(|fact| fact.name == name && fact.form.path())
        else {
            return;
        };
        let listed: usize = self
            .found
            .values()
            .map(|(_, found)| found.paths.len())
            .sum();
        let search = &self.walk.settings.search;
        let bounds = Bounds {
            candidates: search.candidates.saturating_sub(listed),
            ..search.clone()
        };
        let found = find::candidates(&fact.form, &place, &bounds);
        self.looked
            .insert(name.to_owned(), Value::from(place.name.as_str()));
        self.found.insert(name.to_owned(), (place, found));
    }

    /// The message of a call that reads `words` for the facts `names`, with
    /// the places the model may name when it may still name one.
    fn shows(&self, names: &[String], places: bool, words: &str) -> String {
        let home = self.walk.places.home.as_deref();
        let slots: Vec<Slot> = self
            .facts
            .iter()
            .filter(|fact| names.contains(&fact.name))
            .map(|fact| Slot {
                fact,
                have: self
                    .have
                    .get(&fact.name)
                    .map(|value| ask::value(value, home)),
                found: self.found.get(&fact.name).map(|(_, found)| Found {
                    paths: found
                        .paths
                        .iter()
                        .map(|path| form::shown(path, home))
                        .collect(),
                    more: found.more,
                }),
            })
            .collect();
        let path = slots.iter().any(|slot| slot.fact.form.path());
        let asked = match &self.asked {
            _ if self.confirming => "a yes to going on with these values",
            Some(asked) if names.contains(asked) => asked,
            _ => names.first().map_or("", String::as_str),
        };
        let purpose = self
            .walk
            .jobs
            .iter()
            .find(|job| self.working.get("job").and_then(Value::as_str) == Some(&job.name))
            .map(|job| job.purpose.as_str());
        Seen {
            purpose,
            slots,
            places: if places && path { &self.offered } else { &[] },
            asked,
        }
        .message(words)
    }

    /// Takes each value of `slots` that has its fact's form, and drops what
    /// was held before for each fact the words spoke of: a correction that
    /// cannot be used is asked for again, and the old value is not kept.
    async fn take(&mut self, slots: Map<String, Value>, words: &str) -> Result<(), String> {
        let mut described = Vec::new();
        for fact in self.facts.clone() {
            let Some(value) = slots.get(&fact.name).filter(|value| !value.is_null()) else {
                continue;
            };
            let held = self.have.remove(&fact.name);
            self.skipped.retain(|skipped| *skipped != fact.name);
            match self.given(&fact, value) {
                Given::Value(value) => self.keep(&fact.name, value, held.as_ref()),
                Given::At(place) => {
                    self.look(&fact.name, place);
                    described.push(fact.name);
                }
                Given::Refused(why) => {
                    self.did.unsettled.push(fact.name);
                    self.did.refused = Some(why);
                }
            }
        }
        self.pick(described, words).await
    }

    /// Keeps `value` for the fact `name`, which held `held` before. A path
    /// that is not at the place looked in before ends that look.
    fn keep(&mut self, name: &str, value: Value, held: Option<&Value>) {
        let listed = self.found.get(name).is_none_or(|(_, found)| {
            found
                .paths
                .iter()
                .any(|path| value.as_str() == Some(path.as_str()))
        });
        if !listed {
            self.found.remove(name);
            self.looked.remove(name);
        }
        if held != Some(&value) {
            self.did.changed.push(name.to_owned());
        }
        self.have.insert(name.to_owned(), value);
    }

    /// What the model's `value` for `fact` is, checked.
    fn given(&self, fact: &Fact, value: &Value) -> Given {
        let home = self.walk.places.home.as_deref();
        let place = value
            .get("in")
            .and_then(Value::as_str)
            .filter(|_| fact.form.path());
        if let Some(place) = place {
            return self.walk.places.named(place).map_or_else(
                || Given::Refused(refusal(value, home, "I know no such place.")),
                Given::At,
            );
        }
        match fact.form.take(value, home) {
            Ok(value) => Given::Value(value),
            Err(why) => {
                // A folder given for a file says where the file is.
                let folder = value
                    .as_str()
                    .filter(|_| matches!(fact.form, Form::File { .. }))
                    .filter(|path| Form::Folder.take(&Value::from(*path), home).is_ok())
                    .and_then(|path| self.walk.places.named(path));
                folder.map_or_else(|| Given::Refused(refusal(value, home, &why)), Given::At)
            }
        }
    }

    /// Has the model pick, for each fact in `described`, among what code
    /// found where the person said it is: one more call for all of them, and
    /// none when nothing was found or the run has no call left.
    async fn pick(&mut self, described: Vec<String>, words: &str) -> Result<(), String> {
        let (listed, none): (Vec<String>, Vec<String>) = described.into_iter().partition(|name| {
            self.found
                .get(name)
                .is_some_and(|(_, found)| !found.paths.is_empty())
        });
        self.did.unsettled.extend(none);
        if listed.is_empty() {
            return Ok(());
        }
        if !self.may_call() {
            self.did.unsettled.extend(listed);
            return Ok(());
        }
        let text = self.shows(&listed, false, words);
        let heard = self.call(read::PROMPT, &text).await?.unwrap_or_default();
        let slots = heard.slots.unwrap_or_default();
        let home = self.walk.places.home.clone();
        for name in listed {
            let picked = self.found.get(&name).and_then(|(_, found)| {
                let picked = slots.get(&name)?.as_str()?;
                let picked = form::expanded(picked.trim(), home.as_deref());
                found.paths.iter().find(|path| **path == picked).cloned()
            });
            match picked {
                Some(path) => self.keep(&name, Value::from(path), None),
                None => self.did.unsettled.push(name),
            }
        }
        Ok(())
    }

    /// What the person sees next, as the facts now stand. `answered` is
    /// whether the words read were an answer, and not a first statement.
    fn next(&mut self, answered: bool) -> Next {
        if self.did.stop {
            return Next::Stopped(String::from(
                "You stopped this. Nothing was done with what you gave.",
            ));
        }
        let beside = self.did.refused.clone().or(self.did.say.clone());
        if self.facts.is_empty() {
            return self.which(answered, beside);
        }
        let progress = self.did.moved || !self.did.changed.is_empty();
        let missing = self.missing().cloned();
        if let Some(fact) = missing {
            self.confirming = false;
            return self.want(&fact, progress, beside);
        }
        self.asked = None;
        let Some(confirm) = self.confirm.clone() else {
            return Next::Complete;
        };
        if self.confirming && self.did.yes && !progress {
            return Next::Complete;
        }
        let question = ask::filled(&confirm, &self.have, self.walk.places.home.as_deref());
        let missed = self.confirming && self.did.heard && !progress;
        self.confirming = true;
        if !missed {
            self.misses = 0;
            return Next::Ask(question, self.did.refused.clone());
        }
        match self.miss() {
            None => self.gave_up("a yes"),
            Some(miss) => Next::Ask(
                ask::outright(&question, Some(miss)),
                Some(beside.unwrap_or_else(|| String::from("That was not a yes."))),
            ),
        }
    }

    /// Asks which job the person means. Only an answer that did not settle
    /// it is a miss: a first statement was no answer to a question.
    fn which(&mut self, answered: bool, beside: Option<String>) -> Next {
        let jobs = self.walk.jobs;
        self.asked = None;
        if !answered || self.did.moved {
            return Next::Ask(ask::which(jobs, None), beside);
        }
        match self.miss() {
            None => self.gave_up("which of these you want"),
            Some(miss) => Next::Ask(ask::which(jobs, Some(miss)), beside),
        }
    }

    /// Asks for `fact`, the first one missing: by its own question the first
    /// time, with what was just taken when only that moved, and with more
    /// help after a miss.
    fn want(&mut self, fact: &Fact, progress: bool, beside: Option<String>) -> Next {
        let home = self.walk.places.home.as_deref();
        let again = self.asked.as_deref() == Some(&fact.name);
        if !again {
            self.misses = 0;
        }
        self.asked = Some(fact.name.clone());
        let question = ask::filled(&fact.question, &self.have, home);
        let missed =
            self.did.unsettled.contains(&fact.name) || (again && self.did.heard && !progress);
        let shown = ask::named(&fact.question).unwrap_or_default();
        let taken: Vec<String> = self
            .did
            .changed
            .iter()
            .filter(|name| missed || !shown.contains(&name.as_str()))
            .filter_map(|name| {
                Some(format!(
                    "the {name} {}",
                    ask::value(self.have.get(name)?, home)
                ))
            })
            .collect();
        let taken = if !taken.is_empty() && (again || missed) {
            format!("I have {}. ", ask::listed(&taken, "and"))
        } else if again && self.did.changed.is_empty() && !missed && progress {
            String::from("All right. ")
        } else {
            String::new()
        };
        if !missed {
            return Next::Ask(format!("{taken}{question}"), self.did.refused.clone());
        }
        let Some(miss) = self.miss() else {
            return self.gave_up(&format!("the {}", fact.name));
        };
        let found = |run: &Run| {
            run.found
                .get(&fact.name)
                .is_some_and(|(_, found)| !found.paths.is_empty())
        };
        if miss == Miss::Last
            && fact.form.path()
            && !found(self)
            && let Some(every) = self.walk.places.named(find::ANYWHERE)
        {
            self.look(&fact.name, every);
        }
        let text = Reprompt {
            fact,
            looked: self
                .found
                .get(&fact.name)
                .map(|(place, found)| (place, found)),
            places: &self.offered,
            home,
        }
        .text(miss);
        let said = beside.unwrap_or_else(|| format!("That did not give the {}.", fact.name));
        Next::Ask(format!("{taken}{text}"), Some(said))
    }

    /// Counts a miss: how the next words help, or none when the last help
    /// was already given (`WALK-misses`).
    fn miss(&mut self) -> Option<Miss> {
        self.misses += 1;
        self.did.missed = true;
        let most = self.walk.settings.misses;
        match self.misses {
            misses if misses > most => None,
            misses if misses == most => Some(Miss::Last),
            1 => Some(Miss::First),
            _ => Some(Miss::Again),
        }
    }

    /// The end of a walk that asked for `what` as often as it may.
    fn gave_up(&self, what: &str) -> Next {
        Next::Stopped(format!(
            "I could not get {what}, so I stopped. Nothing was done with what you gave."
        ))
    }

    /// The working fields to write: what the next run needs while a question
    /// is asked, and only the job and its facts once the record is at its
    /// end. `typed` is the answer that was not taken, kept as it was typed.
    fn written(self, asking: bool, typed: Option<String>) -> Value {
        let mut working = self.working;
        let mut put = |name: &str, value: Option<Value>| {
            if let Some(value) = value {
                working.insert(name.to_owned(), value);
            }
        };
        put(
            "skipped",
            (!self.skipped.is_empty()).then(|| Value::from(self.skipped)),
        );
        if asking {
            put("asked", self.asked.map(Value::from));
            put("confirming", self.confirming.then_some(Value::Bool(true)));
            put(
                "misses",
                (self.misses > 0).then(|| Value::from(self.misses)),
            );
            put(
                "looked",
                (!self.looked.is_empty()).then_some(Value::Object(self.looked)),
            );
            put("heard", typed.map(Value::from));
        }
        Value::Object(working)
    }
}

/// Why `value` was not taken, with what was understood when it is one thing
/// short enough to say.
fn refusal(value: &Value, home: Option<&Path>, why: &str) -> String {
    let read = value.get("in").unwrap_or(value);
    let shown = ask::value(read, home);
    if read.is_array() || read.is_object() || !form::bounded(&shown, read::SAY_MOST) {
        why.to_owned()
    } else {
        format!("I read {shown}. {why}")
    }
}
