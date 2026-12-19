//! Offline fixture reader. A saved preview is not authenticated. This example
//! prints only an unqualified draft and never opens an engineering project.

use serde::Deserialize;
use trust_tia::{draft, Application, Deployment};

#[derive(Deserialize)]
struct Preview {
    application: Application,
    deployment: Deployment,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let preview: Preview = serde_json::from_reader(std::io::stdin().lock())?;
    let draft = draft::render(&preview.application, &preview.deployment)
        .map_err(|gap| format!("{} at {}", gap.reason, gap.object))?;
    serde_json::to_writer_pretty(std::io::stdout().lock(), &draft)?;
    Ok(())
}
