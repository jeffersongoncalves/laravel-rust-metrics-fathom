//! Fathom Analytics API client for Laravel for Rust, with its credentials stored in the
//! database: account, sites, events, milestones, aggregations and current visitors.

use std::fmt;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::client::{self, PendingRequest};
use laravel_rust_settings::Settings;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Aggregates (`Aggregate` enum of the PHP package).
pub mod aggregate {
    pub const VISITS: &str = "visits";
    pub const UNIQUES: &str = "uniques";
    pub const PAGEVIEWS: &str = "pageviews";
    pub const AVG_DURATION: &str = "avg_duration";
    pub const BOUNCE_RATE: &str = "bounce_rate";
    pub const CONVERSIONS: &str = "conversions";
    pub const UNIQUE_CONVERSIONS: &str = "unique_conversions";
    pub const VALUE: &str = "value";
}

/// Field groupings (`FieldGrouping` enum of the PHP package).
pub mod field {
    pub const HOSTNAME: &str = "hostname";
    pub const PATHNAME: &str = "pathname";
    pub const REFERRER_HOSTNAME: &str = "referrer_hostname";
    pub const REFERRER: &str = "referrer";
    pub const BROWSER: &str = "browser";
    pub const BROWSER_VERSION: &str = "browser_version";
    pub const COUNTRY_CODE: &str = "country_code";
    pub const CITY: &str = "city";
    pub const DEVICE_TYPE: &str = "device_type";
    pub const OPERATING_SYSTEM: &str = "operating_system";
    pub const OPERATING_SYSTEM_VERSION: &str = "operating_system_version";
    pub const UTM_SOURCE: &str = "utm_source";
    pub const UTM_MEDIUM: &str = "utm_medium";
    pub const UTM_CAMPAIGN: &str = "utm_campaign";
    pub const UTM_CONTENT: &str = "utm_content";
    pub const UTM_TERM: &str = "utm_term";
}

/// The `metrics-fathom` settings group. Empty values fall back to the `FATHOM_*` env vars
/// read by [`MetricsFathomServiceProvider`] (the PHP migration seeds them from there).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FathomSettings {
    /// `FATHOM_API_TOKEN`.
    pub api_token: String,
    /// Default site. `FATHOM_SITE_ID`.
    pub site_id: String,
    /// `FATHOM_BASE_URL`, default `https://api.usefathom.com/v1`.
    pub base_url: String,
    /// Aggregation timezone. `FATHOM_TIMEZONE`, default `UTC`.
    pub timezone: String,
}

impl Default for FathomSettings {
    fn default() -> Self {
        Self {
            api_token: String::new(),
            site_id: String::new(),
            base_url: "https://api.usefathom.com/v1".into(),
            timezone: "UTC".into(),
        }
    }
}

impl Settings for FathomSettings {
    const GROUP: &'static str = "metrics-fathom";
}

/// A failed call.
#[derive(Debug)]
pub enum FathomError {
    MissingToken,
    /// HTTP 401.
    InvalidToken,
    /// HTTP 429.
    RateLimited,
    Api {
        status: u16,
        message: String,
    },
    Http(client::Error),
}

impl fmt::Display for FathomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingToken => f.write_str(
                "Fathom API token is not configured. Set FATHOM_API_TOKEN or the api_token setting.",
            ),
            Self::InvalidToken => f.write_str("The provided Fathom API token is invalid."),
            Self::RateLimited => f.write_str("Fathom API rate limit exceeded. Try again later."),
            Self::Api { status, message } => write!(f, "Fathom API error ({status}): {message}"),
            Self::Http(error) => write!(f, "Fathom request failed: {error}"),
        }
    }
}

impl std::error::Error for FathomError {}

pub type Result<T> = std::result::Result<T, FathomError>;

fn text(data: &Value, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|key| data[key].as_str())
        .unwrap_or_default()
        .to_owned()
}

fn optional(data: &Value, key: &str) -> Option<String> {
    data[key].as_str().map(str::to_owned)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub id: String,
    pub name: String,
    /// `none`, `private` or `public`.
    pub sharing: String,
    pub share_password: Option<String>,
}

