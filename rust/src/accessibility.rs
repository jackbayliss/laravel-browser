//! The accessibility checker that Pest uses too (github.com/dequelabs/axe-core). Like the driver,
//! it's downloaded the first time it's needed, and only if it's exactly this file.

use crate::driver::{cache, download};

const VERSION: &str = "4.14.1";
const CHECKSUM: &str = "29348999450cdf2849a8e70b7912fc2da85a849da39c0d0d5394f51d4a9ed95c";

pub(crate) const CHECK: &str = "axe.run(document).then((results) => results.violations
    .filter((violation) => ['critical', 'serious'].includes(violation.impact))
    .map((violation) => violation.help + ' (' + violation.nodes[0].target.join(' ') + ')'))";

pub(crate) async fn script() -> Result<String, String> {
    let path = cache().join(format!("axe-{VERSION}.min.js"));

    if !path.is_file() {
        let url = format!("https://cdn.jsdelivr.net/npm/axe-core@{VERSION}/axe.min.js");

        download(&url, &path, CHECKSUM)
            .await
            .map_err(|error| format!("couldn't download the accessibility checker from {url}: {error}"))?;
    }

    std::fs::read_to_string(&path).map_err(|error| error.to_string())
}
