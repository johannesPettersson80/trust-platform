//! Match explicitly normalized review messages. Never infer the producer's
//! column convention or transfer a parent's location to a child (53 §8).

use serde::{Deserialize, Serialize};

use super::Review;
use crate::draft::Gap;
use crate::origins::Origin;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub review_sha256: String,
    pub messages: Vec<Message>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub diagnostic: Diagnostic,
    #[serde(default)]
    pub children: Vec<Self>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Diagnostic {
    pub stage: Stage,
    pub severity: String,
    pub text: String,
    pub object: Option<String>,
    pub path: Option<String>,
    pub position: Option<Position>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    SourceGeneration,
    Import,
    Compile,
    SimulatorLoad,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "unit", rename_all = "snake_case", deny_unknown_fields)]
pub enum Position {
    Byte { offset: usize },
    Utf16 { line: usize, column: usize },
}

#[derive(Debug, Serialize)]
pub struct Mapped<'a> {
    pub review_sha256: &'a str,
    pub diagnostic: &'a Diagnostic,
    pub origin: Option<&'a Origin>,
    pub children: Vec<Self>,
}

impl Review<'_> {
    /// Resolve a complete response against this immutable draft.
    ///
    /// # Errors
    /// A stale review ID, unknown document or conflicting object invalidates the response.
    pub fn map<'a>(&'a self, reply: &'a Reply) -> Result<Vec<Mapped<'a>>, Gap> {
        if reply.review_sha256 != self.identity() {
            return Err(Gap {
                object: "review".into(),
                reason: "stale_review",
            });
        }
        reply
            .messages
            .iter()
            .map(|message| self.resolve(message))
            .collect()
    }

    fn resolve<'a>(&'a self, message: &'a Message) -> Result<Mapped<'a>, Gap> {
        let diagnostic = &message.diagnostic;
        let origin = if let Some(path) = &diagnostic.path {
            let mismatch = || Gap {
                object: path.clone(),
                reason: "document_mismatch",
            };
            let document = self
                .draft()
                .documents
                .iter()
                .find(|doc| doc.path == *path)
                .ok_or_else(mismatch)?;
            if diagnostic
                .object
                .as_ref()
                .is_some_and(|id| id != &document.object)
            {
                return Err(mismatch());
            }
            let byte = match diagnostic.position {
                Some(Position::Byte { offset }) => Some(offset),
                Some(Position::Utf16 { line, column }) => document.byte_at_utf16(line, column),
                None => None,
            };
            byte.and_then(|b| document.origin_at(b))
        } else {
            None
        };
        let children = message
            .children
            .iter()
            .map(|child| self.resolve(child))
            .collect::<Result<_, _>>()?;
        Ok(Mapped {
            review_sha256: self.identity(),
            diagnostic,
            origin,
            children,
        })
    }
}
