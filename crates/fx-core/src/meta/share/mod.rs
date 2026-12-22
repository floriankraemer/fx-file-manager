//! Who else may reach a folder over the network. Parsing and planning are pure and every system
//! command goes through a [`Runner`], so all of it is tested on every host.

mod native;
pub mod samba;

pub use native::{Level, NativeShare, read_mac, read_windows};

use std::fmt::Debug;
use std::io;
use std::process::{Command, Output, Stdio};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandOutput {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Runs a system command. Arguments are passed as they are, never through a shell.
pub trait Runner: Debug + Send + Sync {
    fn run(&self, program: &str, args: &[&str]) -> io::Result<CommandOutput>;
}

/// The commands of the system, with untranslated messages.
#[derive(Debug)]
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[&str]) -> io::Result<CommandOutput> {
        let mut command = Command::new(crate::system_program(program)?);
        command
            .args(args)
            .env("LC_ALL", "C.UTF-8")
            .stdin(Stdio::null());
        // A console program must not flash a window.
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        Ok(command.output()?.into())
    }
}

impl From<Output> for CommandOutput {
    fn from(output: Output) -> Self {
        Self {
            ok: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }
}

/// Finds no command; for everything that must not touch the system.
#[derive(Debug)]
pub struct NoRunner;

impl Runner for NoRunner {
    fn run(&self, _program: &str, _args: &[&str]) -> io::Result<CommandOutput> {
        Err(io::ErrorKind::NotFound.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_output_of_a_command_is_read_as_text() {
        let output = CommandOutput::from(Output {
            status: Default::default(),
            stdout: b"shared".to_vec(),
            stderr: vec![0xff],
        });
        assert!(output.ok);
        assert_eq!(output.stdout, "shared");
        assert_eq!(output.stderr, "\u{fffd}");
    }

    #[test]
    fn a_command_that_is_not_there_is_an_error() {
        let runners: [&dyn Runner; 2] = [&NoRunner, &SystemRunner];
        for runner in runners {
            // Nothing is started: there is no such program.
            let error = runner.run("fx-test-no-such-program", &[]).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::NotFound);
        }
    }
}
