//! Site analytics from Cloudflare Web Analytics: the visits and page views
//! the beacon on public pages records, broken down by page, referrer,
//! country, device, browser and OS, and the Core Web Vitals it measures.
//!
//! A [`Report`] is one GraphQL query (`rumPageloadEventsAdaptiveGroups` and
//! `rumWebVitalsEventsAdaptiveGroups`, filtered by the site's tag), cached in
//! Redis for [`TTL_SECS`]: the numbers are sampled estimates that Cloudflare
//! itself updates every few minutes. Bots are left out.
//!
//! Needs `CLOUDFLARE_API_TOKEN` with *Account Analytics: Read*,
//! `CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_ANALYTICS_SITE_TAG` (the site tag
//! the GraphQL API filters by, not the beacon's token); without them a report
//! is [`AppError::unavailable`].

use crate::{
    cache::{bounded, log_write},
    config::{ENV, state::AppState},
    error::AppError,
};
use chrono::{DateTime, Duration, SubsecRound, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const GRAPHQL: &str = "https://api.cloudflare.com/client/v4/graphql";

/// How long a report is cached.
const TTL_SECS: u64 = 5 * 60;

/// The most rows a breakdown returns.
const ROWS: u32 = 50;

/// The period a report covers, ending now. Cloudflare keeps about six
/// months and answers at most 93 days per query, so the longest range and
/// the one before it fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Range {
    #[serde(rename = "24h")]
    Day,
    #[default]
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "30d")]
    Month,
    #[serde(rename = "90d")]
    Quarter,
}

impl Range {
    fn duration(self) -> Duration {
        match self {
            Self::Day => Duration::hours(24),
            Self::Week => Duration::days(7),
            Self::Month => Duration::days(30),
            Self::Quarter => Duration::days(90),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Day => "24h",
            Self::Week => "7d",
            Self::Month => "30d",
            Self::Quarter => "90d",
        }
    }
}

/// Narrows a report to one value of a breakdown, e.g. one page or country,
/// as the values a [`Report`] lists them. Unset fields don't filter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filters {
    pub path: Option<String>,
    /// As [`Report::countries`] gives it: an ISO 3166 code such as `LK`.
    pub country: Option<String>,
    /// A referring host; empty for visits with no referrer.
    pub referrer: Option<String>,
    pub device: Option<String>,
    pub browser: Option<String>,
    pub os: Option<String>,
}

impl Filters {
    /// The GraphQL filter for the site, these filters and `[from, to)`,
    /// without bots.
    fn graphql(&self, site: &str, from: DateTime<Utc>, to: DateTime<Utc>) -> Value {
        let mut filter = json!({
            "siteTag": site,
            "bot": 0,
            "datetime_geq": from.to_rfc3339(),
            "datetime_lt": to.to_rfc3339(),
        });
        let fields = [
            ("requestPath", &self.path),
            ("countryName", &self.country),
            ("refererHost", &self.referrer),
            ("deviceType", &self.device),
            ("userAgentBrowser", &self.browser),
            ("userAgentOS", &self.os),
        ];
        for (name, value) in fields {
            if let Some(value) = value {
                filter[name] = json!(value);
            }
        }
        filter
    }
}

/// Views and visits: a view is a page load, a visit a page load that came
/// from another site or from nowhere (a new arrival).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub views: u64,
    pub visits: u64,
}

/// One hour's counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    /// The start of the hour.
    pub at: DateTime<Utc>,
    #[serde(flatten)]
    pub counts: Counts,
}

/// One value of a breakdown and its counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub value: String,
    #[serde(flatten)]
    pub counts: Counts,
}

/// One Core Web Vital: its 75th percentile, as Google judges pages, and how
/// many page loads were good, needed improvement or were poor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Vital {
    /// Milliseconds; unitless for layout shift. `None` without samples.
    pub p75: Option<f64>,
    pub good: u64,
    pub needs_improvement: u64,
    pub poor: u64,
}

/// How fast pages were for visitors.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Vitals {
    /// Largest contentful paint.
    pub lcp: Vital,
    /// Interaction to next paint.
    pub inp: Vital,
    /// Cumulative layout shift.
    pub cls: Vital,
    /// First contentful paint.
    pub fcp: Vital,
    /// Time to first byte.
    pub ttfb: Vital,
}

