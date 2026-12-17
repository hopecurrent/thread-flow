// SPDX-License-Identifier: LicenseRef-Proprietary
//! A command started so that all it starts ends with it
//! (`design/seams/system.md`, "A tree of processes"). The tree comes from the
//! `process-wrap` crate; the system's own file says how it is held together.

use std::io;
use std::process::{ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus};

use process_wrap::std::ChildWrapper;

use crate::this;

/// A program started so that every process it starts ends with it. On
/// request the program itself is ended at once, with all it started
/// ([`Tree::end`]). Once the program has ended by itself, the tree is left
/// alone: nothing is ended for it any more, and what it left running is not
/// touched. It has no window of its own and shares no console with this
/// program, so a key typed in this program's console reaches it only
/// through this program.
///
/// A program whose standard input the command made a pipe is asked to stop
/// cleanly by closing that pipe ([`Tree::ask_to_stop`]), the same on every
/// system. Dropping a tree closes the pipe too, and ends nothing.
#[derive(Debug)]
pub struct Tree {
    child: Box<dyn ChildWrapper>,
    ended: Option<ExitStatus>,
    /// The program's standard input, held open until it is asked to stop.
    input: Option<ChildStdin>,
    /// Whether the command made the program's standard input a pipe.
    piped: bool,
}

impl Tree {
    /// Starts `command` as a tree. The command's standard streams, its
    /// environment and its folder are as the caller set them.
    ///
    /// # Errors
    ///
    /// When the system does not start the program.
    pub fn start(command: Command) -> io::Result<Tree> {
        let mut child = this::tree_command(command).spawn()?;
        let input = child.stdin().take();
        Ok(Tree {
            child,
            ended: None,
            piped: input.is_some(),
            input,
        })
    }

    /// The program's process id.
    #[must_use]
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// The program's standard output, when the command made it a pipe and
    /// it was not taken before.
    pub fn take_output(&mut self) -> Option<ChildStdout> {
        self.child.stdout().take()
    }

    /// The program's standard error, when the command made it a pipe and it
    /// was not taken before.
    pub fn take_errors(&mut self) -> Option<ChildStderr> {
        self.child.stderr().take()
    }

    /// How the program itself ended, or none while it runs. What it started
    /// is not waited for.
    ///
    /// # Errors
    ///
    /// When the system does not say.
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.ended.is_none() {
            self.ended = self.child.inner_mut().try_wait()?;
        }
        Ok(self.ended)
    }

    /// Waits until the program itself ends, and says how. What it started
    /// is not waited for.
    ///
    /// # Errors
    ///
    /// When the system does not say.
    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        if let Some(status) = self.ended {
            return Ok(status);
        }
        let status = self.child.inner_mut().wait()?;
        self.ended = Some(status);
        Ok(status)
    }

    /// Ends the program itself at once, and every process it started, and
    /// does not wait for them: [`Tree::try_wait`] and [`Tree::wait`] say
    /// when the program has gone. The program is ended even when it has
    /// left what holds the tree together. A program that has already ended
    /// by itself is left alone, so nothing is ended in its name once its id
    /// may have been given to another.
    ///
    /// # Errors
    ///
    /// The system's words when it refused.
    pub fn end(&mut self) -> io::Result<()> {
        if self.try_wait()?.is_some() {
            return Ok(());
        }
        this::end_tree(self.child.as_mut())
    }

    /// Asks the program to stop cleanly by closing its standard input, and
    /// does not wait for it: a program made to stop when its input ends
    /// then stops. Asking again does nothing.
    ///
    /// # Errors
    ///
    /// When the command did not make the program's standard input a pipe,
    /// so there is nothing to close.
    pub fn ask_to_stop(&mut self) -> io::Result<()> {
        if !self.piped {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "its standard input is no pipe this program holds",
            ));
        }
        drop(self.input.take());
        Ok(())
    }
}
