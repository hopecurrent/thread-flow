// SPDX-License-Identifier: LicenseRef-Proprietary
//! The card maker's prompt for an email thread (`specs/07-channels.md`,
//! `MAIL-to-task-prompt`). The adapter reads the thread; this turns it into
//! the message the card maker starts from.

use thread_flow_ports::Thread;

/// The most of a thread's text the card maker's prompt carries; the rest is
/// cut and counted.
pub const PROMPT_BYTES: usize = 8_000;

/// A thread as the card maker's prompt: what the person asked for, the
/// subject and the people, then every message in order with who sent it and
/// when. A thread longer than [`PROMPT_BYTES`] is cut on a character boundary,
/// and the prompt says how much it left out.
#[must_use]
pub fn prompt_for(thread: &Thread) -> String {
    let mut text = String::from(
        "Make a card from this email thread. The thread is the person's request, and the work is \
         what it asks for.\n\n",
    );
    text.push_str(&format!("Subject: {}\n", thread.subject));
    text.push_str(&format!("People: {}\n", thread.participants.join(", ")));
    for message in &thread.messages {
        text.push_str(&format!(
            "\n---\nFrom: {}\nTo: {}\nAt: {}\nSubject: {}\n\n{}\n",
            message.from,
            message.to.join(", "),
            message.at,
            message.subject,
            message.body.trim_end()
        ));
        if !message.attachments.is_empty() {
            text.push_str(&format!(
                "\nAttachments: {}\n",
                message.attachments.join(", ")
            ));
        }
    }
    if text.len() > PROMPT_BYTES {
        let mut end = PROMPT_BYTES;
        while !text.is_char_boundary(end) {
            end = end.saturating_sub(1);
        }
        let left = text.len().saturating_sub(end);
        text.truncate(end);
        text.push_str(&format!(
            "\n\n({left} more bytes of the thread are not here.)"
        ));
    }
    text
}