/// The site's analytics over a [`Range`], narrowed by [`Filters`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub range: Range,
    pub filters: Filters,
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub totals: Counts,
    /// The same length of time just before `from`, to compare with.
    pub previous: Counts,
    /// Hours with any views, oldest first; the rest had none.
    pub series: Vec<Point>,
    pub pages: Vec<Row>,
    pub referrers: Vec<Row>,
    pub countries: Vec<Row>,
    pub devices: Vec<Row>,
    pub browsers: Vec<Row>,
    pub systems: Vec<Row>,
    pub vitals: Vitals,
}

/// What a report needs from the environment.
struct Config<'a> {
    token: &'a str,
    account: &'a str,
    site: &'a str,
}

fn config() -> Result<Config<'static>, AppError> {
    match (
        &ENV.cloudflare_api_token,
        &ENV.cloudflare_account_id,
        &ENV.cloudflare_analytics_site_tag,
    ) {
        (Some(token), Some(account), Some(site)) => Ok(Config {
            token,
            account,
            site,
        }),
        _ => Err(AppError::unavailable("analytics is not set up")),
    }
}

/// The report for `range` and `filters`, from the cache when it was made in
/// the last [`TTL_SECS`].
pub async fn report(state: &AppState, range: Range, filters: Filters) -> Result<Report, AppError> {
    let config = config()?;
    let key = cache_key(&ENV.redis_schema, range, &filters);

    let cached = async {
        let mut conn = state.redis().await?;
        let payload: Option<String> =
            bounded(redis::cmd("GET").arg(&key).query_async(&mut conn)).await?;
        redis::RedisResult::Ok((conn, payload))
    };
    let conn = match cached.await {
        Ok((conn, Some(payload))) => match serde_json::from_str(&payload) {
            Ok(report) => return Ok(report),
            Err(_) => Some(conn),
        },
        Ok((conn, None)) => Some(conn),
        Err(e) => {
            log::error!("{key}: analytics cache read failed, treating as a miss: {e:?}");
            None
        }
    };

    // Whole seconds: clients parse RFC 3339 with at most milliseconds.
    let to = Utc::now().trunc_subsecs(0);
    let report = fetch(state.http(), &config, range, filters, to).await?;

    if let (Some(mut conn), Ok(payload)) = (conn, serde_json::to_string(&report)) {
        let result = bounded(
            redis::cmd("SET")
                .arg(&key)
                .arg(payload)
                .arg("EX")
                .arg(TTL_SECS)
                .query_async(&mut conn),
        )
        .await;
        log_write(&key, result);
    }
    Ok(report)
}

/// Where the report for `range` and `filters` is cached.
fn cache_key(schema: &str, range: Range, filters: &Filters) -> String {
    let filters = serde_json::to_vec(filters).unwrap_or_default();
    let digest = hex::encode(&Sha256::digest(&filters)[..8]);
    format!("{schema}:analytics:{}:{digest}", range.as_str())
}

/// One breakdown in the query: the top [`ROWS`] values of `dimension`.
fn breakdown(alias: &str, dimension: &str) -> String {
    format!(
        "{alias}: rumPageloadEventsAdaptiveGroups(limit: {ROWS}, orderBy: [count_DESC], filter: $filter) \
         {{ count sum {{ visits }} dimensions {{ value: {dimension} }} }}"
    )
}

