//! Rendering: JSON, the health page, and Go compatible value formats.

use std::time::Duration;

use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Serialize, Serializer};

const HEALTH_TEMPLATE: &str = include_str!("health.html");

pub const JSON_CONTENT_TYPE: &str = "application/json; charset=utf-8";

/// A JSON response with the same bytes and content type as Gin's `c.JSON`.
pub fn json<T: Serialize>(status: StatusCode, body: &T) -> Response {
    match serde_json::to_string(body) {
        Ok(text) => (
            status,
            [(header::CONTENT_TYPE, JSON_CONTENT_TYPE)],
            escape_html(text),
        )
            .into_response(),
        Err(err) => {
            tracing::error!(%err, "failed to serialise a response");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    error: &'a str,
}

/// `{"error": message}`
pub fn error(status: StatusCode, message: &str) -> Response {
    json(status, &ErrorBody { error: message })
}

/// Go escapes these so JSON can be embedded in HTML. They only ever occur
/// inside JSON strings, where the `\u` form is equivalent.
fn escape_html(json: String) -> String {
    const SPECIAL: [char; 5] = ['<', '>', '&', '\u{2028}', '\u{2029}'];
    if !json.contains(SPECIAL) {
        return json;
    }
    let mut out = String::with_capacity(json.len() + 16);
    for c in json.chars() {
        if SPECIAL.contains(&c) {
            out.push_str(&format!("\\u{:04x}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

pub struct HealthPage<'a> {
    pub service_name: &'a str,
    pub status: &'a str,
    pub db_connected: bool,
    pub uptime: &'a str,
}

/// Renders the dashboard. The values are service-controlled constants and a
/// formatted duration, so none of them needs HTML escaping.
pub fn health_page(page: &HealthPage<'_>) -> Html<String> {
    let badge = |good: bool| {
        if good {
            "badge-success"
        } else {
            "badge-danger"
        }
    };
    Html(
        HEALTH_TEMPLATE
            .replace("{{service_name}}", page.service_name)
            .replace("{{status_class}}", badge(page.status == "UP"))
            .replace("{{status}}", page.status)
            .replace("{{db_class}}", badge(page.db_connected))
            .replace(
                "{{db_label}}",
                if page.db_connected {
                    "CONNECTED"
                } else {
                    "DISCONNECTED"
                },
            )
            .replace("{{uptime}}", page.uptime),
    )
}

/// Formats a duration, rounded to whole seconds, like Go's
/// `d.Round(time.Second).String()`: `0s`, `1m5s`, `2h0m3s`.
pub fn format_uptime(uptime: Duration) -> String {
    let total = uptime.as_secs() + u64::from(uptime.subsec_millis() >= 500);
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    match (hours, minutes) {
        (0, 0) => format!("{seconds}s"),
        (0, _) => format!("{minutes}m{seconds}s"),
        _ => format!("{hours}h{minutes}m{seconds}s"),
    }
}

/// Go's `time.RFC3339Nano`: the fraction has no trailing zeros.
pub fn format_timestamp(time: &DateTime<Utc>) -> String {
    let full = time.to_rfc3339_opts(SecondsFormat::Nanos, true);
    let trimmed = full
        .trim_end_matches('Z')
        .trim_end_matches('0')
        .trim_end_matches('.');
    format!("{trimmed}Z")
}

pub fn serialize_timestamp<S: Serializer>(
    time: &DateTime<Utc>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&format_timestamp(time))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uptime_is_formatted_like_a_go_duration() {
        let cases = [
            (0, "0s"),
            (499, "0s"),
            (500, "1s"),
            (59_000, "59s"),
            (60_000, "1m0s"),
            (65_000, "1m5s"),
            (59_500, "1m0s"),
            (3_600_000, "1h0m0s"),
            (3_605_000, "1h0m5s"),
            (90_061_000, "25h1m1s"),
        ];
        for (millis, expected) in cases {
            assert_eq!(format_uptime(Duration::from_millis(millis)), expected);
        }
    }

    #[test]
    fn timestamps_trim_trailing_zeros() {
        let at = |nanos| DateTime::from_timestamp(0, nanos).unwrap();
        assert_eq!(format_timestamp(&at(0)), "1970-01-01T00:00:00Z");
        assert_eq!(
            format_timestamp(&at(120_000_000)),
            "1970-01-01T00:00:00.12Z"
        );
        assert_eq!(
            format_timestamp(&at(123_456_789)),
            "1970-01-01T00:00:00.123456789Z"
        );
    }

    #[test]
    fn json_escapes_html_characters_like_go() {
        let text = escape_html(serde_json::to_string("<a & b>").unwrap());
        assert_eq!(text, r#""\u003ca \u0026 b\u003e""#);
    }
}
