// SPDX-License-Identifier: LicenseRef-Proprietary
//! Email as a channel: Maildir and IMAP read into the normalized thread and
//! message records, and a Maildir account sends into its sent folder
//! (`specs/07-channels.md`, ADR 0002).

use imap::types::Flag;
use mail_parser::MessageParser;
use std::fs;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, UNIX_EPOCH};
use thread_flow_ports::{Draft, Mail, MailAccount, MailKind, Message, Thread, ThreadSummary};

/// The longest wait for a mail server to accept a connection, and for each read
/// and write after it. A server that answers takes well under a second, and the
/// call holds up every screen while it waits (`MAIL-imap-wait`).
const PATIENCE: Duration = Duration::from_secs(10);

/// The mail port over the accounts the person connected.
#[derive(Debug, Default)]
pub struct Mailboxes;

impl Mailboxes {
    /// A mail port over nothing of its own.
    #[must_use]
    pub fn new() -> Mailboxes {
        Mailboxes
    }
}

impl Mail for Mailboxes {
    fn threads(&self, account: &MailAccount) -> Result<Vec<ThreadSummary>, String> {
        kept_here(account)?;
        let parsed = match account.kind {
            MailKind::Maildir => maildir(account)?,
            MailKind::Imap => imap(account)?,
        };
        Ok(summaries(&parsed))
    }

    fn thread(&self, account: &MailAccount, id: &str) -> Result<Thread, String> {
        kept_here(account)?;
        let parsed = match account.kind {
            MailKind::Maildir => maildir(account)?,
            MailKind::Imap => imap(account)?,
        };
        let group: Vec<Parsed> = parsed.into_iter().filter(|one| one.key == id).collect();
        if group.is_empty() {
            return Err(format!("there is no thread {id}"));
        }
        Ok(thread_of(id, group))
    }

    fn send(&self, account: &MailAccount, draft: &Draft) -> Result<String, String> {
        draft.check()?;
        kept_here(account)?;
        match account.kind {
            MailKind::Maildir => send_maildir(account, draft),
            MailKind::Imap => Err(String::from(
                "sending over IMAP is not built yet: this mailbox can be read only",
            )),
        }
    }

    fn test(&self, account: &MailAccount) -> Result<String, String> {
        kept_here(account)?;
        match account.kind {
            MailKind::Maildir => {
                let path = account.path.as_deref().unwrap_or_default();
                if folder(Path::new(path))?.is_none() {
                    return Err(format!("the Maildir folder {path:?} is not there"));
                }
                let count = maildir(account)?.len();
                Ok(format!("answered with {count} messages"))
            }
            MailKind::Imap => {
                let count = count_folder(imap_session(account)?, account.folder())?;
                Ok(format!("answered with {count} messages"))
            }
        }
    }
}

/// The mark after which a Maildir file's name holds its flags (`one:2,S`).
/// The Maildir standard names no other, and the ones some programs use where
/// names cannot hold it are not agreed on (`MAIL-maildir-names`).
const FLAGS_AFTER: char = ':';

/// Whether this account can be kept on this device: a Maildir only where a
/// file's name holds [`FLAGS_AFTER`]. Elsewhere its flags cannot be read
/// without a guess, nor a message kept with them, so every operation is
/// refused at its start, in words, before anything is read or written
/// (`MAIL-maildir-names`).
fn kept_here(account: &MailAccount) -> Result<(), String> {
    match account.kind {
        MailKind::Maildir if !thread_flow_system::name_holds(FLAGS_AFTER) => Err(format!(
            "a Maildir keeps each message's flags after '{FLAGS_AFTER}' in its file's name, and \
             this device's file names cannot hold '{FLAGS_AFTER}': read this mailbox over IMAP"
        )),
        _ => Ok(()),
    }
}

