//! The catalog that the canvas holds (specification 25 §5.14): the `comm.schema` answer that it
//! sends with each round, which takes the words of the picker and the forms that it lacks from
//! the tool's own catalog, as the panel's does. The add picker groups it, and the inspector's
//! settings summaries read it.

use std::sync::OnceLock;

use serde_json::Value;
use trust_runtime::control::offline_comm_schema_json;

use crate::panes::forms::Catalog;

/// The catalog of the `comm.schema` answer `schema`; `None` while the canvas holds none.
pub(super) fn of(schema: Option<&Value>) -> Option<Catalog> {
    Catalog::served_with_words_of(schema?, own())
}

/// The tool's own catalog, which needs no runtime and is read once.
fn own() -> Option<&'static Catalog> {
    static OWN: OnceLock<Option<Catalog>> = OnceLock::new();
    OWN.get_or_init(|| {
        offline_comm_schema_json(None)
            .ok()
            .as_ref()
            .and_then(Catalog::parse)
    })
    .as_ref()
}
