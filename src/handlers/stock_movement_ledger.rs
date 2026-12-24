use axum::{
    extract::{Query, State},
    Json,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};

use crate::error::AppError;

#[derive(Debug, Deserialize)]
pub struct StockMovementLedgerFilter {
    pub division_id: Option<i64>,
    pub movement_type: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub search: Option<String>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct StockMovementLedgerEntry {
    pub id: i64,
    pub date: String,
    pub ref_no: Option<String>,
    pub document_id: i64,
    pub movement_type: String,
    pub division_id: i64,
    pub counterparty_division_id: Option<i64>,
    pub item_id: i64,
    pub qty_change: f64,
    pub actor_name: String,
    pub note: Option<String>,
    pub division_code: String,
    pub division_name: String,
    pub counterparty_division_name: Option<String>,
    pub sku: String,
    pub item_name: String,
    pub unit: String,
    pub is_active: bool,
}

pub async fn list_stock_movement_ledger(
    State(pool): State<SqlitePool>,
    Query(filter): Query<StockMovementLedgerFilter>,
) -> Result<Json<Vec<StockMovementLedgerEntry>>, AppError> {
    for (name, value) in [
        ("date_from", filter.date_from.as_deref()),
        ("date_to", filter.date_to.as_deref()),
    ] {
        if let Some(value) = value {
            NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|_| {
                AppError::BadRequest(format!("{name} must be a date in YYYY-MM-DD format"))
            })?;
        }
    }

    if let (Some(date_from), Some(date_to)) =
        (filter.date_from.as_deref(), filter.date_to.as_deref())
    {
        if date_from > date_to {
            return Err(AppError::BadRequest(
                "date_from must be on or before date_to".into(),
            ));
        }
    }

    if let Some(movement_type) = filter.movement_type.as_deref() {
        if !matches!(
            movement_type,
            "RECEIVE_STOCK" | "SEND_OUT" | "RECEIVE_IN" | "SEND_CANCEL_RETURN" | "CONSUME"
        ) {
            return Err(AppError::BadRequest(format!(
                "Unsupported movement_type: {movement_type}"
            )));
        }
    }

