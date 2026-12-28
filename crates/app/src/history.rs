//! The check log: one JSON line per price check and per search, with what it takes to replay one that went wrong.
//!
//! It stays on this machine. Other players' account names are replaced before writing.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::PathBuf;
use std::time::SystemTime;

use og_core::filters::{ItemFilters, StatFilter};
use og_core::prices::Rates;
use serde_json::{Value, json};

use crate::check::stat_summary;
use crate::pricer::{CheckError, Checked, Found};

/// A log is moved to `<name>.old.jsonl` at this size, replacing the one before: about 1,500 searched checks.
const MAX_BYTES: u64 = 10 * 1024 * 1024;

pub struct History {
    path: PathBuf,
    max_bytes: u64,
}

impl History {
    /// Logs to `checks.jsonl` in this folder.
    pub fn new(dir: PathBuf) -> Self {
        Self::named(dir, "checks.jsonl")
    }

    /// Logs the items of the stash tab to `stash.jsonl` in this folder.
    pub fn of_stash(dir: PathBuf) -> Self {
        Self::named(dir, "stash.jsonl")
    }

    fn named(dir: PathBuf, name: &str) -> Self {
        Self {
            path: dir.join(name),
            max_bytes: MAX_BYTES,
        }
    }

    /// Logs a parsed item, or why it did not parse.
    pub fn checked(
        &self,
        text: &str,
        league: &str,
        rates: Option<Rates>,
        checked: Result<&Checked, &str>,
    ) {
        let mut entry = json!({
            "event": "check",
            "version": env!("CARGO_PKG_VERSION"),
            "league": league,
            "text": text,
            "rates": rates.map(|r| json!({ "exalted": r.exalted, "chaos": r.chaos })),
        });
        match checked {
            Ok(checked) => {
                entry["item"] = json!(checked.item);
                entry["reference"] = json!(checked.reference);
            }
            Err(error) => entry["error"] = json!(error),
        }
        self.write(entry);
    }

    /// Logs a search of the last checked item: its filters, what was sent and what came back.
    pub fn searched(
        &self,
        item: &ItemFilters,
        stats: &[StatFilter],
        found: Result<&Found, &CheckError>,
    ) {
        let stats: Vec<Value> = stats.iter().map(stat_summary).collect();
        let mut entry = json!({ "event": "search", "filters": { "item": item, "stats": stats } });
        match found {
            Ok(Found::Search {
                request,
                outcome,
                estimate,
                quick_sale,
            }) => {
                entry["search"] = json!(request);
                entry["query_id"] = json!(outcome.query_id);
                entry["total"] = json!(outcome.total);
                entry["listings"] = json!(outcome.listings);
                entry["estimate"] = json!(estimate);
                entry["quick_sale"] = json!(quick_sale);
            }
            Ok(Found::Exchange { request, outcome }) => {
                entry["exchange"] = json!(request);
                entry["outcome"] = json!(outcome);
            }
            Err(error) => entry["error"] = json!(error.to_string()),
        }
        scrub(&mut entry, &mut HashMap::new());
        self.write(entry);
    }

    fn write(&self, mut entry: Value) {
        entry["at"] = json!(humantime::format_rfc3339_millis(SystemTime::now()).to_string());
        if let Err(error) = self.append(&entry) {
            tracing::warn!(%error, path = %self.path.display(), "cannot write the check log");
        }
    }

    fn append(&self, entry: &Value) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        if std::fs::metadata(&self.path).is_ok_and(|m| m.len() >= self.max_bytes) {
            std::fs::rename(&self.path, self.path.with_extension("old.jsonl"))?;
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        // One write per line, so lines never mix.
        file.write_all(format!("{entry}\n").as_bytes())
    }
}

/// Replaces every account name with `seller 1`, `seller 2`, …: a replay only needs to tell them apart.
fn scrub(value: &mut Value, sellers: &mut HashMap<String, usize>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                match child {
                    Value::String(name) if key == "account" => {
                        let next = sellers.len() + 1;
                        let seller = *sellers.entry(std::mem::take(name)).or_insert(next);
                        *name = format!("seller {seller}");
                    }
                    child => scrub(child, sellers),
                }
            }
        }
        Value::Array(children) => {
            for child in children {
                scrub(child, sellers);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history(name: &str, max_bytes: u64) -> History {
        let dir = std::env::temp_dir().join(format!("og-history-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        History {
            max_bytes,
            ..History::new(dir)
        }
    }

    fn lines(path: &std::path::Path) -> Vec<Value> {
        let text = std::fs::read_to_string(path).unwrap();
        text.lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn text_that_does_not_parse_is_kept_whole() {
        let history = history("error", MAX_BYTES);
        let text = "Item Class: Rings\nRarity: Odd\n\"quoted\"";
        history.checked(text, "Standard", None, Err("unknown rarity"));
        history.checked(text, "Standard", None, Err("unknown rarity"));
        let lines = lines(&history.path);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["text"], text);
        assert_eq!(lines[0]["error"], "unknown rarity");
        assert!(humantime::parse_rfc3339(lines[0]["at"].as_str().unwrap()).is_ok());
    }

    #[test]
    fn a_full_log_makes_room_and_keeps_one_older() {
        let history = history("full", 1);
        for text in ["first", "second", "third"] {
            history.checked(text, "Standard", None, Err("no item"));
        }
        assert_eq!(lines(&history.path)[0]["text"], "third");
        let old = lines(&history.path.with_extension("old.jsonl"));
        assert_eq!((old.len(), &old[0]["text"]), (1, &json!("second")));
    }
}
