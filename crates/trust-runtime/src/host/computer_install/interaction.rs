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

/// The words that a person reads for an event, or none.
pub type Texts = Box<dyn Fn(&Event) -> Option<String>>;

/// The panel's side: each event one JSON line on `output`, each answer one JSON line on `input`.
/// An input that ends, or an answer of another shape, refuses.
pub struct JsonLines<R, W> {
    input: R,
    output: W,
    /// Whether a line could not be written: the panel closed its end.
    closed: bool,
    /// The words written with an event's line as its `text`.
    texts: Option<Texts>,
}

impl<R: BufRead, W: Write> JsonLines<R, W> {
    /// Reports on `output` and reads the answers from `input`.
    pub fn new(input: R, output: W) -> Self {
        Self {
            input,
            output,
            closed: false,
            texts: None,
        }
    }

    /// Writes with each event's line the words that `texts` gives for it, as `text`
    /// (specification 34 TARGET-11, "Command line").
    #[must_use]
    pub fn with_texts(mut self, texts: impl Fn(&Event) -> Option<String> + 'static) -> Self {
        self.texts = Some(Box::new(texts));
        self
    }

    /// The writer, when the operation has ended.
    pub fn into_output(self) -> W {
        self.output
    }

    /// Writes `event`'s line. A panel that closed its end reads nothing more: the operation still
    /// goes on to its end, so that what it sent is removed, and no line is written after that.
    fn write(&mut self, event: &Event) {
        if self.closed {
            return;
        }
        let text = self.texts.as_ref().and_then(|texts| texts(event));
        let line = event.json_line_with(text.as_deref());
        let written = writeln!(self.output, "{line}").and_then(|()| self.output.flush());
        self.closed = written.is_err();
    }

    /// The answer on the input's next line. A question that the panel did not get has no answer,
    /// whatever the input holds.
    fn answer(&mut self) -> Option<Answer> {
        if self.closed {
            return None;
        }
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