/// The GraphQL query for a report; its variables are the account and the
/// current and previous periods' filters.
fn query() -> String {
    let breakdowns = [
        breakdown("pages", "requestPath"),
        breakdown("referrers", "refererHost"),
        breakdown("countries", "countryName"),
        breakdown("devices", "deviceType"),
        breakdown("browsers", "userAgentBrowser"),
        breakdown("systems", "userAgentOS"),
    ]
    .join("\n");
    let vitals = ["lcp", "inp", "cls", "fcp", "ttfb"]
        .map(|v| format!("{v}Good {v}NeedsImprovement {v}Poor"))
        .join(" ");
    format!(
        "query Report($account: String!, \
           $filter: AccountRumPageloadEventsAdaptiveGroupsFilter_InputObject!, \
           $previous: AccountRumPageloadEventsAdaptiveGroupsFilter_InputObject!, \
           $vitalsFilter: AccountRumWebVitalsEventsAdaptiveGroupsFilter_InputObject!) {{ \
         viewer {{ accounts(filter: {{ accountTag: $account }}) {{
           totals: rumPageloadEventsAdaptiveGroups(limit: 1, filter: $filter) {{ count sum {{ visits }} }}
           previous: rumPageloadEventsAdaptiveGroups(limit: 1, filter: $previous) {{ count sum {{ visits }} }}
           series: rumPageloadEventsAdaptiveGroups(limit: 10000, orderBy: [datetimeHour_ASC], filter: $filter) \
             {{ count sum {{ visits }} dimensions {{ value: datetimeHour }} }}
           {breakdowns}
           vitals: rumWebVitalsEventsAdaptiveGroups(limit: 1, filter: $vitalsFilter) {{
             sum {{ {vitals} }}
             quantiles {{ largestContentfulPaintP75 interactionToNextPaintP75 cumulativeLayoutShiftP75 \
               firstContentfulPaintP75 timeToFirstByteP75 }}
           }}
         }} }} }}"
    )
}

/// Asks Cloudflare for the report for the `range` ending at `to`.
async fn fetch(
    http: &reqwest::Client,
    config: &Config<'_>,
    range: Range,
    filters: Filters,
    to: DateTime<Utc>,
) -> Result<Report, AppError> {
    let from = to - range.duration();
    let variables = json!({
        "account": config.account,
        "filter": filters.graphql(config.site, from, to),
        "previous": filters.graphql(config.site, from - range.duration(), from),
        "vitalsFilter": filters.graphql(config.site, from, to),
    });
    let response: Value = http
        .post(GRAPHQL)
        .bearer_auth(config.token)
        .json(&json!({ "query": query(), "variables": variables }))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    parse(&response, range, filters, from, to)
}

