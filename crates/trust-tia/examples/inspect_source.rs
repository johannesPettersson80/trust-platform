//! Offline fixture reader. A saved preview is not authenticated. This example
//! prepares only an unqualified draft and never opens an engineering project.

use serde::Deserialize;
use trust_tia::{review::Review, Application, Deployment};

#[derive(Deserialize)]
struct Preview {
    application: Application,
    deployment: Deployment,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let preview: Preview = serde_json::from_reader(std::io::stdin().lock())?;
    let review = Review::new(&preview.application, &preview.deployment)
        .map_err(|gap| format!("{} at {}", gap.reason, gap.object))?;
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => serde_json::to_writer_pretty(std::io::stdout().lock(), &review)?,
        [option, path] if option == "--messages" => {
            let reply = serde_json::from_reader(std::fs::File::open(path)?)?;
            let messages = review
                .map(&reply)
                .map_err(|gap| format!("{} at {}", gap.reason, gap.object))?;
            serde_json::to_writer_pretty(std::io::stdout().lock(), &messages)?;
        }
        [project, directory] => {
            let path = review.publish(project.as_ref(), directory.as_ref())?;
            println!(
                "Unqualified review {} {}",
                review.identity(),
                path.display()
            );
        }
        _ => {
            return Err(
                "usage: inspect_source [PROJECT OUTPUT_DIRECTORY | --messages FILE] < preview.json"
                    .into(),
            )
        }
    }
    Ok(())
}
