//! `oriath-gold check --json`: a headless price check against the live trade site, run by hand.
//!
//! The active preset's filters are searched as built: what the panel would search before any edit.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use og_core::filters::{StatFilter, Target};
use og_core::trade::client::TradeError;
use og_core::trade::transport::{HttpTransport, Transport};
use serde_json::{Value, json};

use crate::config::Config;
use crate::pricer::{CheckError, Dirs, Found, Pricer, load_prices};
use crate::record::Recorder;

pub fn run(file: Option<&Path>, record: Option<PathBuf>) -> Result<(), CheckError> {
    let config = Config::load()?;
    let text = crate::parse::read_input(file)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let transport = HttpTransport::new().map_err(TradeError::from)?;
    let output = runtime.block_on(async {
        let prices = load_prices(&config).await?;
        match record {
            Some(dir) => check(Recorder::new(transport, dir), &config, &text, prices).await,
            None => check(transport, &config, &text, prices).await,
        }
    })?;
    println!(
        "{}",
        serde_json::to_string_pretty(&output).expect("JSON values serialize")
    );
    Ok(())
}

async fn check<T: Transport>(
    transport: T,
    config: &Config,
    text: &str,
    prices: Option<crate::prices::Loaded>,
) -> Result<Value, CheckError> {
    let pricer = Pricer::new(transport, config, prices, &Dirs::from_xdg()?).await?;
    let checked = pricer.check(text)?;
    let preset = checked.presets.active();
    let stats: Vec<_> = preset.stats.iter().map(stat_summary).collect();
    let searched = json!({ "preset": preset.kind, "item": preset.item, "stats": stats });
    let price_file = pricer
        .price_age(SystemTime::now())
        .map(|age| json!({ "age_seconds": age.as_secs() }));
    let found = pricer.search(text, &preset.item, &preset.stats).await?;
    let mut output = json!({
        "league": pricer.league(),
        "item": checked.item,
        "prices": price_file,
        "reference": checked.reference,
        "filters": searched,
    });
    match found {
        Found::Exchange { request, outcome } => {
            output["exchange"] = json!(request);
            output["outcome"] = json!(outcome);
        }
        Found::Search {
            request,
            outcome,
            estimate,
            quick_sale,
        } => {
            output["search"] = json!(request);
            output["outcome"] = json!({
                "query_id": outcome.query_id,
                "total": outcome.total,
                "inexact": outcome.inexact,
                "not_fetched": outcome.rest.len(),
                "estimate": estimate,
                "quick_sale": quick_sale,
                "rows": outcome.rows,
            });
        }
    }
    Ok(output)
}

/// A stat filter in one line: what it is, whether it is on, and its range.
pub fn stat_summary(filter: &StatFilter) -> serde_json::Value {
    let target = match &filter.search.target {
        Target::Stat(ids) => json!(ids),
        Target::Internal(id) => json!(id),
    };
    json!({
        "on": filter.search.enabled,
        "text": filter.view.text,
        "tag": filter.view.tag,
        "target": target,
        "min": filter.search.min,
        "max": filter.search.max,
        "hidden": filter.view.hidden,
    })
}