/// The report in Cloudflare's GraphQL `response`.
fn parse(
    response: &Value,
    range: Range,
    filters: Filters,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<Report, AppError> {
    if let Some(errors) = response["errors"].as_array().filter(|e| !e.is_empty()) {
        let messages: Vec<_> = errors
            .iter()
            .filter_map(|e| e["message"].as_str())
            .collect();
        log::error!("cloudflare analytics query failed: {messages:?}");
        return Err(AppError::unavailable(
            "Cloudflare refused the analytics query",
        ));
    }
    let account = &response["data"]["viewer"]["accounts"][0];
    if account.is_null() {
        return Err(AppError::unavailable(
            "Cloudflare returned no analytics for the account",
        ));
    }

    let counts = |group: &Value| Counts {
        views: group["count"].as_u64().unwrap_or(0),
        visits: group["sum"]["visits"].as_u64().unwrap_or(0),
    };
    let groups = |name: &str| account[name].as_array().cloned().unwrap_or_default();
    let rows = |name: &str| -> Vec<Row> {
        groups(name)
            .iter()
            .map(|group| Row {
                value: group["dimensions"]["value"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned(),
                counts: counts(group),
            })
            .collect()
    };
    let total = |name: &str| groups(name).first().map(counts).unwrap_or_default();

    let series = groups("series")
        .iter()
        .filter_map(|group| {
            let at = group["dimensions"]["value"].as_str()?.parse().ok()?;
            Some(Point {
                at,
                counts: counts(group),
            })
        })
        .collect();

    let vitals = &account["vitals"][0];
    let vital = |name: &str, quantile: &str, micros: bool| {
        let sum = &vitals["sum"];
        let count = |rating: &str| sum[format!("{name}{rating}")].as_u64().unwrap_or(0);
        let (good, needs_improvement, poor) =
            (count("Good"), count("NeedsImprovement"), count("Poor"));
        // Without samples Cloudflare still answers a quantile, a meaningless one.
        let p75 = vitals["quantiles"][quantile]
            .as_f64()
            .filter(|_| good + needs_improvement + poor > 0)
            .map(|p75| if micros { p75 / 1000.0 } else { p75 });
        Vital {
            p75,
            good,
            needs_improvement,
            poor,
        }
    };

    Ok(Report {
        range,
        filters,
        from,
        to,
        totals: total("totals"),
        previous: total("previous"),
        series,
        pages: rows("pages"),
        referrers: rows("referrers"),
        countries: rows("countries"),
        devices: rows("devices"),
        browsers: rows("browsers"),
        systems: rows("systems"),
        vitals: Vitals {
            lcp: vital("lcp", "largestContentfulPaintP75", true),
            inp: vital("inp", "interactionToNextPaintP75", true),
            cls: vital("cls", "cumulativeLayoutShiftP75", false),
            fcp: vital("fcp", "firstContentfulPaintP75", true),
            ttfb: vital("ttfb", "timeToFirstByteP75", true),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_narrow_by_the_values_set_and_always_drop_bots() {
        let from = "2026-12-01T00:00:00Z".parse().unwrap();
        let to = "2026-12-08T00:00:00Z".parse().unwrap();
        let filters = Filters {
            path: Some("/about".into()),
            referrer: Some(String::new()),
            ..Filters::default()
        };
        assert_eq!(
            filters.graphql("site", from, to),
            json!({
                "siteTag": "site",
                "bot": 0,
                "datetime_geq": "2026-12-01T00:00:00+00:00",
                "datetime_lt": "2026-12-08T00:00:00+00:00",
                "requestPath": "/about",
                "refererHost": "",
            })
        );
    }

    #[test]
    fn cache_keys_differ_by_range_and_filters() {
        let all = Filters::default();
        let about = Filters {
            path: Some("/about".into()),
            ..Filters::default()
        };
        assert_ne!(
            cache_key("web", Range::Week, &all),
            cache_key("web", Range::Month, &all)
        );
        assert_ne!(
            cache_key("web", Range::Week, &all),
            cache_key("web", Range::Week, &about)
        );
        assert!(cache_key("web", Range::Week, &all).starts_with("web:analytics:7d:"));
    }

    #[test]
    fn a_response_becomes_a_report_in_milliseconds_without_empty_percentiles() {
        let response = json!({ "data": { "viewer": { "accounts": [{
            "totals": [{ "count": 88, "sum": { "visits": 47 } }],
            "previous": [],
            "series": [
                { "count": 10, "sum": { "visits": 5 }, "dimensions": { "value": "2026-12-01T09:00:00Z" } },
            ],
            "pages": [{ "count": 54, "sum": { "visits": 30 }, "dimensions": { "value": "/" } }],
            "referrers": [{ "count": 47, "sum": { "visits": 47 }, "dimensions": { "value": "" } }],
            "countries": [], "devices": [], "browsers": [], "systems": [],
            "vitals": [{
                "sum": { "lcpGood": 160, "lcpNeedsImprovement": 0, "lcpPoor": 10, "clsGood": 2, "inpGood": 0 },
                "quantiles": {
                    "largestContentfulPaintP75": 611000,
                    "cumulativeLayoutShiftP75": 0.001,
                    "interactionToNextPaintP75": -0.001,
                },
            }],
        }] } } });
        let from = "2026-12-01T00:00:00Z".parse().unwrap();
        let to = "2026-12-08T00:00:00Z".parse().unwrap();
        let report = parse(&response, Range::Week, Filters::default(), from, to).unwrap();

        assert_eq!(
            report.totals,
            Counts {
                views: 88,
                visits: 47
            }
        );
        assert_eq!(report.previous, Counts::default());
        assert_eq!(
            report.series[0].at,
            "2026-12-01T09:00:00Z".parse::<DateTime<Utc>>().unwrap()
        );
        assert_eq!(report.pages[0].value, "/");
        assert_eq!(report.referrers[0].value, "");
        assert_eq!(
            report.vitals.lcp,
            Vital {
                p75: Some(611.0),
                good: 160,
                needs_improvement: 0,
                poor: 10
            }
        );
        assert_eq!(report.vitals.cls.p75, Some(0.001));
        assert_eq!(report.vitals.inp.p75, None, "no samples, no percentile");
    }

    #[test]
    fn graphql_errors_are_unavailable() {
        let response = json!({ "data": null, "errors": [{ "message": "not authorized" }] });
        let now = Utc::now();
        let error = parse(&response, Range::Day, Filters::default(), now, now).unwrap_err();
        assert_eq!(error.kind(), Some(crate::error::ErrorKind::Unavailable));
    }
}