    let search = filter
        .search
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| format!("%{value}%"));

    let rows = sqlx::query_as::<_, StockMovementLedgerEntry>(
        "SELECT
            mv.movement_id AS id,
            date(mv.created_at) AS date,
            t.ref_number AS ref_no,
            mv.transfer_id AS document_id,
            CASE
                WHEN mv.movement_type = 'IN' THEN 'RECEIVE_STOCK'
                WHEN mv.movement_type = 'TRANSFER_OUT' THEN 'SEND_OUT'
                WHEN mv.movement_type = 'TRANSFER_IN' AND t.status = 'CANCELLED'
                    THEN 'SEND_CANCEL_RETURN'
                WHEN mv.movement_type = 'TRANSFER_IN' THEN 'RECEIVE_IN'
                WHEN mv.movement_type = 'CONSUME' THEN 'CONSUME'
            END AS movement_type,
            mv.division_id,
            CASE
                WHEN t.transfer_type = 'TRANSFER' AND mv.division_id = t.from_division_id
                    THEN t.to_division_id
                WHEN t.transfer_type = 'TRANSFER' AND mv.division_id = t.to_division_id
                    THEN t.from_division_id
                ELSE NULL
            END AS counterparty_division_id,
            mv.item_id,
            CAST(mv.qty_change AS REAL) AS qty_change,
            mv.created_by AS actor_name,
            COALESCE(td.notes, t.notes) AS note,
            d.code AS division_code,
            d.name AS division_name,
            cp.name AS counterparty_division_name,
            i.sku,
            i.item_name,
            i.unit,
            i.is_active
         FROM tt_movement mv
         JOIN ttm_transfers t ON t.transfer_id = mv.transfer_id
         JOIN ttd_transfers td ON td.transfer_detail_id = mv.transfer_detail_id
         JOIN tr_divisions d ON d.division_id = mv.division_id
         LEFT JOIN tr_divisions cp ON cp.division_id = CASE
             WHEN t.transfer_type = 'TRANSFER' AND mv.division_id = t.from_division_id
                 THEN t.to_division_id
             WHEN t.transfer_type = 'TRANSFER' AND mv.division_id = t.to_division_id
                 THEN t.from_division_id
             ELSE NULL
         END
         JOIN tr_items i ON i.item_id = mv.item_id
         WHERE (?1 IS NULL OR mv.division_id = ?1)
           AND (?2 IS NULL OR CASE
                WHEN mv.movement_type = 'IN' THEN 'RECEIVE_STOCK'
                WHEN mv.movement_type = 'TRANSFER_OUT' THEN 'SEND_OUT'
                WHEN mv.movement_type = 'TRANSFER_IN' AND t.status = 'CANCELLED'
                    THEN 'SEND_CANCEL_RETURN'
                WHEN mv.movement_type = 'TRANSFER_IN' THEN 'RECEIVE_IN'
                WHEN mv.movement_type = 'CONSUME' THEN 'CONSUME'
           END = ?2)
           AND (?3 IS NULL OR date(mv.created_at) >= ?3)
           AND (?4 IS NULL OR date(mv.created_at) <= ?4)
           AND (?5 IS NULL OR (
                t.ref_number LIKE ?5 COLLATE NOCASE
                OR d.code LIKE ?5 COLLATE NOCASE
                OR d.name LIKE ?5 COLLATE NOCASE
                OR cp.name LIKE ?5 COLLATE NOCASE
                OR i.sku LIKE ?5 COLLATE NOCASE
                OR i.item_name LIKE ?5 COLLATE NOCASE
                OR mv.created_by LIKE ?5 COLLATE NOCASE
                OR COALESCE(td.notes, t.notes) LIKE ?5 COLLATE NOCASE
           ))
         ORDER BY mv.created_at DESC, mv.movement_id DESC",
    )
    .bind(filter.division_id)
    .bind(filter.movement_type)
    .bind(filter.date_from)
    .bind(filter.date_to)
    .bind(search)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[cfg(test)]
mod tests {
    use super::{list_stock_movement_ledger, StockMovementLedgerFilter};
    use axum::{
        extract::{Query, State},
        Json,
    };
    use sqlx::{sqlite::SqlitePoolOptions, SqlitePool};

