//! Who an operation reports to and asks: a person on a terminal, or the panel through the JSON
//! lines of `--json` (specification 34 TARGET-11, "Command line").

use std::io::{BufRead, Write};

use super::events::{Answer, Event};

/// The person, or the panel, that an operation reports to and asks.
pub trait Interaction {
    /// Reports what the operation reached.
    fn report(&mut self, event: &Event);

    /// Asks to confirm `computer`'s new host key, shown by its `fingerprint`; `false` when it is
    /// not confirmed.
    fn confirm_host_key(&mut self, computer: &str, fingerprint: &str) -> bool;

    /// Asks for the password of `user` on `computer`; none when it is not given.
    fn password(&mut self, user: &str, computer: &str) -> Option<String>;
}

/// The panel's side: each event one JSON line on `output`, each answer one JSON line on `input`.
/// An input that ends, or an answer of another shape, refuses.
pub struct JsonLines<R, W> {
    input: R,
    output: W,
}

impl<R: BufRead, W: Write> JsonLines<R, W> {
    /// Reports on `output` and reads the answers from `input`.
    pub fn new(input: R, output: W) -> Self {
        Self { input, output }
    }

    /// The writer, when the operation has ended.
    pub fn into_output(self) -> W {
        self.output
    }

    fn write(&mut self, event: &Event) {
        // A panel that closed its end reads nothing more; the operation still ends by itself.
        let _ = writeln!(self.output, "{}", event.json_line());
        let _ = self.output.flush();
    }

    fn answer(&mut self) -> Option<Answer> {
        let mut line = String::new();
        match self.input.read_line(&mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Answer::parse(&line),
        }
    }
}

impl<R: BufRead, W: Write> Interaction for JsonLines<R, W> {
    fn report(&mut self, event: &Event) {
        self.write(event);
    }

    fn confirm_host_key(&mut self, computer: &str, fingerprint: &str) -> bool {
        self.write(&Event::AskHostKey {
            computer: computer.to_string(),
            fingerprint: fingerprint.to_string(),
        });
        matches!(self.answer(), Some(Answer::HostKey(true)))
    }

    fn password(&mut self, user: &str, computer: &str) -> Option<String> {
        self.write(&Event::AskPassword {
            user: user.to_string(),
            computer: computer.to_string(),
        });
        match self.answer() {
            Some(Answer::Password(password)) => Some(password),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "interaction_tests.rs"]
mod tests;
