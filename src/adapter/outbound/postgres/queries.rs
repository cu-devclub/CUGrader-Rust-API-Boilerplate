//! Typed queries for `db/queries/examples.sql`, the counterpart of the code
//! sqlc generates. The SQL is embedded at compile time and executed with
//! sqlx's runtime API, so building needs no database.

use chrono::{DateTime, Utc};
use sqlx::PgExecutor;
use uuid::Uuid;

use crate::core::domain::Example;

const EXAMPLES_SQL: &str = include_str!("../../../../db/queries/examples.sql");

/// Returns the statement in `file` following `-- name: <name> :<kind>`.
///
/// # Panics
/// If the file has no such annotation; a unit test covers every name used.
pub(super) fn statement(file: &'static str, name: &str) -> &'static str {
    file.split("-- name: ")
        .filter_map(|block| block.split_once('\n'))
        .find(|(header, _)| header.split_whitespace().next() == Some(name))
        .map(|(_, sql)| sql.trim())
        .unwrap_or_else(|| panic!("no query named {name}"))
}

#[derive(sqlx::FromRow)]
struct ExampleRow {
    id: Uuid,
    name: String,
    description: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<ExampleRow> for Example {
    fn from(row: ExampleRow) -> Self {
        Self {
            id: row.id,
            name: row.name,
            description: row.description,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

/// Inserts a row; the database assigns the id and timestamps.
pub async fn create_example(
    db: impl PgExecutor<'_>,
    name: &str,
    description: &str,
) -> sqlx::Result<Example> {
    sqlx::query_as::<_, ExampleRow>(statement(EXAMPLES_SQL, "CreateExample"))
        .bind(name)
        .bind(description)
        .fetch_one(db)
        .await
        .map(Example::from)
}

pub async fn get_example_by_id(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<Example>> {
    sqlx::query_as::<_, ExampleRow>(statement(EXAMPLES_SQL, "GetExampleByID"))
        .bind(id)
        .fetch_optional(db)
        .await
        .map(|row| row.map(Example::from))
}

/// All rows, newest first.
pub async fn list_examples(db: impl PgExecutor<'_>) -> sqlx::Result<Vec<Example>> {
    let rows = sqlx::query_as::<_, ExampleRow>(statement(EXAMPLES_SQL, "ListExamples"))
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(Example::from).collect())
}

/// Deleting an unknown id is not an error.
pub async fn delete_example(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<()> {
    sqlx::query(statement(EXAMPLES_SQL, "DeleteExample"))
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_query_is_present_in_the_sql_file() {
        assert!(statement(EXAMPLES_SQL, "CreateExample").starts_with("INSERT"));
        assert!(statement(EXAMPLES_SQL, "GetExampleByID").starts_with("SELECT"));
        assert!(statement(EXAMPLES_SQL, "ListExamples").ends_with("created_at DESC;"));
        assert!(statement(EXAMPLES_SQL, "DeleteExample").starts_with("DELETE"));
    }
}
