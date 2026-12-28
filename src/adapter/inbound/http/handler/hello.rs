use axum::http::{StatusCode, Uri};
use axum::response::Response;
use percent_encoding::percent_decode_str;
use serde::Serialize;

use crate::adapter::inbound::http::view;

#[derive(Serialize)]
struct Greeting {
    message: String,
}

/// `GET /v1/hello?name=...`. The name defaults to `World` when absent; an
/// empty value is kept.
pub async fn hello(uri: Uri) -> Response {
    let name = query_value(uri.query().unwrap_or(""), "name").unwrap_or_else(|| "World".into());
    view::json(
        StatusCode::OK,
        &Greeting {
            message: format!("Hello, {name}!"),
        },
    )
}

/// The first value of `key`, parsed like Go's `url.ParseQuery`: pairs with a
/// semicolon or a malformed escape are skipped.
fn query_value(query: &str, key: &str) -> Option<String> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty() && !pair.contains(';'))
        .find_map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (unescape(k)? == key).then(|| unescape(v)).flatten()
        })
}

fn unescape(text: &str) -> Option<String> {
    let valid = text
        .split('%')
        .skip(1)
        .all(|rest| rest.len() >= 2 && rest.bytes().take(2).all(|b| b.is_ascii_hexdigit()));
    valid.then(|| {
        let spaced = text.replace('+', " ");
        percent_decode_str(&spaced).decode_utf8_lossy().into_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_query_like_go() {
        let get = |query| query_value(query, "name");
        assert_eq!(get("name=a+b%21").as_deref(), Some("a b!"));
        assert_eq!(get("name=x&name=y").as_deref(), Some("x"));
        assert_eq!(get("name").as_deref(), Some(""));
        assert_eq!(get("name=%zz&name=ok").as_deref(), Some("ok"));
        assert_eq!(get("name=a;b"), None);
        assert_eq!(get("other=1"), None);
    }
}