/// The folder at `at`, opened to be listed; none when nothing is there. A
/// path that goes through a file, or ends at one, is not a folder, and says
/// so, on every system: Unix tells it when it opens the path, Windows says
/// only that the path is not there, so then the nearest thing that is there
/// above it is asked (`MAIL-open`).
fn folder(at: &Path) -> Result<Option<fs::ReadDir>, String> {
    let not_a_folder = || format!("the Maildir folder {} is not a folder", at.display());
    match fs::metadata(at) {
        Ok(found) if found.is_dir() => fs::read_dir(at)
            .map(Some)
            .map_err(|err| format!("the Maildir folder {}: {err}", at.display())),
        Ok(_) => Err(not_a_folder()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            let through_a_file = at
                .ancestors()
                .skip(1)
                .find_map(|above| fs::metadata(above).ok())
                .is_some_and(|above| !above.is_dir());
            if through_a_file {
                Err(not_a_folder())
            } else {
                Ok(None)
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotADirectory => Err(not_a_folder()),
        Err(err) => Err(format!("the Maildir folder {}: {err}", at.display())),
    }
}

/// One parsed message, with the thread key it belongs to.
struct Parsed {
    key: String,
    id: String,
    subject: String,
    at: String,
    unread: bool,
    message: Message,
}

/// Writes one draft into the account's sent folder, a Maildir beside the
/// mailbox's own, and answers the message id it wrote.
fn send_maildir(account: &MailAccount, draft: &Draft) -> Result<String, String> {
    let path = account.path.as_deref().unwrap_or_default();
    let sent = Path::new(path).join("sent");
    for folder in ["new", "cur", "tmp"] {
        let at = sent.join(folder);
        fs::create_dir_all(&at)
            .map_err(|err| format!("the sent folder {}: {err}", at.display()))?;
    }
    let now = chrono::Utc::now();
    let stamp = now.timestamp_nanos_opt().unwrap_or_default();
    let name = format!("{stamp}.{}.thread-flow", std::process::id());
    let at = sent.join("new").join(&name);
    let text = message_text(account, draft, &now);
    fs::write(&at, text).map_err(|err| format!("the sent message {}: {err}", at.display()))?;
    Ok(draft.message_id.clone())
}

/// The message as an RFC 5322 text: the headers the draft carries and its
/// plain text body.
fn message_text(
    account: &MailAccount,
    draft: &Draft,
    now: &chrono::DateTime<chrono::Utc>,
) -> String {
    let mut text = String::new();
    text.push_str(&format!("From: {}\n", account.address));
    text.push_str(&format!("To: {}\n", draft.to.join(", ")));
    text.push_str(&format!("Subject: {}\n", draft.subject));
    text.push_str(&format!("Date: {}\n", now.to_rfc2822()));
    text.push_str(&format!("Message-ID: {}\n", draft.message_id));
    if let Some(parent) = &draft.in_reply_to {
        text.push_str(&format!("In-Reply-To: {parent}\n"));
    }
    if !draft.references.is_empty() {
        text.push_str(&format!("References: {}\n", draft.references.join(" ")));
    }
    text.push_str("MIME-Version: 1.0\n");
    text.push_str("Content-Type: text/plain; charset=utf-8\n");
    text.push_str("Content-Transfer-Encoding: 8bit\n");
    text.push('\n');
    text.push_str(&draft.body);
    text
}

fn maildir(account: &MailAccount) -> Result<Vec<Parsed>, String> {
    let path = account.path.as_deref().unwrap_or_default();
    let mut files = Vec::new();
    if folder(Path::new(path))?.is_none() {
        return Ok(Vec::new());
    }
    for kept in ["new", "cur"] {
        let Some(entries) = folder(&Path::new(path).join(kept))? else {
            continue;
        };
        for entry in entries {
            let entry = entry.map_err(|err| format!("the Maildir folder: {err}"))?;
            if entry
                .file_type()
                .map_err(|err| format!("the Maildir entry: {err}"))?
                .is_file()
            {
                files.push((entry.path(), kept == "new"));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut parsed = Vec::new();
    for (file, new) in files {
        let raw = fs::read(&file).map_err(|err| format!("the Maildir file: {err}"))?;
        let name = file
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let unread = new || !flags(&name).is_some_and(|flags| flags.contains('S'));
        if let Some(one) = parse(&raw, &name, unread) {
            parsed.push(one);
        }
    }
    parsed.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.id.cmp(&b.id)));
    Ok(parsed)
}

/// The flags a Maildir file's name holds: what follows [`FLAGS_AFTER`] and
/// `2,`; none when the name holds none.
fn flags(name: &str) -> Option<&str> {
    name.split_once(FLAGS_AFTER)?.1.strip_prefix("2,")
}

fn imap(account: &MailAccount) -> Result<Vec<Parsed>, String> {
    read_folder(imap_session(account)?, account.folder())
}

/// The folder's most recent messages, read over a session that signed in, and
/// the session signed out. The folder is opened to read only and the bodies are
/// peeked at, so no message is marked seen (RFC 3501, sections 6.3.2 and 6.4.5).
fn read_folder<T: Read + Write>(
    mut session: imap::Session<T>,
    folder: &str,
) -> Result<Vec<Parsed>, String> {
    let mailbox = session
        .examine(folder)
        .map_err(|err| format!("IMAP could not open {folder}: {}", words(&err)))?;
    let start = mailbox.exists.saturating_sub(199).max(1);
    let range = format!("{start}:*");
    let fetched = session
        .fetch(range, "(UID FLAGS BODY.PEEK[])")
        .map_err(|err| format!("IMAP could not read {folder}: {}", words(&err)))?;
    let mut parsed = Vec::new();
    for one in fetched.iter() {
        let body = one.body().unwrap_or_default();
        let name = one.uid.map_or_else(String::new, |uid| uid.to_string());
        let unread = is_unread(one.flags());
        if let Some(one) = parse(body, &name, unread) {
            parsed.push(one);
        }
    }
    drop(session.logout());
    parsed.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.id.cmp(&b.id)));
    Ok(parsed)
}

/// How many messages the folder holds, and the session signed out.
fn count_folder<T: Read + Write>(
    mut session: imap::Session<T>,
    folder: &str,
) -> Result<u32, String> {
    let mailbox = session
        .examine(folder)
        .map_err(|err| format!("IMAP could not open {folder}: {}", words(&err)))?;
    drop(session.logout());
    Ok(mailbox.exists)
}

fn imap_session(
    account: &MailAccount,
) -> Result<imap::Session<native_tls::TlsStream<Watched>>, String> {
    let host = account.host.as_deref().unwrap_or_default();
    let port = account.port.unwrap_or(993);
    let user = account.user.as_deref().unwrap_or_default();
    let key = account
        .key_env
        .as_deref()
        .and_then(|name| std::env::var(name).ok())
        .and_then(nonempty)
        .ok_or_else(|| {
            format!(
                "no password for the mailbox {}: set its key variable",
                account.label
            )
        })?;
    imap_client(host, port, PATIENCE)?
        .login(user, key)
        .map_err(|(err, _)| format!("IMAP could not sign in: {}", words(&err)))
}

/// A client greeted over TLS by the server at this host.
///
/// A handshake the server leaves unanswered fails as the server not
/// answering in time (`MAIL-imap-wait`), however the TLS library reports it:
/// one library hands back the half-done handshake, another a failure that
/// holds the timed-out read, and its error does not lead to that read. The
/// connection itself says whether a read or a write ran out of time.
fn imap_client(
    host: &str,
    port: u16,
    patience: Duration,
) -> Result<imap::Client<native_tls::TlsStream<Watched>>, String> {
    let refused = |why: &str| format!("IMAP could not reach {host}:{port}: {why}");
    let tls = native_tls::TlsConnector::new().map_err(|err| format!("TLS: {err}"))?;
    let stream = dial(host, port, patience).map_err(|err| refused(&io_words(&err)))?;
    let stream = Watched::new(stream);
    let ran_out = stream.ran_out();
    let stream = tls.connect(host, stream).map_err(|err| match err {
        native_tls::HandshakeError::Failure(_) if ran_out.load(Ordering::Relaxed) => {
            refused(SILENT)
        }
        native_tls::HandshakeError::Failure(err) => refused(&err.to_string()),
        native_tls::HandshakeError::WouldBlock(_) => refused(SILENT),
    })?;
    let mut client = imap::Client::new(stream);
    client
        .read_greeting()
        .map_err(|err| refused(&words(&err)))?;
    Ok(client)
}

/// A connection to the first of the host's addresses that takes one, whose
/// every read and write ends after `patience`.
fn dial(host: &str, port: u16, patience: Duration) -> io::Result<TcpStream> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "the host has no address");
    for address in (host, port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, patience) {
            Ok(stream) => {
                stream.set_read_timeout(Some(patience))?;
                stream.set_write_timeout(Some(patience))?;
                return Ok(stream);
            }
            Err(err) => last = err,
        }
    }
    Err(last)
}

