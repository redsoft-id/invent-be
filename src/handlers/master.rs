use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use sqlx::SqlitePool;

use crate::{
    error::AppError,
    models::{
        now_str, CreateDivisionReq, CreateItemReq, CreateUserReq, Division, DivisionSummary,
        InventoryFilter, InventoryView, Item, ItemSummary, MovementView, StockBalance,
        StockBalanceFilter, User, UserDetail, UserSummary,
    },
};

// --- DIVISIONS ---

pub async fn list_divisions(
    State(pool): State<SqlitePool>,
) -> Result<Json<Vec<DivisionSummary>>, AppError> {
    let rows = sqlx::query_as::<_, DivisionSummary>(
        "SELECT division_id, code, name, is_central, is_active
         FROM tr_divisions
         WHERE is_active = 1
         ORDER BY division_id",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn get_division(
    State(pool): State<SqlitePool>,
    Path(id): Path<i64>,
) -> Result<Json<Division>, AppError> {
    let division =
        sqlx::query_as::<_, Division>("SELECT * FROM tr_divisions WHERE division_id = ?")
            .bind(id)
            .fetch_one(&pool)
            .await?;

    Ok(Json(division))
}

pub async fn create_division(
    State(pool): State<SqlitePool>,
    Json(req): Json<CreateDivisionReq>,
) -> Result<(StatusCode, Json<Division>), AppError> {
    let now = now_str();
    let res = sqlx::query(
        "INSERT INTO tr_divisions (code, name, is_central, is_active, created_by, created_at, updated_by, updated_at)
         VALUES (?, ?, 0, 1, ?, ?, ?, ?)",
    )
    .bind(&req.code)
    .bind(&req.name)
    .bind(&req.created_by)
    .bind(&now)
    .bind(&req.created_by)
    .bind(&now)
    .execute(&pool)
    .await?;

    let created = sqlx::query_as::<_, Division>("SELECT * FROM tr_divisions WHERE division_id = ?")
        .bind(res.last_insert_rowid())
        .fetch_one(&pool)
        .await?;

    Ok((StatusCode::CREATED, Json(created)))
}

// --- USERS ---

pub async fn list_users(
    State(pool): State<SqlitePool>,
) -> Result<Json<Vec<UserSummary>>, AppError> {
    let rows = sqlx::query_as::<_, UserSummary>(
        "SELECT u.user_id, u.username, u.full_name, u.division_id,
                d.name AS division_name, u.email, u.role, u.is_active
         FROM tr_users u
         JOIN tr_divisions d ON d.division_id = u.division_id
         WHERE u.is_active = 1
         ORDER BY u.user_id",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn get_user(
    State(pool): State<SqlitePool>,
    Path(id): Path<i64>,
) -> Result<Json<UserDetail>, AppError> {
    let user = sqlx::query_as::<_, UserDetail>(
        "SELECT u.user_id, u.username, u.full_name, u.division_id,
                d.name AS division_name, u.email, u.role, u.is_active,
                u.created_by, u.created_at, u.updated_by, u.updated_at
         FROM tr_users u
         JOIN tr_divisions d ON d.division_id = u.division_id
         WHERE u.user_id = ?",
    )
    .bind(id)
    .fetch_one(&pool)
    .await?;

    Ok(Json(user))
}

pub async fn create_user(
    State(pool): State<SqlitePool>,
    Json(req): Json<CreateUserReq>,
) -> Result<(StatusCode, Json<User>), AppError> {
    let now = now_str();
    let res = sqlx::query(
        "INSERT INTO tr_users (username, full_name, division_id, role, is_active, created_by, created_at, updated_by, updated_at)
         VALUES (?, ?, ?, ?, 1, ?, ?, ?, ?)",
    )
    .bind(&req.username)
    .bind(&req.full_name)
    .bind(req.division_id)
    .bind(&req.role)
    .bind(&req.created_by)
    .bind(&now)
    .bind(&req.created_by)
    .bind(&now)
    .execute(&pool)
    .await?;

    let created = sqlx::query_as::<_, User>("SELECT * FROM tr_users WHERE user_id = ?")
        .bind(res.last_insert_rowid())
        .fetch_one(&pool)
        .await?;

    Ok((StatusCode::CREATED, Json(created)))
}

// --- ITEMS ---

pub async fn list_items(
    State(pool): State<SqlitePool>,
) -> Result<Json<Vec<ItemSummary>>, AppError> {
    let rows = sqlx::query_as::<_, ItemSummary>(
        "SELECT item_id, sku, item_name, unit, is_active
         FROM tr_items
         WHERE is_active = 1
         ORDER BY item_id",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn get_item(
    State(pool): State<SqlitePool>,
    Path(id): Path<i64>,
) -> Result<Json<Item>, AppError> {
    let item = sqlx::query_as::<_, Item>("SELECT * FROM tr_items WHERE item_id = ?")
        .bind(id)
        .fetch_one(&pool)
        .await?;

    Ok(Json(item))
}

pub async fn create_item(
    State(pool): State<SqlitePool>,
    Json(req): Json<CreateItemReq>,
) -> Result<(StatusCode, Json<Item>), AppError> {
    let now = now_str();
    let res = sqlx::query(
        "INSERT INTO tr_items (sku, item_name, unit, is_active, created_by, created_at, updated_by, updated_at)
         VALUES (?, ?, ?, 1, ?, ?, ?, ?)",
    )
    .bind(&req.sku)
    .bind(&req.item_name)
    .bind(&req.unit)
    .bind(&req.created_by)
    .bind(&now)
    .bind(&req.created_by)
    .bind(&now)
    .execute(&pool)
    .await?;

    let created = sqlx::query_as::<_, Item>("SELECT * FROM tr_items WHERE item_id = ?")
        .bind(res.last_insert_rowid())
        .fetch_one(&pool)
        .await?;

    Ok((StatusCode::CREATED, Json(created)))
}

// --- INVENTORY & MOVEMENT AUDIT QUERIES ---

pub async fn get_stock_balance(
    State(pool): State<SqlitePool>,
    Query(filter): Query<StockBalanceFilter>,
) -> Result<Json<Vec<StockBalance>>, AppError> {
    let rows = sqlx::query_as::<_, StockBalance>(
        "SELECT
            inv.division_id,
            inv.item_id,
            CAST(inv.qty_on_hand AS REAL) AS qty_on_hand,
            CAST(COALESCE(mv.qty_intransit_in, 0) AS REAL) AS qty_intransit_in,
            CAST(COALESCE(mv.qty_intransit_out, 0) AS REAL) AS qty_intransit_out,
            d.code AS division_code,
            d.name AS division_name,
            d.is_central,
            it.sku,
            it.item_name,
            it.unit,
            it.is_active
         FROM tt_inventory inv
         JOIN tr_divisions d ON inv.division_id = d.division_id
         JOIN tr_items it ON inv.item_id = it.item_id
         LEFT JOIN (
            SELECT
                division_id,
                item_id,
                SUM(CASE WHEN movement_type = 'TRANSFER_IN' THEN qty_after ELSE 0 END) AS qty_intransit_in,
                SUM(CASE WHEN movement_type = 'TRANSFER_OUT' THEN qty_after ELSE 0 END) AS qty_intransit_out
            FROM tt_movement
            WHERE movement_type IN ('TRANSFER_IN', 'TRANSFER_OUT')
            GROUP BY division_id, item_id
         ) mv ON mv.division_id = inv.division_id
             AND mv.item_id = inv.item_id
         WHERE (?1 IS NULL OR inv.division_id = ?1)
           AND (?2 OR inv.qty_on_hand <> 0)
           AND (NOT ?3 OR COALESCE(mv.qty_intransit_in, 0) > 0
                       OR COALESCE(mv.qty_intransit_out, 0) > 0)
           AND (?4 IS NULL
                OR it.sku LIKE '%' || ?4 || '%'
                OR it.item_name LIKE '%' || ?4 || '%'
                OR d.code LIKE '%' || ?4 || '%'
                OR d.name LIKE '%' || ?4 || '%')
         ORDER BY d.code, it.sku",
    )
    .bind(filter.division_id)
    .bind(filter.include_zero)
    .bind(filter.only_in_transit)
    .bind(filter.search)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn get_inventory(
    State(pool): State<SqlitePool>,
    Query(filter): Query<InventoryFilter>,
) -> Result<Json<Vec<InventoryView>>, AppError> {
    let rows = sqlx::query_as::<_, InventoryView>(
        "SELECT
            inv.inventory_id,
            inv.division_id,
            d.code,
            d.name,
            inv.item_id,
            i.sku,
            i.item_name,
            i.unit,
            CAST(inv.qty_on_hand AS REAL) AS qty_on_hand,
            inv.updated_by,
            inv.updated_at
         FROM tt_inventory inv
         JOIN tr_divisions d ON d.division_id = inv.division_id
         JOIN tr_items i     ON i.item_id = inv.item_id
         WHERE (?1 IS NULL OR inv.division_id = ?1)
           AND (?2 IS NULL OR inv.item_id = ?2)
         ORDER BY d.code, i.sku",
    )
    .bind(filter.division_id)
    .bind(filter.item_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn get_movements(
    State(pool): State<SqlitePool>,
    Query(filter): Query<InventoryFilter>,
) -> Result<Json<Vec<MovementView>>, AppError> {
    let rows = sqlx::query_as::<_, MovementView>(
        "SELECT
            m.movement_id,
            m.transfer_id,
            t.transfer_no,
            m.transfer_detail_id,
            m.division_id,
            d.code,
            m.item_id,
            i.sku,
            i.item_name,
            m.movement_type,
            CAST(m.qty_change AS REAL) AS qty_change,
            CAST(m.qty_before AS REAL) AS qty_before,
            CAST(m.qty_after AS REAL) AS qty_after,
            m.created_by,
            m.created_at
         FROM tt_movement m
         JOIN ttm_transfers t ON t.transfer_id = m.transfer_id
         JOIN tr_divisions d  ON d.division_id = m.division_id
         JOIN tr_items i      ON i.item_id = m.item_id
         WHERE (?1 IS NULL OR m.division_id = ?1)
           AND (?2 IS NULL OR m.item_id = ?2)
         ORDER BY m.movement_id DESC",
    )
    .bind(filter.division_id)
    .bind(filter.item_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[cfg(test)]
mod tests {
    use super::get_stock_balance;
    use crate::models::StockBalanceFilter;
    use axum::{
        extract::{Query, State},
        Json,
    };
    use sqlx::{sqlite::SqlitePoolOptions, SqlitePool};

    async fn stock_balance_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::raw_sql(
            "CREATE TABLE tr_divisions (
                division_id INTEGER PRIMARY KEY,
                code TEXT NOT NULL,
                name TEXT NOT NULL,
                is_central BOOLEAN NOT NULL
             );
             CREATE TABLE tr_items (
                item_id INTEGER PRIMARY KEY,
                sku TEXT NOT NULL,
                item_name TEXT NOT NULL,
                unit TEXT NOT NULL,
                is_active BOOLEAN NOT NULL
             );
             CREATE TABLE tt_inventory (
                division_id INTEGER NOT NULL,
                item_id INTEGER NOT NULL,
                qty_on_hand DECIMAL(12, 2) NOT NULL
             );
             CREATE TABLE tt_movement (
                division_id INTEGER NOT NULL,
                item_id INTEGER NOT NULL,
                movement_type TEXT NOT NULL,
                qty_after DECIMAL(12, 2) NOT NULL
             );
             INSERT INTO tr_divisions VALUES
                (1, 'OPS', 'Operations', 0),
                (2, 'CENTRAL', 'Central', 1);
             INSERT INTO tr_items VALUES
                (1, 'SKU-123', 'Gloves', 'box', 1),
                (2, 'SKU-456', 'Masks', 'each', 0);
             INSERT INTO tt_inventory VALUES
                (1, 1, 25),
                (1, 2, 0),
                (2, 1, 0);
             INSERT INTO tt_movement VALUES
                (1, 1, 'TRANSFER_IN', 10),
                (2, 1, 'TRANSFER_OUT', 3);",
        )
        .execute(&pool)
        .await
        .unwrap();
        pool
    }

    #[tokio::test]
    async fn stock_balance_applies_filters_and_returns_full_rows() {
        let pool = stock_balance_pool().await;
        let Json(default_rows) = get_stock_balance(
            State(pool.clone()),
            Query(StockBalanceFilter {
                division_id: None,
                only_in_transit: false,
                include_zero: false,
                search: None,
            }),
        )
        .await
        .unwrap();
        assert_eq!(default_rows.len(), 1);
        assert_eq!(default_rows[0].division_id, 1);
        assert_eq!(default_rows[0].item_id, 1);
        assert_eq!(default_rows[0].qty_on_hand, 25.0);
        assert_eq!(default_rows[0].qty_intransit_in, 10.0);
        assert_eq!(default_rows[0].qty_intransit_out, 0.0);
        assert_eq!(default_rows[0].division_code, "OPS");
        assert_eq!(default_rows[0].division_name, "Operations");
        assert!(!default_rows[0].is_central);
        assert_eq!(default_rows[0].sku, "SKU-123");
        assert_eq!(default_rows[0].item_name, "Gloves");
        assert_eq!(default_rows[0].unit, "box");
        assert!(default_rows[0].is_active);

        let Json(zero_included_rows) = get_stock_balance(
            State(pool.clone()),
            Query(StockBalanceFilter {
                division_id: Some(1),
                only_in_transit: false,
                include_zero: true,
                search: None,
            }),
        )
        .await
        .unwrap();
        assert_eq!(zero_included_rows.len(), 2);
        assert_eq!(zero_included_rows[1].item_id, 2);
        assert_eq!(zero_included_rows[1].qty_on_hand, 0.0);
        assert!(!zero_included_rows[1].is_active);

        let Json(filtered_rows) = get_stock_balance(
            State(pool.clone()),
            Query(StockBalanceFilter {
                division_id: Some(2),
                only_in_transit: true,
                include_zero: true,
                search: Some("central".to_string()),
            }),
        )
        .await
        .unwrap();
        assert_eq!(filtered_rows.len(), 1);
        assert_eq!(filtered_rows[0].division_id, 2);
        assert_eq!(filtered_rows[0].qty_on_hand, 0.0);
        assert_eq!(filtered_rows[0].qty_intransit_out, 3.0);
        assert!(filtered_rows[0].is_central);

        let Json(no_matches) = get_stock_balance(
            State(pool.clone()),
            Query(StockBalanceFilter {
                division_id: None,
                only_in_transit: true,
                include_zero: false,
                search: Some("not found".to_string()),
            }),
        )
        .await
        .unwrap();
        assert!(no_matches.is_empty());

        pool.close().await;
    }
}
