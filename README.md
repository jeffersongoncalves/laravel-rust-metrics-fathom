![Laravel Rust Metrics Fathom](banners/laravel-rust-metrics-fathom.png)

# Laravel Rust Metrics Fathom

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-metrics-fathom?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-metrics-fathom/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-metrics-fathom/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-metrics-fathom/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-metrics-fathom?style=flat-square)](LICENSE.md)

[Fathom Analytics](https://usefathom.com) API client for [Laravel for Rust](https://laravel.com/rust). Read the account, manage sites, events and milestones, run aggregations and fetch current visitors.

The credentials are stored in the database with [laravel-rust-settings](https://github.com/jeffersongoncalves/laravel-rust-settings), in the same rows as the PHP package (group `metrics-fathom`).

Rust port of [jeffersongoncalves/laravel-metrics-fathom](https://github.com/jeffersongoncalves/laravel-metrics-fathom).

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.

> Looking for the tracking script instead? Use [laravel-rust-fathom](https://github.com/jeffersongoncalves/laravel-rust-fathom).

## Installation

```toml
[dependencies]
jeffersongoncalves-laravel-rust-metrics-fathom = "0.1"
jeffersongoncalves-laravel-rust-settings = "0.1"
```

```rust
use laravel_rust_metrics_fathom::MetricsFathomServiceProvider;
use laravel_rust_settings::SettingsServiceProvider;

providers.add(SettingsServiceProvider);
providers.add(MetricsFathomServiceProvider);
```

## Configuration

| Setting | Env fallback | Default |
|---|---|---|
| `api_token` | `FATHOM_API_TOKEN` | |
| `site_id` | `FATHOM_SITE_ID` | |
| `base_url` | `FATHOM_BASE_URL` | `https://api.usefathom.com/v1` |
| `timezone` | `FATHOM_TIMEZONE` | `UTC` |

An empty setting uses its env var, like the PHP settings migration that seeds them from `.env`. Change them with `laravel_rust_settings::save(&FathomSettings { .. })`.

## Usage

```rust
use laravel_rust_metrics_fathom::{AggregationQuery, Cursor, Fathom, aggregate, field};

let fathom = Fathom::from_settings().await?;

let rows = fathom
    .aggregate(
        &fathom
            .query()
            .aggregate(&[aggregate::VISITS, aggregate::PAGEVIEWS])
            .group_by_field(field::PATHNAME)
            .sort_by(aggregate::VISITS, "desc")
            .between("2026-01-01 00:00:00", "2026-01-31 23:59:59")
            .filter(field::COUNTRY_CODE, "is", "BR")
            .limit(10),
    )
    .await?;

let events = AggregationQuery::events().for_event("signup").aggregate(&[aggregate::CONVERSIONS]);
fathom.aggregate(&events).await?;

fathom.current_visitors(None, true).await?.total;
fathom.sites(&Cursor::default()).await?; // Page { data, has_more }
fathom.create_event("Signup", None).await?;
```

`None` as the site uses the `site_id` setting. Sites: `sites`, `site_details`, `create_site`, `update_site`, `delete_site`, `wipe_site`. Events: `events`, `event`, `create_event`, `update_event`, `delete_event`, `wipe_event`. Milestones: `milestones`, `milestone`, `create_milestone`, `update_milestone`, `delete_milestone`. Plus `account`, and raw `get`/`post`/`delete`.

## Errors

Calls return `Result<T, FathomError>`: `MissingToken`, `InvalidToken` (401), `RateLimited` (429), `Api { status, message }` and `Http`.

## Testing

```bash
cargo test
```

## License

The MIT License (MIT). See [LICENSE](LICENSE.md).