impl Site {
    #[must_use]
    pub fn from_value(data: &Value) -> Self {
        Self {
            id: text(data, &["id"]),
            name: text(data, &["name", "object"]),
            sharing: data["sharing"].as_str().unwrap_or("none").to_owned(),
            share_password: optional(data, "share_password"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub name: String,
    pub site_id: String,
}

impl Event {
    #[must_use]
    pub fn from_value(data: &Value) -> Self {
        Self {
            id: text(data, &["id"]),
            name: text(data, &["name", "object"]),
            site_id: text(data, &["site_id"]),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Milestone {
    pub id: String,
    pub name: String,
    pub site_id: String,
    pub milestone_date: Option<String>,
}

impl Milestone {
    #[must_use]
    pub fn from_value(data: &Value) -> Self {
        Self {
            id: text(data, &["id"]),
            name: text(data, &["name", "object"]),
            site_id: text(data, &["site_id"]),
            milestone_date: optional(data, "milestone_date"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CurrentVisitors {
    pub total: i64,
    pub content: Vec<Value>,
    pub referrers: Vec<Value>,
}

/// One page of a list endpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct Page<T> {
    pub data: Vec<T>,
    pub has_more: bool,
}

/// Cursor pagination of the list endpoints.
#[derive(Debug, Clone, Default)]
pub struct Cursor<'a> {
    pub limit: Option<u32>,
    pub starting_after: Option<&'a str>,
    pub ending_before: Option<&'a str>,
}

impl Cursor<'_> {
    fn query(&self) -> Vec<(&'static str, String)> {
        let mut query = vec![("limit", self.limit.unwrap_or(10).to_string())];
        query.extend(
            self.starting_after
                .map(|id| ("starting_after", id.to_owned())),
        );
        query.extend(
            self.ending_before
                .map(|id| ("ending_before", id.to_owned())),
        );
        query
    }
}

/// `/aggregations` query builder.
#[derive(Debug, Clone, Default)]
pub struct AggregationQuery {
    events: bool,
    aggregates: Vec<String>,
    entity_id: Option<String>,
    site_id: Option<String>,
    entity_name: Option<String>,
    date_grouping: Option<String>,
    field_grouping: Option<String>,
    sort_by: Option<String>,
    timezone: Option<String>,
    date_from: Option<String>,
    date_to: Option<String>,
    limit: Option<u32>,
    filters: Vec<Value>,
}

impl AggregationQuery {
    /// Pageview aggregations.
    #[must_use]
    pub fn pageviews() -> Self {
        Self::default()
    }

    /// Event aggregations.
    #[must_use]
    pub fn events() -> Self {
        Self {
            events: true,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn aggregate(mut self, aggregates: &[&str]) -> Self {
        self.aggregates
            .extend(aggregates.iter().map(|a| (*a).to_owned()));
        self
    }

    /// The site: `entity_id` for pageviews, `site_id` for events.
    #[must_use]
    pub fn for_site(mut self, site_id: &str) -> Self {
        if self.events {
            self.site_id = Some(site_id.into());
        } else {
            self.entity_id = Some(site_id.into());
        }
        self
    }

    #[must_use]
    pub fn for_event(mut self, event_name: &str) -> Self {
        self.entity_name = Some(event_name.into());
        self
    }

    /// `hour`, `day`, `month` or `year`.
    #[must_use]
    pub fn group_by_date(mut self, grouping: &str) -> Self {
        self.date_grouping = Some(grouping.into());
        self
    }

    /// See [`field`].
    #[must_use]
    pub fn group_by_field(mut self, grouping: &str) -> Self {
        self.field_grouping = Some(grouping.into());
        self
    }

    #[must_use]
    pub fn sort_by(mut self, field: &str, direction: &str) -> Self {
        self.sort_by = Some(format!("{field}:{direction}"));
        self
    }

    #[must_use]
    pub fn timezone(mut self, timezone: &str) -> Self {
        self.timezone = Some(timezone.into());
        self
    }

    /// `Y-m-d H:i:s`.
    #[must_use]
    pub fn from(mut self, date: &str) -> Self {
        self.date_from = Some(date.into());
        self
    }

    /// `Y-m-d H:i:s`.
    #[must_use]
    pub fn to(mut self, date: &str) -> Self {
        self.date_to = Some(date.into());
        self
    }

    #[must_use]
    pub fn between(self, from: &str, to: &str) -> Self {
        self.from(from).to(to)
    }

    #[must_use]
    pub fn limit(mut self, limit: u32) -> Self {
        self.limit = Some(limit);
        self
    }

    /// `operator`: `is`, `is not`, `is like`, `is not like`, `matching`, `not matching`.
    #[must_use]
    pub fn filter(mut self, property: &str, operator: &str, value: &str) -> Self {
        self.filters
            .push(json!({ "property": property, "operator": operator, "value": value }));
        self
    }

    /// The query string, with the settings' site and timezone as defaults.
    #[must_use]
    pub fn to_query(&self, settings: &FathomSettings) -> Vec<(&'static str, String)> {
        let mut params = vec![
            (
                "entity",
                if self.events { "event" } else { "pageview" }.to_owned(),
            ),
            (
                "entity_id",
                self.entity_id
                    .clone()
                    .unwrap_or_else(|| settings.site_id.clone()),
            ),
        ];
        if !self.aggregates.is_empty() {
            params.push(("aggregates", self.aggregates.join(",")));
        }
        for (key, value) in [
            ("site_id", &self.site_id),
            ("entity_name", &self.entity_name),
            ("date_grouping", &self.date_grouping),
            ("field_grouping", &self.field_grouping),
            ("sort_by", &self.sort_by),
        ] {
            params.extend(value.clone().map(|value| (key, value)));
        }
        params.push((
            "timezone",
            self.timezone
                .clone()
                .unwrap_or_else(|| settings.timezone.clone()),
        ));
        params.extend(self.date_from.clone().map(|value| ("date_from", value)));
        params.extend(self.date_to.clone().map(|value| ("date_to", value)));
        params.extend(self.limit.map(|limit| ("limit", limit.to_string())));
        if !self.filters.is_empty() {
            params.push(("filters", Value::Array(self.filters.clone()).to_string()));
        }
        params
    }
}

/// Fathom API client.
#[derive(Debug, Clone, Default)]
pub struct Fathom {
    settings: FathomSettings,
}

#[allow(clippy::missing_errors_doc)]
impl Fathom {
    #[must_use]
    pub fn new(settings: FathomSettings) -> Self {
        Self { settings }
    }

    /// A client from the stored settings, empty values filled from the `FATHOM_*` env vars.
    ///
    /// # Errors
    ///
    /// When the settings can't be read.
    pub async fn from_settings() -> laravel::Result<Self> {
        let mut settings = laravel_rust_settings::get::<FathomSettings>().await?;
        if let Some(env) = laravel::config::config().get::<FathomSettings>() {
            for (value, fallback) in [
                (&mut settings.api_token, &env.api_token),
                (&mut settings.site_id, &env.site_id),
                (&mut settings.base_url, &env.base_url),
                (&mut settings.timezone, &env.timezone),
            ] {
                if value.is_empty() {
                    value.clone_from(fallback);
                }
            }
        }
        Ok(Self::new(settings))
    }

    #[must_use]
    pub fn settings(&self) -> &FathomSettings {
        &self.settings
    }

    async fn request(
        &self,
        method: &str,
        endpoint: &str,
        query: Vec<(&str, String)>,
        body: Value,
    ) -> Result<Value> {
        if self.settings.api_token.is_empty() {
            return Err(FathomError::MissingToken);
        }
        let url = format!(
            "{}/{endpoint}",
            self.settings.base_url.trim_end_matches('/')
        );
        let http = PendingRequest::new()
            .accept_json()
            .token(&self.settings.api_token);
        let request = match method {
            "post" => http.post(url).form(
                body.as_object()
                    .into_iter()
                    .flatten()
                    .map(|(key, value)| {
                        (
                            key.clone(),
                            value
                                .as_str()
                                .map_or_else(|| value.to_string(), str::to_owned),
                        )
                    })
                    .collect::<Vec<_>>(),
            ),
            "delete" => http.delete(url),
            _ => http.get(url).query(query),
        };
        let response = request.send().await.map_err(FathomError::Http)?;
        let status = response.status().as_u16();
        let data: Value = response.json().unwrap_or(Value::Null);
        if response.failed() {
            return Err(match status {
                401 => FathomError::InvalidToken,
                429 => FathomError::RateLimited,
                _ => FathomError::Api {
                    status,
                    message: match &data["error"] {
                        Value::Null => response.text().into_owned(),
                        Value::String(error) => error.clone(),
                        other => other.to_string(),
                    },
                },
            });
        }
        Ok(if data.is_null() { json!({}) } else { data })
    }

    pub async fn get(&self, endpoint: &str, query: Vec<(&str, String)>) -> Result<Value> {
        self.request("get", endpoint, query, Value::Null).await
    }

    /// Form-encoded `POST`, as the PHP client sends it.
    pub async fn post(&self, endpoint: &str, body: Value) -> Result<Value> {
        self.request("post", endpoint, vec![], body).await
    }

    pub async fn delete(&self, endpoint: &str) -> Result<Value> {
        self.request("delete", endpoint, vec![], Value::Null).await
    }

    fn site<'a>(&'a self, site_id: Option<&'a str>) -> &'a str {
        site_id.unwrap_or(&self.settings.site_id)
    }

    fn page<T>(response: &Value, map: fn(&Value) -> T) -> Page<T> {
        Page {
            data: response["data"]
                .as_array()
                .map(|items| items.iter().map(map).collect())
                .unwrap_or_default(),
            has_more: response["has_more"].as_bool().unwrap_or(false),
        }
    }

    pub async fn account(&self) -> Result<Value> {
        self.get("account", vec![]).await
    }

    pub async fn sites(&self, cursor: &Cursor<'_>) -> Result<Page<Site>> {
        Ok(Self::page(
            &self.get("sites", cursor.query()).await?,
            Site::from_value,
        ))
    }

    /// One site; `None` = the default site.
    pub async fn site_details(&self, site_id: Option<&str>) -> Result<Site> {
        let path = format!("sites/{}", self.site(site_id));
        Ok(Site::from_value(&self.get(&path, vec![]).await?))
    }

    /// `sharing`: `none`, `private` or `public`.
    pub async fn create_site(
        &self,
        name: &str,
        sharing: &str,
        share_password: Option<&str>,
    ) -> Result<Site> {
        let mut body = json!({ "name": name, "sharing": sharing });
        if let Some(password) = share_password {
            body["share_password"] = json!(password);
        }
        Ok(Site::from_value(&self.post("sites", body).await?))
    }

    pub async fn update_site(
        &self,
        site_id: &str,
        name: Option<&str>,
        sharing: Option<&str>,
        share_password: Option<&str>,
    ) -> Result<Site> {
        let mut body = json!({});
        for (key, value) in [
            ("name", name),
            ("sharing", sharing),
            ("share_password", share_password),
        ] {
            if let Some(value) = value {
                body[key] = json!(value);
            }
        }
        Ok(Site::from_value(
            &self.post(&format!("sites/{site_id}"), body).await?,
        ))
    }

    pub async fn delete_site(&self, site_id: &str) -> Result<Value> {
        self.delete(&format!("sites/{site_id}")).await
    }

    /// Delete all of a site's data.
    pub async fn wipe_site(&self, site_id: &str) -> Result<Value> {
        self.delete(&format!("sites/{site_id}/data")).await
    }

    pub async fn events(&self, site_id: Option<&str>, cursor: &Cursor<'_>) -> Result<Page<Event>> {
        let path = format!("sites/{}/events", self.site(site_id));
        Ok(Self::page(
            &self.get(&path, cursor.query()).await?,
            Event::from_value,
        ))
    }

    pub async fn event(&self, event_id: &str, site_id: Option<&str>) -> Result<Event> {
        let path = format!("sites/{}/events/{event_id}", self.site(site_id));
        Ok(Event::from_value(&self.get(&path, vec![]).await?))
    }

    pub async fn create_event(&self, name: &str, site_id: Option<&str>) -> Result<Event> {
        let path = format!("sites/{}/events", self.site(site_id));
        Ok(Event::from_value(
            &self.post(&path, json!({ "name": name })).await?,
        ))
    }

    pub async fn update_event(
        &self,
        event_id: &str,
        name: &str,
        site_id: Option<&str>,
    ) -> Result<Event> {
        let path = format!("sites/{}/events/{event_id}", self.site(site_id));
        Ok(Event::from_value(
            &self.post(&path, json!({ "name": name })).await?,
        ))
    }

    pub async fn delete_event(&self, event_id: &str, site_id: Option<&str>) -> Result<Value> {
        self.delete(&format!("sites/{}/events/{event_id}", self.site(site_id)))
            .await
    }

    pub async fn wipe_event(&self, event_id: &str, site_id: Option<&str>) -> Result<Value> {
        self.delete(&format!(
            "sites/{}/events/{event_id}/data",
            self.site(site_id)
        ))
        .await
    }

    pub async fn milestones(
        &self,
        site_id: Option<&str>,
        cursor: &Cursor<'_>,
    ) -> Result<Page<Milestone>> {
        let path = format!("sites/{}/milestones", self.site(site_id));
        Ok(Self::page(
            &self.get(&path, cursor.query()).await?,
            Milestone::from_value,
        ))
    }

    pub async fn milestone(&self, milestone_id: &str, site_id: Option<&str>) -> Result<Milestone> {
        let path = format!("sites/{}/milestones/{milestone_id}", self.site(site_id));
        Ok(Milestone::from_value(&self.get(&path, vec![]).await?))
    }

    pub async fn create_milestone(
        &self,
        name: &str,
        milestone_date: Option<&str>,
        site_id: Option<&str>,
    ) -> Result<Milestone> {
        let mut body = json!({ "name": name });
        if let Some(date) = milestone_date {
            body["milestone_date"] = json!(date);
        }
        let path = format!("sites/{}/milestones", self.site(site_id));
        Ok(Milestone::from_value(&self.post(&path, body).await?))
    }

    pub async fn update_milestone(
        &self,
        milestone_id: &str,
        name: Option<&str>,
        milestone_date: Option<&str>,
        site_id: Option<&str>,
    ) -> Result<Milestone> {
        let mut body = json!({});
        for (key, value) in [("name", name), ("milestone_date", milestone_date)] {
            if let Some(value) = value {
                body[key] = json!(value);
            }
        }
        let path = format!("sites/{}/milestones/{milestone_id}", self.site(site_id));
        Ok(Milestone::from_value(&self.post(&path, body).await?))
    }

    pub async fn delete_milestone(
        &self,
        milestone_id: &str,
        site_id: Option<&str>,
    ) -> Result<Value> {
        self.delete(&format!(
            "sites/{}/milestones/{milestone_id}",
            self.site(site_id)
        ))
        .await
    }

    /// Run an aggregation (rows as returned by Fathom).
    pub async fn aggregate(&self, query: &AggregationQuery) -> Result<Value> {
        self.get("aggregations", query.to_query(&self.settings))
            .await
    }

    /// A new pageview [`AggregationQuery`].
    #[must_use]
    pub fn query(&self) -> AggregationQuery {
        AggregationQuery::pageviews()
    }

    /// A new event [`AggregationQuery`].
    #[must_use]
    pub fn query_events(&self) -> AggregationQuery {
        AggregationQuery::events()
    }

    pub async fn current_visitors(
        &self,
        site_id: Option<&str>,
        detailed: bool,
    ) -> Result<CurrentVisitors> {
        let query = vec![
            ("site_id", self.site(site_id).to_owned()),
            ("detailed", if detailed { "1" } else { "0" }.to_owned()),
        ];
        let data = self.get("current_visitors", query).await?;
        Ok(CurrentVisitors {
            total: data["total"].as_i64().unwrap_or(0),
            content: data["content"].as_array().cloned().unwrap_or_default(),
            referrers: data["referrers"].as_array().cloned().unwrap_or_default(),
        })
    }
}

/// Reads the `FATHOM_*` env vars as the fallback for empty settings.
pub struct MetricsFathomServiceProvider;

impl ServiceProvider for MetricsFathomServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let defaults = FathomSettings::default();
        config.set(FathomSettings {
            api_token: env.get("FATHOM_API_TOKEN").unwrap_or_default(),
            site_id: env.get("FATHOM_SITE_ID").unwrap_or_default(),
            base_url: env.get("FATHOM_BASE_URL").unwrap_or(defaults.base_url),
            timezone: env.get("FATHOM_TIMEZONE").unwrap_or(defaults.timezone),
        });
    }

    fn register(&self, _app: &mut Registrar) {}
}
