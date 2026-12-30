use axum::{
    extract::{Query, State},
    Json,
};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};

use crate::error::AppError;

#[derive(Debug, Deserialize)]
pub struct DashboardFilter {
    pub role: String,
    pub division_id: i64,
}

#[derive(Debug, Serialize)]
pub struct DashboardResponse {
    pub scope: DashboardScope,
    pub metrics: DashboardMetrics,
    pub recent_movements: Vec<RecentMovement>,
}

#[derive(Debug, Serialize)]
pub struct DashboardScope {
    pub role: String,
    pub division_id: String,
    pub division_name: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct DashboardMetrics {
    pub pending_receive_count: i64,
    pub skus_in_stock: i64,
    pub units_on_hand: f64,
    pub consumption_docs_count: i64,
    pub active_items_count: i64,
    pub active_divisions_count: i64,
    pub pending_transfers_count: i64,
    pub zero_balance_items_count: i64,
}

#[derive(Debug, Serialize, FromRow)]
pub struct RecentMovement {
    pub id: String,
    pub date: String,
    pub ref_no: Option<String>,
    pub movement_type: String,
    pub item_id: String,
    pub sku: String,
    pub item_name: String,
    pub unit: String,
    pub division_id: String,
    pub division_name: String,
    pub qty_change: f64,
    pub actor_name: String,
}

pub async fn get_dashboard(
    State(pool): State<SqlitePool>,
    Query(filter): Query<DashboardFilter>,
) -> Result<Json<DashboardResponse>, AppError> {
    let division_name: String =
        sqlx::query_scalar("SELECT name FROM tr_divisions WHERE division_id = ?")
            .bind(filter.division_id)
            .fetch_one(&pool)
            .await?;

    let metrics = sqlx::query_as::<_, DashboardMetrics>(
        "SELECT
            (
                SELECT COUNT(*)
                FROM ttm_transfers
                WHERE transfer_type = 'TRANSFER'
                  AND to_division_id = ?1
                  AND status IN ('PENDING', 'SENT')
            ) AS pending_receive_count,
            (
                SELECT COUNT(*)
                FROM tt_inventory
                WHERE division_id = ?1 AND qty_on_hand > 0
            ) AS skus_in_stock,
            (
                SELECT CAST(COALESCE(SUM(qty_on_hand), 0) AS REAL)
                FROM tt_inventory
                WHERE division_id = ?1
            ) AS units_on_hand,
            (
                SELECT COUNT(*)
                FROM ttm_transfers
                WHERE transfer_type = 'CONSUME' AND from_division_id = ?1
            ) AS consumption_docs_count,
            (
                SELECT COUNT(*)
                FROM tr_items
                WHERE is_active = 1
            ) AS active_items_count,
            (
                SELECT COUNT(*)
                FROM tr_divisions
                WHERE is_active = 1
            ) AS active_divisions_count,
            (
                SELECT COUNT(*)
                FROM ttm_transfers
                WHERE status = 'PENDING'
            ) AS pending_transfers_count,
            (
                SELECT COUNT(*)
                FROM tt_inventory
                WHERE division_id = ?1 AND qty_on_hand <= 0
            ) AS zero_balance_items_count",
    )
    .bind(filter.division_id)
    .fetch_one(&pool)
    .await?;

    let recent_movements = sqlx::query_as::<_, RecentMovement>(
        "SELECT
            CAST(mv.movement_id AS TEXT) AS id,
            date(mv.created_at) AS date,
            t.ref_number AS ref_no,
            CASE
                WHEN mv.movement_type = 'IN' THEN 'RECEIVE_STOCK'
                WHEN mv.movement_type = 'TRANSFER_OUT' THEN 'SEND_OUT'
                WHEN mv.movement_type = 'TRANSFER_IN' AND t.status = 'CANCELLED'
                    THEN 'SEND_CANCEL_RETURN'
                WHEN mv.movement_type = 'TRANSFER_IN' THEN 'RECEIVE_IN'
                WHEN mv.movement_type = 'CONSUME' THEN 'CONSUME'
            END AS movement_type,
            CAST(mv.item_id AS TEXT) AS item_id,
            i.sku,
            i.item_name,
            i.unit,
            CAST(mv.division_id AS TEXT) AS division_id,
            d.name AS division_name,
            CAST(mv.qty_change AS REAL) AS qty_change,
            mv.created_by AS actor_name
         FROM tt_movement mv
         JOIN ttm_transfers t ON t.transfer_id = mv.transfer_id
         JOIN tr_items i ON i.item_id = mv.item_id
         JOIN tr_divisions d ON d.division_id = mv.division_id
         WHERE mv.division_id = ?
         ORDER BY mv.created_at DESC, mv.movement_id DESC
         LIMIT 10",
    )
    .bind(filter.division_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(DashboardResponse {
        scope: DashboardScope {
            role: filter.role,
            division_id: filter.division_id.to_string(),
            division_name,
        },
        metrics,
        recent_movements,
    }))
}

#[cfg(test)]
mod tests {
    use super::{get_dashboard, DashboardFilter};
    use axum::extract::{Query, State};
    use sqlx::{sqlite::SqlitePoolOptions, SqlitePool};

