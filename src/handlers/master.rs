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
        InventoryFilter, InventoryView, Item, ItemSummary, MovementView, User, UserDetail,
        UserSummary,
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
