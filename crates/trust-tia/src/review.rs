//! Offline review identity. The private payload can only be built from one
//! application and its draft. It carries no authority to open a target.

mod directory;
mod messages;
mod publish;

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::draft::{render, Draft, Gap};
use crate::{Application, Deployment};

pub use messages::{Diagnostic, Mapped, Message, Position, Reply, Stage};

#[derive(Debug, Serialize)]
pub struct Review<'a> {
    review_sha256: String,
    payload: Payload<'a>,
}

#[derive(Debug, Serialize)]
struct Payload<'a> {
    format: &'static str,
    generator: &'static str,
    application: &'a Application,
    deployment: &'a Deployment,
    documents: Vec<Entry>,
    draft: Draft<'a>,
}

#[derive(Debug, Serialize)]
struct Entry {
    path: String,
    object: String,
    sha256: String,
}

impl<'a> Review<'a> {
    /// Prepare a reproducible offline review in dependency order (53 §8).
    ///
    /// # Errors
    /// Returns the first unsupported mapping or a serialization error.
    pub fn new(application: &'a Application, deployment: &'a Deployment) -> Result<Self, Gap> {
        let draft = render(application, deployment)?;
        let documents = draft
            .documents
            .iter()
            .map(|doc| Entry {
                path: doc.path.clone(),
                object: doc.object.clone(),
                sha256: hex::encode(Sha256::digest(doc.text.as_bytes())),
            })
            .collect();
        let payload = Payload {
            format: "trust-tia-review-1",
            generator: env!("CARGO_PKG_VERSION"),
            application,
            deployment,
            documents,
            draft,
        };
        let bytes = serde_json::to_vec(&payload).map_err(|_| Gap {
            object: "review".into(),
            reason: "invalid_review",
        })?;
        Ok(Self {
            review_sha256: hex::encode(Sha256::digest(bytes)),
            payload,
        })
    }

    #[must_use]
    pub fn identity(&self) -> &str {
        &self.review_sha256
    }

    #[must_use]
    pub fn draft(&self) -> &Draft<'a> {
        &self.payload.draft
    }
}
