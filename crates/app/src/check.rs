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
use crate::dirs::Dirs;
use crate::pricer::{CheckError, Found, Mode, Pricer, load_prices};
use crate::record::Recorder;

pub fn run(file: Option<&Path>, record: Option<PathBuf>) -> Result<(), CheckError> {
    let config = Config::load()?;
    let text = crate::parse::read_input(file)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let transport = HttpTransport::new().map_err(TradeError::from)?;
    let dirs = Dirs::from_xdg()?;
    let output = runtime.block_on(async {
        let prices = load_prices(&config, &dirs).await?;
        match record {
            Some(dir) => {
                let transport = Recorder::new(transport, dir);
                check(transport, &config, &dirs, &text, prices).await
            }
            None => check(transport, &config, &dirs, &text, prices).await,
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
    dirs: &Dirs,
    text: &str,
    prices: Option<crate::prices::Loaded>,
) -> Result<Value, CheckError> {
    let pricer = Pricer::new(transport, config, prices, dirs).await?;
    let checked = pricer.check(text)?;
    let preset = checked.presets.active();
    let stats: Vec<_> = preset.stats.iter().map(stat_summary).collect();
    let searched = json!({ "preset": preset.kind, "item": preset.item, "stats": stats });
    let price_file = pricer
        .price_age(SystemTime::now())
        .map(|age| json!({ "age_seconds": age.as_secs() }));
    let found = pricer
        .search(text, &preset.item, &preset.stats, Mode::Now)
        .await?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::SessionFile;
    use crate::test_support::{Recorded, config, dirs, game, price_file, session};

    fn site() -> Recorded {
        Recorded::new(&[
            ("data/leagues", &["leagues"]),
            ("/search/", &["search-rare-helmet-filters"]),
            ("/fetch/", &["fetch-rare-helmet-1", "fetch-rare-helmet-2"]),
            ("/exchange/", &["exchange-artificers-orb"]),
        ])
    }

    #[tokio::test]
    async fn prints_the_item_its_filters_and_what_the_search_found() {
        let (site, dirs) = (site(), dirs());
        let prices = Some(price_file());
        let output = check(&site, &config(true), &dirs, &game("rare"), prices)
            .await
            .unwrap();
        assert_eq!(output["league"], "Conquerors of Wraeclast");
        assert_eq!(output["item"]["ref_name"], "Kamasan Tiara");
        assert!(output["prices"]["age_seconds"].is_u64());
        assert_eq!(output["filters"]["preset"], "default");
        let stats = output["filters"]["stats"].as_array().unwrap();
        let summarized = |stat: &Value| stat["on"].is_boolean() && stat["text"].is_string();
        assert!(!stats.is_empty() && stats.iter().all(summarized));
        assert!(output["search"]["query"].is_object());
        let outcome = &output["outcome"];
        assert_eq!(outcome["total"], 5901);
        assert!(!outcome["rows"].as_array().unwrap().is_empty());
        assert!(outcome["estimate"]["price"].is_number());
        assert!(outcome["not_fetched"].is_u64());
    }

    #[tokio::test]
    async fn a_stackable_prints_the_exchange() {
        let (site, dirs) = (site(), dirs());
        SessionFile::new(&dirs.state).save(&session()).unwrap();
        let output = check(&site, &config(true), &dirs, &game("currency"), None)
            .await
            .unwrap();
        assert!(output["prices"].is_null() && output["reference"].is_null());
        assert!(output["exchange"].is_object() && output["search"].is_null());
        assert!(
            !output["outcome"]["currencies"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn text_that_is_no_item_is_an_error() {
        let (site, dirs) = (site(), dirs());
        let checked = check(&site, &config(true), &dirs, "hello", None).await;
        assert!(matches!(checked, Err(CheckError::Parse(_))));
        assert!(site.sent.lock().unwrap().is_empty());
    }
}
