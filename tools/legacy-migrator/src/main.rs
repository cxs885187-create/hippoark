use std::path::PathBuf;

use anyhow::{bail, Context};
use legacy_migrator::{migrate_legacy_poc, write_reports, InMemoryTarget};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let legacy_db = args.next().map(PathBuf::from);
    let output_dir = args.next().map(PathBuf::from);

    let (Some(legacy_db), Some(output_dir)) = (legacy_db, output_dir) else {
        bail!("usage: legacy-migrator <legacy-poc.db> <output-dir>");
    };

    let mut target = InMemoryTarget::default();
    let report = migrate_legacy_poc(&legacy_db, &mut target)
        .with_context(|| format!("failed to migrate {}", legacy_db.display()))?;
    let files = write_reports(&report, &output_dir)
        .with_context(|| format!("failed to write reports in {}", output_dir.display()))?;

    println!("json report: {}", files.json_path.display());
    println!("markdown report: {}", files.markdown_path.display());
    println!("blocking issues: {}", report.blocking_issue_count());

    if report.blocking_issue_count() > 0 {
        std::process::exit(1);
    }

    Ok(())
}
