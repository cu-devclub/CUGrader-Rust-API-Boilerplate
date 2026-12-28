//! The SQL queries against a real Postgres. Ignored unless `DATABASE_URL` is
//! set when the tests are built.

use cugrader_api::adapter::outbound::postgres::{DbClient, queries};
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

#[tokio::test]
#[cfg_attr(not(database_url), ignore = "needs DATABASE_URL")]
async fn example_queries() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .expect("connect");
    sqlx::raw_sql(include_str!("../db/schema.sql"))
        .execute(&pool)
        .await
        .expect("schema");
    DbClient::ping(&pool).await.expect("ping");

    let first = queries::create_example(&pool, "first", "one")
        .await
        .unwrap();
    let second = queries::create_example(&pool, "second", "").await.unwrap();
    assert_eq!(first.name, "first");
    assert_eq!(first.description, "one");
    assert!(!first.id.is_nil());

    let found = queries::get_example_by_id(&pool, first.id).await.unwrap();
    assert_eq!(found, Some(first.clone()));
    let missing = queries::get_example_by_id(&pool, Uuid::new_v4()).await;
    assert_eq!(missing.unwrap(), None);

    let ids: Vec<Uuid> = queries::list_examples(&pool)
        .await
        .unwrap()
        .into_iter()
        .map(|example| example.id)
        .filter(|id| [first.id, second.id].contains(id))
        .collect();
    assert_eq!(ids, [second.id, first.id], "newest first");

    for id in [first.id, second.id] {
        queries::delete_example(&pool, id).await.unwrap();
    }
    let gone = queries::get_example_by_id(&pool, first.id).await.unwrap();
    assert_eq!(gone, None);
}