/// A connection to a mail server that keeps whether a read or a write on
/// it ever ran out of time, so what is built over it can tell a silent
/// server from a refusal whatever it makes of the error.
#[derive(Debug)]
struct Watched {
    stream: TcpStream,
    ran_out: Arc<AtomicBool>,
}

impl Watched {
    fn new(stream: TcpStream) -> Watched {
        Watched {
            stream,
            ran_out: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Whether a read or a write on this connection has run out of time,
    /// read after the connection is handed on.
    fn ran_out(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.ran_out)
    }

    /// `done`, with a read or a write that ran out of time kept.
    fn kept<T>(&self, done: io::Result<T>) -> io::Result<T> {
        if done.as_ref().is_err_and(out_of_time) {
            self.ran_out.store(true, Ordering::Relaxed);
        }
        done
    }
}

impl Read for Watched {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let done = self.stream.read(into);
        self.kept(done)
    }
}

impl Write for Watched {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> {
        let done = self.stream.write(from);
        self.kept(done)
    }

    fn flush(&mut self) -> io::Result<()> {
        let done = self.stream.flush();
        self.kept(done)
    }
}

/// What a person reads when the server stopped answering.
const SILENT: &str = "the mail server did not answer in time";

fn words(err: &imap::Error) -> String {
    match err {
        imap::Error::Io(err) => io_words(err),
        err => err.to_string(),
    }
}

