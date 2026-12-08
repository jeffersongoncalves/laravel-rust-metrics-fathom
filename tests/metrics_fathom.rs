use laravel::config::Env;
use laravel::http::client;
use laravel::testing::prelude::*;
use laravel_rust_metrics_fathom::{
    AggregationQuery, Cursor, Fathom, FathomError, FathomSettings, aggregate, field,
};
use serde_json::json;

fn settings() -> FathomSettings {
    FathomSettings {
        api_token: "token".into(),
        site_id: "ABCDE".into(),
        ..FathomSettings::default()
    }
}

fn app() -> Application {
    Application::configure()
        .replace_env(Env::default())
        .create()
}

#[test]
fn builds_the_aggregation_query() {
    let query = AggregationQuery::pageviews()
        .aggregate(&[aggregate::VISITS, aggregate::PAGEVIEWS])
        .group_by_field(field::PATHNAME)
        .sort_by(aggregate::VISITS, "desc")
        .between("2026-01-01 00:00:00", "2026-01-31 23:59:59")
        .limit(5)
        .filter(field::COUNTRY_CODE, "is", "BR")
        .to_query(&settings());
    assert_eq!(query[0], ("entity", "pageview".to_owned()));
    assert_eq!(query[1], ("entity_id", "ABCDE".to_owned()));
    assert!(query.contains(&("aggregates", "visits,pageviews".to_owned())));
    assert!(query.contains(&("sort_by", "visits:desc".to_owned())));
    assert!(query.contains(&("timezone", "UTC".to_owned())));
    assert!(query.contains(&("limit", "5".to_owned())));
    let filters = &query.iter().find(|(key, _)| *key == "filters").unwrap().1;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(filters).unwrap(),
        json!([{"property": "country_code", "operator": "is", "value": "BR"}])
    );

    let events = AggregationQuery::events()
        .for_site("XYZ")
        .for_event("signup")
        .to_query(&settings());
    assert_eq!(events[0], ("entity", "event".to_owned()));
    assert!(events.contains(&("site_id", "XYZ".to_owned())));
    assert!(events.contains(&("entity_name", "signup".to_owned())));
}

#[tokio::test]
async fn lists_sites_and_aggregates() {
    app()
        .scope(async || {
            let http = client::fake().with(
                "*",
                json!({"data": [{"id": "ABCDE", "name": "Acme", "sharing": "private"}], "has_more": true}),
            );
            let fathom = Fathom::new(settings());
            let page = fathom.sites(&Cursor::default()).await.unwrap();
            assert!(page.has_more);
            assert_eq!(page.data[0].name, "Acme");
            assert_eq!(page.data[0].sharing, "private");

            fathom
                .aggregate(&AggregationQuery::pageviews().aggregate(&[aggregate::UNIQUES]))
                .await
                .unwrap();

            let sent = http.sent();
            assert!(sent[0].url().contains("/v1/sites?limit=10"));
            assert_eq!(sent[0].header("authorization"), Some("Bearer token"));
            assert!(sent[1].url().contains("/v1/aggregations?entity=pageview&entity_id=ABCDE"));
        })
        .await;
}

#[tokio::test]
async fn current_visitors_and_errors() {
    app()
        .scope(async || {
            let _http =
                client::fake().with("*", json!({"total": 4, "content": [], "referrers": []}));
            let visitors = Fathom::new(settings())
                .current_visitors(None, true)
                .await
                .unwrap();
            assert_eq!(visitors.total, 4);

            let _http = client::fake().with("*", client::response().status(401).json(json!({})));
            assert!(matches!(
                Fathom::new(settings()).account().await,
                Err(FathomError::InvalidToken)
            ));

            let _http = client::fake().with(
                "*",
                client::response()
                    .status(400)
                    .json(json!({"error": "bad site"})),
            );
            let error = Fathom::new(settings())
                .site_details(None)
                .await
                .unwrap_err();
            assert_eq!(error.to_string(), "Fathom API error (400): bad site");

            assert!(matches!(
                Fathom::default().account().await,
                Err(FathomError::MissingToken)
            ));
        })
        .await;
}
