use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use sqlx::SqlitePool;

use crate::{
    error::AppError,
    models::{
        now_str, CreateDivisionReq, CreateItemReq, CreateUserReq, Division, InventoryFilter,
        InventoryView, Item, MovementView, User,
    },
};

// --- DIVISIONS ---

pub async fn list_divisions(State(pool): State<SqlitePool>) -> Result<Json<Vec<Division>>, AppError> {
    let rows = sqlx::query_as::<_, Division>(
        "SELECT * FROM tr_divisions WHERE is_active = 1 ORDER BY division_id",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_division(
    State(pool): State<SqlitePool>,
    Json(req): Json<CreateDivisionReq>,
) -> Result<(StatusCode, Json<Division>), AppError> {
    let now = now_str();
    let res = sqlx::query(
        "INSERT INTO tr_divisions (division_code, division_name, is_active, created_by, created_at, updated_by, updated_at)
         VALUES (?, ?, 1, ?, ?, ?, ?)",
    )
    .bind(&req.division_code)
    .bind(&req.division_name)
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

pub async fn list_users(State(pool): State<SqlitePool>) -> Result<Json<Vec<User>>, AppError> {
    let rows = sqlx::query_as::<_, User>(
        "SELECT * FROM tr_users WHERE is_active = 1 ORDER BY user_id",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_user(
    State(pool): State<SqlitePool>,
    Json(req): Json<CreateUserReq>,
) -> Result<(StatusCode, Json<User>), AppError> {
    let now = now_str();
    let res = sqlx::query(
        "INSERT INTO tr_users (username, full_name, division_id, is_active, created_by, created_at, updated_by, updated_at)
         VALUES (?, ?, ?, 1, ?, ?, ?, ?)",
    )
    .bind(&req.username)
    .bind(&req.full_name)
    .bind(req.division_id)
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

pub async fn list_items(State(pool): State<SqlitePool>) -> Result<Json<Vec<Item>>, AppError> {
    let rows = sqlx::query_as::<_, Item>(
        "SELECT * FROM tr_items WHERE is_active = 1 ORDER BY item_id",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_item(
    State(pool): State<SqlitePool>,
    Json(req): Json<CreateItemReq>,
) -> Result<(StatusCode, Json<Item>), AppError> {
    let now = now_str();
    let res = sqlx::query(
        "INSERT INTO tr_items (item_code, item_name, unit, is_active, created_by, created_at, updated_by, updated_at)
         VALUES (?, ?, ?, 1, ?, ?, ?, ?)",
    )
    .bind(&req.item_code)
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
            d.division_code,
            d.division_name,
            inv.item_id,
            i.item_code,
            i.item_name,
            i.unit,
            inv.qty_on_hand,
            inv.updated_by,
            inv.updated_at
         FROM tt_inventory inv
         JOIN tr_divisions d ON d.division_id = inv.division_id
         JOIN tr_items i     ON i.item_id = inv.item_id
         WHERE (?1 IS NULL OR inv.division_id = ?1)
           AND (?2 IS NULL OR inv.item_id = ?2)
         ORDER BY d.division_code, i.item_code",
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
            d.division_code,
            m.item_id,
            i.item_code,
            i.item_name,
            m.movement_type,
            m.qty_change,
            m.qty_before,
            m.qty_after,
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