//! The chips of truST's chip files (specification 34, TARGET-03): a runtime whose `status`
//! reports a chip's name as its platform (decision O5) is the truST firmware of that chip, and
//! its host is a chip (specification 25 §5.12).

use std::sync::OnceLock;

use trust_chips::{Catalog, ChipFile};

use crate::inputs::Facts;
use crate::texts::graph as texts;

/// The chip files that this build embeds, read once.
fn catalog() -> Option<&'static Catalog> {
    static CATALOG: OnceLock<Option<Catalog>> = OnceLock::new();
    CATALOG.get_or_init(|| Catalog::embedded().ok()).as_ref()
}

/// The manufacturer's name of the chip that `platform` names, such as `STM32U5A9` for
/// `stm32u5a9`; `None` for the platform of a computer.
pub(crate) fn model(platform: &str) -> Option<String> {
    catalog()?
        .chip(platform.trim())
        .map(|chip| chip.identity.model.clone())
}

/// What the chip that answers at `endpoint` is called: its model, or `Chip` where nobody knows which one it
/// is. `None` for a computer.
pub(crate) fn at(endpoint: &str, facts: &Facts) -> Option<String> {
    let name = facts.chips.get(endpoint.trim())?;
    let model = name.as_deref().and_then(model);
    Some(model.unwrap_or_else(|| texts::KIND_CHIP.to_owned()))
}

/// Every chip of the chip files, in the catalog's order: the `Runtimes` group of `+ Add` offers
/// truST for each (specification 25 §5.14).
pub(crate) fn all() -> &'static [ChipFile] {
    catalog().map(Catalog::chips).unwrap_or_default()
}

/// Whether truST's firmware can be installed on `chip` from here: its chip file says how the installer
/// tells the chip which firmware to start (specification 34, TARGET-04).
pub(crate) fn installable(chip: &ChipFile) -> bool {
    chip.layout.firmware_select.is_some()
}
