use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, PathRejection};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use uuid::Uuid;
use validator::Validate;

use crate::adapter::inbound::http::dto::{CreateExampleRequest, ExampleResponse};
use crate::adapter::inbound::http::view;
use crate::core::domain::{DomainError, ErrorKind};
use crate::core::port::{
    CreateExampleCommandDto, CreateExampleUseCase, GetExampleUseCase, ListExamplesUseCase,
};

pub struct ExampleHandler {
    create_example: Arc<dyn CreateExampleUseCase>,
    get_example: Arc<dyn GetExampleUseCase>,
    list_examples: Arc<dyn ListExamplesUseCase>,
}

impl ExampleHandler {
    pub fn new(
        create_example: Arc<dyn CreateExampleUseCase>,
        get_example: Arc<dyn GetExampleUseCase>,
        list_examples: Arc<dyn ListExamplesUseCase>,
    ) -> Self {
        Self {
            create_example,
            get_example,
            list_examples,
        }
    }

    /// `POST /v1/examples`. No `Content-Type` header is required.
    pub async fn create(
        State(handler): State<Arc<Self>>,
        body: Result<Bytes, BytesRejection>,
    ) -> Response {
        let request = match body
            .map_err(|err| err.to_string())
            .and_then(|body| CreateExampleRequest::from_json(&body).map_err(|err| err.to_string()))
        {
            Ok(request) => request,
            Err(err) => {
                return view::error(StatusCode::BAD_REQUEST, &format!("invalid json: {err}"));
            }
        };

        if let Err(err) = request.validate() {
            return view::error(
                StatusCode::BAD_REQUEST,
                &format!("validation failed: {err}"),
            );
        }

        let command = CreateExampleCommandDto {
            name: request.name,
            description: request.description,
        };
        match handler.create_example.execute(command).await {
            Ok(example) => view::json(StatusCode::CREATED, &ExampleResponse::from(example)),
            Err(err) => error_response(&err),
        }
    }

    /// `GET /v1/examples/{id}`
    pub async fn get_by_id(
        State(handler): State<Arc<Self>>,
        id: Result<Path<String>, PathRejection>,
    ) -> Response {
        let Some(id) = id.ok().and_then(|Path(id)| parse_uuid(&id)) else {
            return view::error(StatusCode::BAD_REQUEST, "invalid uuid parameter");
        };

        match handler.get_example.execute(id).await {
            Ok(example) => view::json(StatusCode::OK, &ExampleResponse::from(example)),
            Err(err) => error_response(&err),
        }
    }

    /// `GET /v1/examples`
    pub async fn list(State(handler): State<Arc<Self>>) -> Response {
        match handler.list_examples.execute().await {
            Ok(examples) => {
                let body: Vec<ExampleResponse> =
                    examples.into_iter().map(ExampleResponse::from).collect();
                view::json(StatusCode::OK, &body)
            }
            Err(err) => error_response(&err),
        }
    }
}

fn error_response(err: &DomainError) -> Response {
    let status = match err.kind() {
        ErrorKind::NotFound => StatusCode::NOT_FOUND,
        ErrorKind::InvalidInput => StatusCode::BAD_REQUEST,
        ErrorKind::CircuitOpen | ErrorKind::ServiceUnavailable => StatusCode::SERVICE_UNAVAILABLE,
        ErrorKind::Unauthorized | ErrorKind::Conflict | ErrorKind::Internal => {
            return view::error(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("internal error: {err}"),
            );
        }
    };
    view::error(status, &err.to_string())
}

/// Accepts the same forms as Go's `uuid.Parse`: hyphenated, `urn:uuid:`,
/// braced and 32 hex digits.
fn parse_uuid(text: &str) -> Option<Uuid> {
    let inner = match text.len() {
        32 | 36 => text,
        38 => text.get(1..37)?,
        45 if text.get(..9)?.eq_ignore_ascii_case("urn:uuid:") => &text[9..],
        _ => return None,
    };
    Uuid::try_parse(inner).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_forms_go_accepts() {
        let id = "550e8400-e29b-41d4-a716-446655440000";
        for text in [
            id.to_owned(),
            id.replace('-', ""),
            format!("{{{id}}}"),
            format!("URN:UUID:{id}"),
        ] {
            assert_eq!(
                parse_uuid(&text),
                Some(Uuid::try_parse(id).unwrap()),
                "{text}"
            );
        }
        for text in ["", "abc", "550e8400-e29b-41d4-a716-44665544000g"] {
            assert_eq!(parse_uuid(text), None, "{text}");
        }
    }
}
