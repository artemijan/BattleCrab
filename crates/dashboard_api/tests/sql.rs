//! The SQL must be portable: `?` placeholders, and mixed-case identifiers
//! double-quoted (PostgreSQL would fold them).

use std::sync::Arc;

use entities::sea_orm::{
    ConnectionTrait, DatabaseConnection, DbErr, TryGetable, TryGetableMany, Value,
};

#[derive(Clone)]
pub struct TestPool {
    pub db: DatabaseConnection,
    _scratch: Arc<commons::db::testing::TestDb>,
}

impl TestPool {
    /// # Panics
    ///
    /// When the database cannot be made or opened.
    pub async fn migrated() -> Self {
        let scratch = migration::testing::migrated_db("dashboard").await;
        let db = commons::db::connect(&scratch.url, 2).await.unwrap();
        Self {
            db,
            _scratch: Arc::new(scratch),
        }
    }
}

pub struct Query {
    sql: String,
    values: Vec<Value>,
}

#[must_use]
pub fn q(sql: &str) -> Query {
    Query {
        sql: sql.to_string(),
        values: Vec::new(),
    }
}

#[must_use]
pub fn scalar(sql: &str) -> Scalar {
    Scalar(q(sql))
}

impl Query {
    #[must_use]
    pub fn bind(mut self, value: impl Into<Value>) -> Self {
        self.values.push(value.into());
        self
    }

    fn statement(&self, pool: &TestPool) -> entities::sea_orm::Statement {
        dashboard_api::db::portable(&pool.db, &self.sql, self.values.clone())
    }

    /// # Errors
    ///
    /// When the statement fails.
    pub async fn execute(self, pool: &TestPool) -> Result<u64, DbErr> {
        Ok(pool
            .db
            .execute_raw(self.statement(pool))
            .await?
            .rows_affected())
    }

    /// # Errors
    ///
    /// When the statement fails, finds no row, or the row is not a `T`.
    pub async fn fetch_one<T: TryGetableMany>(self, pool: &TestPool) -> Result<T, DbErr> {
        let row = pool
            .db
            .query_one_raw(self.statement(pool))
            .await?
            .ok_or_else(|| DbErr::RecordNotFound(self.sql.clone()))?;
        T::try_get_many_by_index(&row).map_err(Into::into)
    }

    /// # Errors
    ///
    /// When the statement fails or a row is not a `T`.
    pub async fn fetch_all<T: TryGetableMany>(self, pool: &TestPool) -> Result<Vec<T>, DbErr> {
        let rows = pool.db.query_all_raw(self.statement(pool)).await?;
        rows.iter()
            .map(|row| T::try_get_many_by_index(row).map_err(Into::into))
            .collect()
    }
}

pub struct Scalar(Query);

impl Scalar {
    /// # Errors
    ///
    /// When the statement fails, finds no row, or the value is not a `T`.
    pub async fn fetch_one<T: TryGetable>(self, pool: &TestPool) -> Result<T, DbErr> {
        let row = pool
            .db
            .query_one_raw(self.0.statement(pool))
            .await?
            .ok_or_else(|| DbErr::RecordNotFound(self.0.sql.clone()))?;
        T::try_get_by_index(&row, 0).map_err(Into::into)
    }
}
