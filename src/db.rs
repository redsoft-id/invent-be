use sqlx::{
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
    Row, SqlitePool,
};
use std::str::FromStr;

async fn ensure_user_role_not_null(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let columns = sqlx::query("PRAGMA table_info(tr_users)")
        .fetch_all(pool)
        .await?;
    let mut role_is_not_null = None;

    for column in columns {
        let name: String = column.try_get("name")?;
        if name == "role" {
            let not_null: i64 = column.try_get("notnull")?;
            role_is_not_null = Some(not_null != 0);
            break;
        }
    }

    match role_is_not_null {
        Some(true) => return Ok(()),
        Some(false) => {}
        None => return Err(sqlx::Error::ColumnNotFound("role".to_string())),
    }

    let null_roles: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tr_users WHERE role IS NULL")
        .fetch_one(pool)
        .await?;
    if null_roles > 0 {
        return Err(sqlx::Error::Protocol(format!(
            "Cannot require tr_users.role: {null_roles} users have no role"
        )));
    }

    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE TABLE tr_users_new (
            user_id     INTEGER PRIMARY KEY AUTOINCREMENT,
            username    VARCHAR(50)  NOT NULL UNIQUE,
            full_name   VARCHAR(100) NOT NULL,
            division_id INTEGER      NOT NULL,
            role        VARCHAR(16)  NOT NULL,
            is_active   BOOLEAN      NOT NULL DEFAULT 1,
            created_by  VARCHAR(50)  NOT NULL,
            created_at  TIMESTAMP    NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_by  VARCHAR(50)  NOT NULL,
            updated_at  TIMESTAMP    NOT NULL DEFAULT CURRENT_TIMESTAMP,
            email       VARCHAR(255),
            FOREIGN KEY (division_id) REFERENCES tr_divisions(division_id)
        );
        INSERT INTO tr_users_new (
            user_id, username, full_name, division_id, role, is_active,
            created_by, created_at, updated_by, updated_at, email
        )
        SELECT
            user_id, username, full_name, division_id, role, is_active,
            created_by, created_at, updated_by, updated_at, email
        FROM tr_users;
        DROP TABLE tr_users;
        ALTER TABLE tr_users_new RENAME TO tr_users;",
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(())
}

async fn ensure_user_email_column(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let columns = sqlx::query("PRAGMA table_info(tr_users)")
        .fetch_all(pool)
        .await?;

    for column in columns {
        let name: String = column.try_get("name")?;
        if name == "email" {
            return Ok(());
        }
    }

    sqlx::query("ALTER TABLE tr_users ADD COLUMN email VARCHAR(255)")
        .execute(pool)
        .await?;

    Ok(())
}

async fn ensure_transfer_ref_number_column(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let columns = sqlx::query("PRAGMA table_info(ttm_transfers)")
        .fetch_all(pool)
        .await?;

    for column in columns {
        let name: String = column.try_get("name")?;
        if name == "ref_number" {
            return Ok(());
        }
    }

    sqlx::query("ALTER TABLE ttm_transfers ADD COLUMN ref_number VARCHAR(64)")
        .execute(pool)
        .await?;

    Ok(())
}

pub async fn init_pool(database_url: &str) -> Result<SqlitePool, sqlx::Error> {
    let options = SqliteConnectOptions::from_str(database_url)?
        .create_if_missing(true)
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;

    // Apply schema if tables do not exist yet
    let schema = include_str!("../schema.sql");
    sqlx::raw_sql(schema).execute(&pool).await?;
    ensure_user_email_column(&pool).await?;
    ensure_transfer_ref_number_column(&pool).await?;
    ensure_user_role_not_null(&pool).await?;

    Ok(pool)
}

#[cfg(test)]
mod tests {
    use super::{
        ensure_transfer_ref_number_column, ensure_user_email_column, ensure_user_role_not_null,
    };
    use sqlx::{sqlite::SqlitePoolOptions, SqlitePool};

    async fn nullable_user_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::raw_sql(
            "CREATE TABLE tr_divisions (division_id INTEGER PRIMARY KEY);
             CREATE TABLE tr_users (
                user_id INTEGER PRIMARY KEY AUTOINCREMENT,
                username VARCHAR(50) NOT NULL UNIQUE,
                full_name VARCHAR(100) NOT NULL,
                division_id INTEGER NOT NULL,
                role VARCHAR(16),
                is_active BOOLEAN NOT NULL DEFAULT 1,
                created_by VARCHAR(50) NOT NULL,
                created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                updated_by VARCHAR(50) NOT NULL,
                updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                FOREIGN KEY (division_id) REFERENCES tr_divisions(division_id)
             );
             INSERT INTO tr_divisions (division_id) VALUES (1);
             INSERT INTO tr_users
                (username, full_name, division_id, role, created_by, updated_by)
             VALUES ('user1', 'User One', 1, 'Staff', 'test', 'test');",
        )
        .execute(&pool)
        .await
        .unwrap();
        ensure_user_email_column(&pool).await.unwrap();
        pool
    }

    #[tokio::test]
    async fn requires_role_for_existing_user_table() {
        let pool = nullable_user_pool().await;

        ensure_user_role_not_null(&pool).await.unwrap();

        let role_not_null: i64 = sqlx::query_scalar(
            "SELECT \"notnull\" FROM pragma_table_info('tr_users') WHERE name = 'role'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(role_not_null, 1);

        let role: String = sqlx::query_scalar("SELECT role FROM tr_users WHERE username = 'user1'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(role, "Staff");

        let email: Option<String> =
            sqlx::query_scalar("SELECT email FROM tr_users WHERE username = 'user1'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(email, None);

        pool.close().await;
    }

    #[tokio::test]
    async fn adds_ref_number_to_existing_transfer_table() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::query("CREATE TABLE ttm_transfers (transfer_id INTEGER PRIMARY KEY)")
            .execute(&pool)
            .await
            .unwrap();

        ensure_transfer_ref_number_column(&pool).await.unwrap();
        ensure_transfer_ref_number_column(&pool).await.unwrap();

        let ref_number_type: String = sqlx::query_scalar(
            "SELECT type FROM pragma_table_info('ttm_transfers') WHERE name = 'ref_number'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(ref_number_type, "VARCHAR(64)");

        pool.close().await;
    }
}