fn io_words(err: &io::Error) -> String {
    if out_of_time(err) {
        SILENT.to_owned()
    } else {
        err.to_string()
    }
}

/// Whether `err` is a read, a write or a connection that ran out of its
/// time, told by its kind: the standard library gives a socket's time
/// running out as `WouldBlock` on some systems and `TimedOut` on others, and
/// a connection that was never answered as `TimedOut`.
fn out_of_time(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

/// Whether a message whose flags are these is unread.
fn is_unread(flags: &[Flag]) -> bool {
    !flags.iter().any(|flag| matches!(flag, Flag::Seen))
}

/// The key when it holds anything, so an empty environment variable is no key.
fn nonempty(key: String) -> Option<String> {
    (!key.is_empty()).then_some(key)
}

fn parse(raw: &[u8], name: &str, unread: bool) -> Option<Parsed> {
    let message = MessageParser::default().parse(raw)?;
    let subject = message.subject().unwrap_or_default().to_owned();
    let id = message
        .message_id()
        .map_or_else(|| name.to_owned(), str::to_owned);
    let key = message
        .references()
        .and_then(|list| list.first())
        .or_else(|| message.in_reply_to().and_then(|list| list.first()))
        .map_or_else(|| id.clone(), str::to_owned);
    let at = message
        .date()
        .map(|date| date.to_timestamp())
        .unwrap_or_default()
        .max(0) as u64;
    let at = humantime::format_rfc3339_seconds(UNIX_EPOCH + Duration::from_secs(at)).to_string();
    let from = message
        .from()
        .and_then(|list| list.mailboxes().next())
        .and_then(|mailbox| mailbox.address())
        .unwrap_or_default()
        .to_owned();
    let to = addresses(message.to(), message.cc());
    let body = message
        .body_text(0)
        .map_or_else(String::new, |body| body.into_owned());
    let attachments = message
        .attachments()
        .enumerate()
        .map(|(at, part)| {
            part.attachment_name()
                .map_or_else(|| format!("attachment-{at}"), str::to_owned)
        })
        .collect();
    Some(Parsed {
        key,
        id: id.clone(),
        subject: clean_subject(&subject),
        at: at.clone(),
        unread,
        message: Message {
            id,
            from,
            to,
            subject,
            at,
            body,
            attachments,
            references: references_of(&message),
        },
    })
}

fn references_of(message: &mail_parser::Message<'_>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for list in [message.references(), message.in_reply_to()]
        .into_iter()
        .flatten()
    {
        for id in list.iter() {
            if !out.iter().any(|one| one == id) {
                out.push(id.to_owned());
            }
        }
    }
    out
}

fn addresses(
    to: Option<mail_parser::AddressList<'_>>,
    cc: Option<mail_parser::AddressList<'_>>,
) -> Vec<String> {
    let mut out = Vec::new();
    for list in [to, cc].into_iter().flatten() {
        for mailbox in list.mailboxes() {
            if let Some(address) = mailbox.address()
                && !out.iter().any(|one| one == address)
            {
                out.push(address.to_owned());
            }
        }
    }
    out
}

fn summaries(parsed: &[Parsed]) -> Vec<ThreadSummary> {
    let mut ids: Vec<String> = Vec::new();
    for one in parsed {
        if !ids.contains(&one.key) {
            ids.push(one.key.clone());
        }
    }
    let mut all: Vec<ThreadSummary> = ids
        .into_iter()
        .filter_map(|id| {
            let group: Vec<&Parsed> = parsed.iter().filter(|one| one.key == id).collect();
            let last = group.last()?;
            let participants = participant_list(group.iter().copied());
            Some(ThreadSummary {
                id,
                subject: last.subject.clone(),
                participants,
                at: last.at.clone(),
                messages: group.len(),
                unread: last.unread,
            })
        })
        .collect();
    all.sort_by(|a, b| b.at.cmp(&a.at));
    all
}

fn participant_list<'a>(messages: impl IntoIterator<Item = &'a Parsed>) -> Vec<String> {
    let mut participants: Vec<String> = Vec::new();
    for one in messages {
        for address in std::iter::once(&one.message.from).chain(&one.message.to) {
            if !address.is_empty() && !participants.contains(address) {
                participants.push(address.clone());
            }
        }
    }
    participants
}

fn thread_of(id: &str, mut group: Vec<Parsed>) -> Thread {
    group.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.id.cmp(&b.id)));
    let participants = participant_list(group.iter());
    Thread {
        id: id.to_owned(),
        subject: group
            .last()
            .map_or_else(String::new, |one| one.subject.clone()),
        participants,
        messages: group.into_iter().map(|one| one.message).collect(),
    }
}

fn clean_subject(subject: &str) -> String {
    let mut text = subject.trim();
    loop {
        let lower = text.to_ascii_lowercase();
        let cut = ["re:", "fw:", "fwd:"]
            .iter()
            .find(|prefix| lower.starts_with(*prefix))
            .map(|prefix| prefix.len());
        match cut {
            Some(at) => text = text[at..].trim_start(),
            None => return text.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests;
