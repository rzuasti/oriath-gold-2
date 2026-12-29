// Ported from Kalandra priceService/price_service/service.py @ 32381f70 (AGPL-3.0).
//! One run: the league's price file, then `index.json`.

use std::io;
use std::path::Path;
use std::time::SystemTime;

use og_core::files::write_atomic;
use og_core::prices::{Category, Document, Overview, PriceFile, PriceFileError, league_file_name};
use og_core::trade::transport::Transport;
use serde::Serialize;

use crate::ninja::{FetchError, NinjaClient, Pause};
use crate::transform::{self, TransformError};

/// The category whose exchange response gives the file's rates.
const CORE_CATEGORY: &str = "Currency";
const INDEX_FILE: &str = "index.json";

/// Why a run wrote nothing new.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error(transparent)]
    FileName(#[from] PriceFileError),
    #[error("{0}")]
    Fetch(FetchError),
    #[error("{category}: {source}")]
    Transform {
        category: &'static str,
        source: TransformError,
    },
    #[error("no {CORE_CATEGORY} category to take exchange rates from")]
    NoCore,
    #[error("the app would refuse the file: {0}")]
    Unusable(PriceFileError),
    #[error("no {CORE_CATEGORY} prices")]
    NoPrices,
    #[error("writing {name}: {source}")]
    Write { name: String, source: io::Error },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Index {
    pub generated_at: String,
    pub leagues: Vec<IndexEntry>,
    /// Always empty: with one league, a failure fails the run and the index is not written.
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IndexEntry {
    pub id: String,
    pub file: String,
}

/// Writes the league's price file and then `index.json`; on any error the old files stay.
pub async fn run<T: Transport, P: Pause>(
    client: &mut NinjaClient<T, P>,
    categories: &[Category],
    league: &str,
    output: &Path,
    now: SystemTime,
) -> Result<Index, RunError> {
    let file = league_file_name(league)?;
    let document = build_league(client, categories, league).await?;
    // Plain structs with string keys always serialize.
    let body = serde_json::to_vec(&document).expect("a price file serializes");
    write(output, &file, &body)?;
    let index = Index {
        generated_at: humantime::format_rfc3339_seconds(now).to_string(),
        leagues: vec![IndexEntry {
            id: league.to_owned(),
            file,
        }],
        failed: Vec::new(),
    };
    let body = serde_json::to_vec_pretty(&index).expect("the index serializes");
    write(output, INDEX_FILE, &body)?;
    tracing::info!(league, file = index.leagues[0].file, "price file written");
    Ok(index)
}

fn write(output: &Path, name: &str, body: &[u8]) -> Result<(), RunError> {
    write_atomic(&output.join(name), body).map_err(|source| RunError::Write {
        name: name.to_owned(),
        source,
    })
}

/// One league's price file, with the rates from its Currency overview. A file the app would refuse, or one
/// without currency prices, is an error: it must not replace the last good one.
pub async fn build_league<T: Transport, P: Pause>(
    client: &mut NinjaClient<T, P>,
    categories: &[Category],
    league: &str,
) -> Result<Document, RunError> {
    let mut core = None;
    let mut overviews = Vec::new();
    for category in categories {
        let response = client
            .overview(league, category)
            .await
            .map_err(RunError::Fetch)?;
        let in_category = |source| RunError::Transform {
            category: category.kind,
            source,
        };
        if category.exchange && category.kind == CORE_CATEGORY {
            core = Some(transform::core(&response).map_err(in_category)?);
        }
        let lines = if category.exchange {
            transform::exchange_lines(&response)
        } else {
            transform::stash_lines(&response)
        }
        .map_err(in_category)?;
        overviews.push(Overview {
            kind: category.kind.to_owned(),
            lines,
        });
    }
    let document = Document {
        core: core.ok_or(RunError::NoCore)?,
        item_overviews: overviews,
    };
    PriceFile::from_document(document.clone()).map_err(RunError::Unusable)?;
    let priced = |overview: &Overview| overview.kind == CORE_CATEGORY && !overview.lines.is_empty();
    if !document.item_overviews.iter().any(priced) {
        return Err(RunError::NoPrices);
    }
    Ok(document)
}

#[cfg(test)]
mod tests {
    // Ported from Kalandra priceService/tests/test_service.py @ 32381f70 (AGPL-3.0).
    use std::fs;
    use std::time::Duration;

    use og_core::prices::CATEGORIES;
    use serde_json::{Value, json};

    use super::*;
    use crate::ninja::fake::{FakeNinja, Recorded, Reply, fixture, ok, recorded_routes, reply};

    /// 2026-10-18T12:00:00Z.
    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_792_324_800)
    }

    fn categories() -> Vec<Category> {
        ["Currency", "UniqueWeapons", "PrecursorTablets"]
            .iter()
            .map(|kind| *CATEGORIES.iter().find(|c| c.kind == *kind).unwrap())
            .collect()
    }

    fn json_reply(value: &Value) -> Reply {
        ok(&value.to_string())
    }

    fn client(fake: &FakeNinja) -> NinjaClient<FakeNinja, Recorded> {
        NinjaClient::new(fake.clone(), Recorded::default())
    }

    fn price_file() -> Document {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/price_file.json"
        );
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    fn files(dir: &Path) -> Vec<(String, String)> {
        let mut files: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| {
                let path = e.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                (name, fs::read_to_string(&path).unwrap())
            })
            .collect();
        files.sort();
        files
    }

    fn names(dir: &Path) -> Vec<String> {
        files(dir).into_iter().map(|(name, _)| name).collect()
    }

    #[tokio::test]
    async fn matches_the_price_file_the_app_tests_read() {
        let fake = recorded_routes(FakeNinja::default());
        let document = build_league(&mut client(&fake), &categories(), "Runes of Aldur")
            .await
            .unwrap();
        assert_eq!(document, price_file());
    }

    #[tokio::test]
    async fn names_a_currency_core_without_a_divine_rate() {
        let mut response: Value =
            serde_json::from_str(&fixture("hardcore_exchange_currency.json")).unwrap();
        response["core"]["rates"]
            .as_object_mut()
            .unwrap()
            .remove("divine");
        let fake = recorded_routes(
            FakeNinja::default().route("type=Currency", vec![json_reply(&response)]),
        );
        let error = build_league(&mut client(&fake), &categories(), "HC Runes of Aldur")
            .await
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Currency: exchange core in exalted has no divine rate"
        );
    }

    #[tokio::test]
    async fn an_answer_without_prices_or_rates_is_an_error() {
        let currency: Value = serde_json::from_str(&fixture("exchange_currency.json")).unwrap();
        let mut no_lines = currency.clone();
        no_lines.as_object_mut().unwrap().remove("lines");
        let mut no_rates = currency;
        for rate in no_rates["core"]["rates"]
            .as_object_mut()
            .unwrap()
            .values_mut()
        {
            *rate = json!(0);
        }
        for (response, expected) in [
            (no_lines, "no Currency prices"),
            (no_rates, "the app would refuse the file"),
        ] {
            let fake = recorded_routes(
                FakeNinja::default().route("type=Currency", vec![json_reply(&response)]),
            );
            let error = build_league(&mut client(&fake), &categories(), "Runes of Aldur")
                .await
                .unwrap_err();
            assert!(error.to_string().starts_with(expected), "{error}");
        }
    }

    #[tokio::test]
    async fn needs_a_currency_category_for_the_exchange_rates() {
        let fake = recorded_routes(FakeNinja::default());
        let error = build_league(&mut client(&fake), &categories()[1..], "Runes of Aldur")
            .await
            .unwrap_err();
        assert!(matches!(error, RunError::NoCore));
        assert_eq!(
            CATEGORIES
                .iter()
                .filter(|c| c.exchange && c.kind == CORE_CATEGORY)
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn writes_the_league_file_and_an_index() {
        let dir = tempfile::tempdir().unwrap();
        let fake = recorded_routes(FakeNinja::default());
        let index = run(
            &mut client(&fake),
            &categories(),
            "Runes of Aldur",
            dir.path(),
            now(),
        )
        .await
        .unwrap();
        assert_eq!(names(dir.path()), ["index.json", "runesofaldur.json"]);
        let written: Value =
            serde_json::from_slice(&fs::read(dir.path().join("index.json")).unwrap()).unwrap();
        assert_eq!(
            written,
            json!({
                "generatedAt": "2026-10-18T12:00:00Z",
                "leagues": [{"id": "Runes of Aldur", "file": "runesofaldur.json"}],
                "failed": [],
            })
        );
        assert_eq!(index.generated_at, "2026-10-18T12:00:00Z");
        let file: Document =
            serde_json::from_slice(&fs::read(dir.path().join("runesofaldur.json")).unwrap())
                .unwrap();
        assert_eq!(file, price_file());
    }

    #[tokio::test]
    async fn keeps_the_old_files_when_the_league_fails() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("standard.json"), "old").unwrap();
        fs::write(dir.path().join("index.json"), "old index").unwrap();
        let fake = recorded_routes(
            FakeNinja::default().route("type=Currency", vec![reply(503, &[], b"")]),
        );
        let error = run(
            &mut client(&fake),
            &categories(),
            "Standard",
            dir.path(),
            now(),
        )
        .await
        .unwrap_err();
        assert!(!matches!(error, RunError::Write { .. }), "{error}");
        assert_eq!(
            files(dir.path()),
            [
                ("index.json".into(), "old index".into()),
                ("standard.json".into(), "old".into())
            ]
        );
    }

    #[tokio::test]
    async fn refuses_a_league_without_a_file_name_before_any_request() {
        for league in ["///", "Index", "IN-DEX"] {
            let dir = tempfile::tempdir().unwrap();
            let fake = recorded_routes(FakeNinja::default());
            let error = run(&mut client(&fake), &categories(), league, dir.path(), now())
                .await
                .unwrap_err();
            assert!(matches!(error, RunError::FileName(_)), "{league}");
            assert!(fake.urls().is_empty(), "{league}");
            assert!(names(dir.path()).is_empty(), "{league}");
        }
    }

    #[tokio::test]
    async fn a_429_stops_the_run_and_keeps_the_last_files() {
        let dir = tempfile::tempdir().unwrap();
        let fake = recorded_routes(FakeNinja::default());
        run(
            &mut client(&fake),
            &categories(),
            "Runes of Aldur",
            dir.path(),
            now(),
        )
        .await
        .unwrap();
        let written = files(dir.path());
        let limited = FakeNinja::default().route("type=UniqueWeapons", vec![reply(429, &[], b"")]);
        let limited = recorded_routes(limited);
        let error = run(
            &mut client(&limited),
            &categories(),
            "Runes of Aldur",
            dir.path(),
            now(),
        )
        .await
        .unwrap_err();
        assert!(matches!(
            error,
            RunError::Fetch(FetchError::RateLimited { .. })
        ));
        assert_eq!(limited.urls().len(), 2);
        assert_eq!(files(dir.path()), written);
    }

    #[tokio::test]
    async fn keeps_the_old_file_of_a_league_with_a_category_it_cannot_convert() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("bad.json"), "old").unwrap();
        let in_chaos = json!({"core": {"primary": "chaos", "rates": {}}, "lines": [{"name": "Rune", "primaryValue": 1}]});
        let fake = recorded_routes(
            FakeNinja::default().route("type=UniqueWeapons", vec![json_reply(&in_chaos)]),
        );
        let error = run(&mut client(&fake), &categories(), "Bad", dir.path(), now())
            .await
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "UniqueWeapons: core in chaos has no divine rate to convert its lines"
        );
        assert_eq!(files(dir.path()), [("bad.json".into(), "old".into())]);
    }

    #[tokio::test]
    async fn fails_a_league_whose_values_the_file_cannot_hold() {
        let currency = fixture("exchange_currency.json");
        let nan = currency.replacen("\"primaryValue\": ", "\"primaryValue\": NaN, \"x\": ", 1);
        let surrogate = currency.replacen("\"name\": \"", "\"name\": \"\\ud800", 1);
        let in_chaos = |value: &str| {
            format!(
                r#"{{"core": {{"primary": "chaos", "rates": {{"divine": 10}}}}, "lines": [{{"name": "Rune", "primaryValue": {value}}}]}}"#
            )
        };
        let cases = [
            ("type=Currency", nan),
            ("type=Currency", surrogate),
            ("type=UniqueWeapons", in_chaos("1e308")),
            (
                "type=UniqueWeapons",
                in_chaos(&format!("1{}", "0".repeat(400))),
            ),
        ];
        for (fragment, body) in cases {
            let dir = tempfile::tempdir().unwrap();
            let fake = recorded_routes(FakeNinja::default().route(fragment, vec![ok(&body)]));
            let error = run(&mut client(&fake), &categories(), "Bad", dir.path(), now())
                .await
                .unwrap_err();
            assert!(!matches!(error, RunError::Write { .. }), "{error}");
            assert!(names(dir.path()).is_empty(), "{fragment}");
        }
    }

    #[tokio::test]
    async fn a_failed_write_fails_the_run() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("file");
        fs::write(&output, "not a folder").unwrap();
        let fake = recorded_routes(FakeNinja::default());
        let error = run(
            &mut client(&fake),
            &categories(),
            "Standard",
            &output,
            now(),
        )
        .await
        .unwrap_err();
        assert!(matches!(error, RunError::Write { .. }), "{error}");
    }
}