    async fn ledger_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::raw_sql(
            "CREATE TABLE tr_divisions (
                division_id INTEGER PRIMARY KEY,
                code TEXT NOT NULL,
                name TEXT NOT NULL
             );
             CREATE TABLE tr_items (
                item_id INTEGER PRIMARY KEY,
                sku TEXT NOT NULL,
                item_name TEXT NOT NULL,
                unit TEXT NOT NULL,
                is_active BOOLEAN NOT NULL
             );
             CREATE TABLE ttm_transfers (
                transfer_id INTEGER PRIMARY KEY,
                ref_number TEXT,
                transfer_type TEXT NOT NULL,
                from_division_id INTEGER,
                to_division_id INTEGER,
                status TEXT NOT NULL,
                notes TEXT
             );
             CREATE TABLE ttd_transfers (
                transfer_detail_id INTEGER PRIMARY KEY,
                transfer_id INTEGER NOT NULL,
                notes TEXT
             );
             CREATE TABLE tt_movement (
                movement_id INTEGER PRIMARY KEY,
                transfer_id INTEGER NOT NULL,
                transfer_detail_id INTEGER NOT NULL,
                item_id INTEGER NOT NULL,
                division_id INTEGER NOT NULL,
                movement_type TEXT NOT NULL,
                qty_change DECIMAL(12, 2) NOT NULL,
                created_by TEXT NOT NULL,
                created_at TEXT NOT NULL
             );
             INSERT INTO tr_divisions VALUES
                (1, 'CTR', 'Central Warehouse'),
                (2, 'OPS', 'Operations');
             INSERT INTO tr_items VALUES (1, 'A4-PPR', 'A4 Copy Paper', 'ream', 1);
             INSERT INTO ttm_transfers VALUES
                (10, 'RCV-001', 'STOCK_IN', NULL, 1, 'COMPLETED', 'Supplier restock'),
                (20, 'TRF-001', 'TRANSFER', 1, 2, 'CANCELLED', 'Cancelled transfer');
             INSERT INTO ttd_transfers VALUES
                (100, 10, NULL),
                (200, 20, 'Line note');
             INSERT INTO tt_movement VALUES
                (1000, 10, 100, 1, 1, 'IN', 50, 'Warehouse Lead', '2026-12-10 09:00:00'),
                (2000, 20, 200, 1, 1, 'TRANSFER_OUT', -5, 'Sender', '2026-12-11 09:00:00'),
                (2001, 20, 200, 1, 1, 'TRANSFER_IN', 5, 'Canceller', '2026-12-12 09:00:00');",
        )
        .execute(&pool)
        .await
        .unwrap();
        pool
    }

    #[tokio::test]
    async fn lists_mapped_movements_with_filters_and_counterparty() {
        let pool = ledger_pool().await;
        let Json(rows) = list_stock_movement_ledger(
            State(pool.clone()),
            Query(StockMovementLedgerFilter {
                division_id: Some(1),
                movement_type: Some("RECEIVE_STOCK".into()),
                date_from: Some("2026-12-10".into()),
                date_to: Some("2026-12-10".into()),
                search: Some("A4-PPR".into()),
            }),
        )
        .await
        .unwrap();

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, 1000);
        assert_eq!(rows[0].date, "2026-12-10");
        assert_eq!(rows[0].ref_no.as_deref(), Some("RCV-001"));
        assert_eq!(rows[0].document_id, 10);
        assert_eq!(rows[0].movement_type, "RECEIVE_STOCK");
        assert_eq!(rows[0].division_code, "CTR");
        assert_eq!(rows[0].division_name, "Central Warehouse");
        assert_eq!(rows[0].note.as_deref(), Some("Supplier restock"));
        assert!(rows[0].counterparty_division_id.is_none());

        let Json(return_rows) = list_stock_movement_ledger(
            State(pool.clone()),
            Query(StockMovementLedgerFilter {
                division_id: None,
                movement_type: Some("SEND_CANCEL_RETURN".into()),
                date_from: None,
                date_to: None,
                search: Some("Line note".into()),
            }),
        )
        .await
        .unwrap();
        assert_eq!(return_rows.len(), 1);
        assert_eq!(return_rows[0].movement_type, "SEND_CANCEL_RETURN");
        assert_eq!(return_rows[0].counterparty_division_id, Some(2));
        assert_eq!(
            return_rows[0].counterparty_division_name.as_deref(),
            Some("Operations")
        );
        assert_eq!(return_rows[0].note.as_deref(), Some("Line note"));

        pool.close().await;
    }

    #[tokio::test]
    async fn rejects_invalid_dates_and_movement_types() {
        let pool = ledger_pool().await;

        let invalid_date = list_stock_movement_ledger(
            State(pool.clone()),
            Query(StockMovementLedgerFilter {
                division_id: None,
                movement_type: None,
                date_from: Some("not-a-date".into()),
                date_to: None,
                search: None,
            }),
        )
        .await;
        assert!(invalid_date.is_err());

        let invalid_type = list_stock_movement_ledger(
            State(pool.clone()),
            Query(StockMovementLedgerFilter {
                division_id: None,
                movement_type: Some("UNKNOWN".into()),
                date_from: None,
                date_to: None,
                search: None,
            }),
        )
        .await;
        assert!(invalid_type.is_err());

        pool.close().await;
    }
}