    async fn dashboard_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::raw_sql(
            "CREATE TABLE tr_divisions (
                division_id INTEGER PRIMARY KEY,
               name TEXT NOT NULL,
               is_active BOOLEAN NOT NULL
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
                status TEXT NOT NULL
             );
             CREATE TABLE tt_inventory (
                division_id INTEGER NOT NULL,
                item_id INTEGER NOT NULL,
                qty_on_hand DECIMAL(12, 2) NOT NULL
             );
             CREATE TABLE tt_movement (
                movement_id INTEGER PRIMARY KEY,
                transfer_id INTEGER NOT NULL,
                item_id INTEGER NOT NULL,
                division_id INTEGER NOT NULL,
                movement_type TEXT NOT NULL,
                qty_change DECIMAL(12, 2) NOT NULL,
                created_by TEXT NOT NULL,
                created_at TEXT NOT NULL
             );
             INSERT INTO tr_divisions VALUES
                (42, 'Operations', 1),
                (43, 'Finance', 0);
             INSERT INTO tr_items VALUES
                (9, 'A4-PPR', 'A4 Copy Paper', 'ream', 1),
                (10, 'OLD-ITEM', 'Inactive Item', 'each', 0);
             INSERT INTO ttm_transfers VALUES
                (1, 'SND-002', 'TRANSFER', 43, 42, 'PENDING'),
                (2, 'CON-001', 'CONSUME', 42, NULL, 'COMPLETED'),
                (3, 'SND-003', 'TRANSFER', 43, 42, 'RECEIVED'),
                (4, 'SND-004', 'TRANSFER', 42, 43, 'PENDING');
             INSERT INTO tt_inventory VALUES (42, 9, 10), (42, 10, 0), (43, 9, 8);
             INSERT INTO tt_movement VALUES
                (1, 1, 9, 42, 'TRANSFER_IN', 10, 'Warehouse Lead', '2026-12-17 10:00:00'),
                (2, 3, 9, 43, 'TRANSFER_OUT', -3, 'Other Actor', '2026-12-18 10:00:00');",
        )
        .execute(&pool)
        .await
        .unwrap();
        pool
    }

    #[tokio::test]
    async fn returns_division_scoped_metrics_and_recent_movements() {
        let pool = dashboard_pool().await;
        let response = get_dashboard(
            State(pool.clone()),
            Query(DashboardFilter {
                role: "staff".into(),
                division_id: 42,
            }),
        )
        .await
        .unwrap()
        .0;

        assert_eq!(response.scope.role, "staff");
        assert_eq!(response.scope.division_id, "42");
        assert_eq!(response.scope.division_name, "Operations");
        assert_eq!(response.metrics.pending_receive_count, 1);
        assert_eq!(response.metrics.skus_in_stock, 1);
        assert_eq!(response.metrics.units_on_hand, 10.0);
        assert_eq!(response.metrics.consumption_docs_count, 1);
        assert_eq!(response.metrics.active_items_count, 1);
        assert_eq!(response.metrics.active_divisions_count, 1);
        assert_eq!(response.metrics.pending_transfers_count, 2);
        assert_eq!(response.metrics.zero_balance_items_count, 1);
        assert_eq!(response.recent_movements.len(), 1);
        assert_eq!(response.recent_movements[0].id, "1");
        assert_eq!(response.recent_movements[0].movement_type, "RECEIVE_IN");
        assert_eq!(response.recent_movements[0].item_id, "9");
        assert_eq!(response.recent_movements[0].division_id, "42");
        assert_eq!(response.recent_movements[0].division_name, "Operations");
        assert_eq!(response.recent_movements[0].actor_name, "Warehouse Lead");

        pool.close().await;
    }

    #[tokio::test]
    async fn returns_not_found_for_unknown_division() {
        let pool = dashboard_pool().await;
        let result = get_dashboard(
            State(pool.clone()),
            Query(DashboardFilter {
                role: "staff".into(),
                division_id: 404,
            }),
        )
        .await;

        assert!(result.is_err());
        pool.close().await;
    }
}
