use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use sqlx::{FromRow, Sqlite, SqlitePool, Transaction};

use crate::{
    error::AppError,
    models::{
        now_str, CancelTransferReq, ConsumeReq, QueryTransfer, QueryTransferItem,
        ReceiveTransferReq, SendTransferReq, StockIn, StockInItem, StockInReq, TransferDetail,
        TransferFilter, TransferHeader, TransferWithDetails,
    },
};

#[derive(FromRow)]
struct InvRow {
    inventory_id: i64,
    qty_on_hand: f64,
}

#[derive(FromRow)]
struct QueryTransferRow {
    transfer_id: i64,
    ref_number: Option<String>,
    status: String,
    sent_at: Option<String>,
    notes: Option<String>,
    from_division_id: Option<i64>,
    to_division_id: Option<i64>,
    created_by: String,
    item_id: Option<i64>,
    qty_sent: Option<f64>,
    item_notes: Option<String>,
}

#[derive(FromRow)]
struct StockInRow {
    stock_in_id: i64,
    ref_number: Option<String>,
    status: String,
    received_at: Option<String>,
    notes: Option<String>,
    created_by: String,
    to_division_id: Option<i64>,
    item_id: Option<i64>,
    qty: Option<f64>,
    item_notes: Option<String>,
}

/// Atomically updates `tt_inventory.qty_on_hand` and appends a ledger row in `tt_movement`.
#[allow(clippy::too_many_arguments)]
async fn apply_stock_movement(
    tx: &mut Transaction<'_, Sqlite>,
    transfer_id: i64,
    transfer_detail_id: i64,
    division_id: i64,
    item_id: i64,
    movement_type: &str,
    qty_delta: f64,
    actor: &str,
    now: &str,
) -> Result<(), AppError> {
    let existing = sqlx::query_as::<_, InvRow>(
        "SELECT inventory_id, CAST(qty_on_hand AS REAL) AS qty_on_hand
         FROM tt_inventory
         WHERE division_id = ? AND item_id = ?",
    )
    .bind(division_id)
    .bind(item_id)
    .fetch_optional(&mut **tx)
    .await?;

    let (qty_before, qty_after) = match existing {
        Some(inv) => {
            let after = inv.qty_on_hand + qty_delta;
            if after < 0.0 {
                return Err(AppError::BadRequest(format!(
                    "Insufficient stock for item_id {} in division_id {} (available: {}, requested: {})",
                    item_id,
                    division_id,
                    inv.qty_on_hand,
                    qty_delta.abs()
                )));
            }
            sqlx::query(
                "UPDATE tt_inventory SET qty_on_hand = ?, updated_by = ?, updated_at = ? WHERE inventory_id = ?",
            )
            .bind(after)
            .bind(actor)
            .bind(now)
            .bind(inv.inventory_id)
            .execute(&mut **tx)
            .await?;

            (inv.qty_on_hand, after)
        }
        None => {
            if qty_delta < 0.0 {
                return Err(AppError::BadRequest(format!(
                    "No stock available for item_id {} in division_id {}",
                    item_id, division_id
                )));
            }
            sqlx::query(
                "INSERT INTO tt_inventory (division_id, item_id, qty_on_hand, created_by, created_at, updated_by, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(division_id)
            .bind(item_id)
            .bind(qty_delta)
            .bind(actor)
            .bind(now)
            .bind(actor)
            .bind(now)
            .execute(&mut **tx)
            .await?;

            (0.0, qty_delta)
        }
    };

    sqlx::query(
        "INSERT INTO tt_movement (
            transfer_id, transfer_detail_id, item_id, division_id,
            movement_type, qty_change, qty_before, qty_after,
            created_by, created_at, updated_by, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(transfer_id)
    .bind(transfer_detail_id)
    .bind(item_id)
    .bind(division_id)
    .bind(movement_type)
    .bind(qty_delta)
    .bind(qty_before)
    .bind(qty_after)
    .bind(actor)
    .bind(now)
    .bind(actor)
    .bind(now)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

fn generate_transfer_no() -> String {
    format!("TRF-{}", Utc::now().format("%Y%m%d%H%M%S%3f"))
}

async fn fetch_transfer_with_details(
    pool: &SqlitePool,
    transfer_id: i64,
) -> Result<TransferWithDetails, AppError> {
    let header =
        sqlx::query_as::<_, TransferHeader>("SELECT * FROM ttm_transfers WHERE transfer_id = ?")
            .bind(transfer_id)
            .fetch_one(pool)
            .await?;

    let items = sqlx::query_as::<_, TransferDetail>(
        "SELECT
            transfer_detail_id,
            transfer_id,
            item_id,
            CAST(qty_sent AS REAL) AS qty_sent,
            CAST(qty_received AS REAL) AS qty_received,
            notes,
            created_by,
            created_at,
            updated_by,
            updated_at
         FROM ttd_transfers
         WHERE transfer_id = ?
         ORDER BY transfer_detail_id",
    )
    .bind(transfer_id)
    .fetch_all(pool)
    .await?;

    Ok(TransferWithDetails { header, items })
}

// --- GET ALL / GET BY ID ---

pub async fn list_transfers(
    State(pool): State<SqlitePool>,
    Query(filter): Query<TransferFilter>,
) -> Result<Json<Vec<TransferHeader>>, AppError> {
    let limit = match filter.limit {
        Some(limit) if limit > 0 => limit,
        Some(_) => {
            return Err(AppError::BadRequest(
                "limit must be a positive integer".into(),
            ));
        }
        None => 100,
    };

    let rows = sqlx::query_as::<_, TransferHeader>(
        "SELECT * FROM ttm_transfers
         WHERE (?1 IS NULL OR status = ?1)
           AND (?2 IS NULL OR to_division_id = ?2)
           AND (?3 IS NULL OR from_division_id = ?3)
         ORDER BY transfer_id DESC
         LIMIT ?4",
    )
    .bind(&filter.status)
    .bind(filter.to_division_id)
    .bind(filter.from_division_id)
    .bind(limit)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn list_stock_in(
    State(pool): State<SqlitePool>,
    Query(filter): Query<TransferFilter>,
) -> Result<Json<Vec<StockIn>>, AppError> {
    let limit = match filter.limit {
        Some(limit) if limit > 0 => limit,
        Some(_) => {
            return Err(AppError::BadRequest(
                "limit must be a positive integer".into(),
            ));
        }
        None => 100,
    };

    let rows = sqlx::query_as::<_, StockInRow>(
        "WITH filtered_stock_ins AS (
            SELECT transfer_id, ref_number, status, received_at, notes, created_by, to_division_id
            FROM ttm_transfers
            WHERE transfer_type = 'STOCK_IN'
            ORDER BY transfer_id DESC
            LIMIT ?
         )
         SELECT
            t.transfer_id AS stock_in_id,
            t.ref_number,
            t.status,
            strftime('%Y-%m-%d', t.received_at) AS received_at,
            t.notes,
            t.created_by,
            t.to_division_id,
            d.item_id,
            COALESCE(CAST(d.qty_received AS REAL), CAST(d.qty_sent AS REAL)) AS qty,
            d.notes AS item_notes
         FROM filtered_stock_ins t
         LEFT JOIN ttd_transfers d ON d.transfer_id = t.transfer_id
         ORDER BY t.transfer_id DESC, d.transfer_detail_id",
    )
    .bind(limit)
    .fetch_all(&pool)
    .await?;

    let mut stock_ins: Vec<StockIn> = Vec::new();
    for row in rows {
        if stock_ins.last().map(|stock_in| stock_in.stock_in_id) != Some(row.stock_in_id) {
            stock_ins.push(StockIn {
                stock_in_id: row.stock_in_id,
                ref_number: row.ref_number,
                status: row.status,
                received_at: row.received_at,
                notes: row.notes,
                created_by: row.created_by,
                to_division_id: row.to_division_id,
                items: Vec::new(),
            });
        }

        if let (Some(item_id), Some(qty)) = (row.item_id, row.qty) {
            stock_ins
                .last_mut()
                .expect("stock-in row was just inserted or matched")
                .items
                .push(StockInItem {
                    item_id,
                    qty,
                    notes: row.item_notes,
                });
        }
    }

    Ok(Json(stock_ins))
}

pub async fn list_query_transfers(
    State(pool): State<SqlitePool>,
    Query(filter): Query<TransferFilter>,
) -> Result<Json<Vec<QueryTransfer>>, AppError> {
    let limit = match filter.limit {
        Some(limit) if limit > 0 => limit,
        Some(_) => {
            return Err(AppError::BadRequest(
                "limit must be a positive integer".into(),
            ));
        }
        None => 100,
    };

    let rows = sqlx::query_as::<_, QueryTransferRow>(
        "WITH filtered_transfers AS (
            SELECT *
            FROM ttm_transfers
            WHERE (?1 IS NULL OR status = ?1)
              AND (?2 IS NULL OR to_division_id = ?2)
              AND (?3 IS NULL OR from_division_id = ?3)
            ORDER BY transfer_id DESC
            LIMIT ?4
         )
         SELECT
            t.transfer_id,
            t.ref_number,
            t.status,
            t.sent_at,
            t.notes,
            t.from_division_id,
            t.to_division_id,
            t.created_by,
            d.item_id,
            CAST(d.qty_sent AS REAL) AS qty_sent,
            d.notes AS item_notes
         FROM filtered_transfers t
         LEFT JOIN ttd_transfers d ON d.transfer_id = t.transfer_id
         ORDER BY t.transfer_id DESC, d.transfer_detail_id",
    )
    .bind(&filter.status)
    .bind(filter.to_division_id)
    .bind(filter.from_division_id)
    .bind(limit)
    .fetch_all(&pool)
    .await?;

    let mut transfers: Vec<QueryTransfer> = Vec::new();
    for row in rows {
        if transfers.last().map(|transfer| transfer.transfer_id) != Some(row.transfer_id) {
            transfers.push(QueryTransfer {
                transfer_id: row.transfer_id,
                ref_number: row.ref_number,
                status: row.status,
                sent_at: row.sent_at,
                notes: row.notes,
                from_division_id: row.from_division_id,
                to_division_id: row.to_division_id,
                created_by: row.created_by,
                items: Vec::new(),
            });
        }

        if let (Some(item_id), Some(qty_sent)) = (row.item_id, row.qty_sent) {
            transfers
                .last_mut()
                .expect("transfer row was just inserted or matched")
                .items
                .push(QueryTransferItem {
                    item_id,
                    qty_sent,
                    notes: row.item_notes,
                });
        }
    }

    Ok(Json(transfers))
}

pub async fn get_transfer(
    State(pool): State<SqlitePool>,
    Path(transfer_id): Path<i64>,
) -> Result<Json<TransferWithDetails>, AppError> {
    let data = fetch_transfer_with_details(&pool, transfer_id).await?;
    Ok(Json(data))
}

// --- 1. STOCK_IN (New Stock Arrival) ---

pub async fn stock_in(
    State(pool): State<SqlitePool>,
    Json(req): Json<StockInReq>,
) -> Result<(StatusCode, Json<TransferWithDetails>), AppError> {
    if req.items.is_empty() {
        return Err(AppError::BadRequest("At least one item is required".into()));
    }
    if req.received_at.trim().is_empty() {
        return Err(AppError::BadRequest("received_at is required".into()));
    }

    let now = now_str();
    let transfer_no = generate_transfer_no();
    let mut tx = pool.begin().await?;

    let hdr_res = sqlx::query(
        "INSERT INTO ttm_transfers (
            transfer_no, ref_number, transfer_type, from_division_id, to_division_id, status,
            received_by, received_at, notes, created_by, created_at, updated_by, updated_at
        ) VALUES (?, ?, 'STOCK_IN', NULL, ?, 'COMPLETED', ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&transfer_no)
    .bind(&req.ref_number)
    .bind(req.to_division_id)
    .bind(&req.created_by)
    .bind(&req.received_at)
    .bind(&req.notes)
    .bind(&req.created_by)
    .bind(&now)
    .bind(&req.created_by)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let transfer_id = hdr_res.last_insert_rowid();

    for line in &req.items {
        let det_res = sqlx::query(
            "INSERT INTO ttd_transfers (
                transfer_id, item_id, qty_sent, qty_received, notes,
                created_by, created_at, updated_by, updated_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(transfer_id)
        .bind(line.item_id)
        .bind(line.qty)
        .bind(line.qty)
        .bind(&line.notes)
        .bind(&req.created_by)
        .bind(&now)
        .bind(&req.created_by)
        .bind(&now)
        .execute(&mut *tx)
        .await?;

        apply_stock_movement(
            &mut tx,
            transfer_id,
            det_res.last_insert_rowid(),
            req.to_division_id,
            line.item_id,
            "IN",
            line.qty,
            &req.created_by,
            &req.received_at,
        )
        .await?;
    }

    tx.commit().await?;
    let result = fetch_transfer_with_details(&pool, transfer_id).await?;
    Ok((StatusCode::CREATED, Json(result)))
}

// --- 2. SEND TRANSFER (Division A -> Division B, Status: SENT) ---

pub async fn send_transfer(
    State(pool): State<SqlitePool>,
    Json(req): Json<SendTransferReq>,
) -> Result<(StatusCode, Json<TransferWithDetails>), AppError> {
    if req.items.is_empty() {
        return Err(AppError::BadRequest("At least one item is required".into()));
    }
    if req.from_division_id == req.to_division_id {
        return Err(AppError::BadRequest(
            "Source and destination divisions must be different".into(),
        ));
    }

    let now = now_str();
    let transfer_no = generate_transfer_no();
    let mut tx = pool.begin().await?;

    let hdr_res = sqlx::query(
        "INSERT INTO ttm_transfers (
            transfer_no, ref_number, transfer_type, from_division_id, to_division_id, status,
            sent_by, sent_at, notes, created_by, created_at, updated_by, updated_at
        ) VALUES (?, ?, 'TRANSFER', ?, ?, 'SENT', ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&transfer_no)
    .bind(&req.ref_number)
    .bind(req.from_division_id)
    .bind(req.to_division_id)
    .bind(&req.sent_by)
    .bind(&now)
    .bind(&req.notes)
    .bind(&req.sent_by)
    .bind(&now)
    .bind(&req.sent_by)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let transfer_id = hdr_res.last_insert_rowid();

    for line in &req.items {
        let det_res = sqlx::query(
            "INSERT INTO ttd_transfers (
                transfer_id, item_id, qty_sent, qty_received, notes,
                created_by, created_at, updated_by, updated_at
            ) VALUES (?, ?, ?, NULL, ?, ?, ?, ?, ?)",
        )
        .bind(transfer_id)
        .bind(line.item_id)
        .bind(line.qty)
        .bind(&line.notes)
        .bind(&req.sent_by)
        .bind(&now)
        .bind(&req.sent_by)
        .bind(&now)
        .execute(&mut *tx)
        .await?;

        apply_stock_movement(
            &mut tx,
            transfer_id,
            det_res.last_insert_rowid(),
            req.from_division_id,
            line.item_id,
            "TRANSFER_OUT",
            -line.qty,
            &req.sent_by,
            &now,
        )
        .await?;
    }

    tx.commit().await?;
    let result = fetch_transfer_with_details(&pool, transfer_id).await?;
    Ok((StatusCode::CREATED, Json(result)))
}

// --- 3. RECEIVE TRANSFER (Division B Confirms Receipt, Status: RECEIVED) ---

pub async fn receive_transfer(
    State(pool): State<SqlitePool>,
    Path(transfer_id): Path<i64>,
    Json(req): Json<ReceiveTransferReq>,
) -> Result<Json<TransferWithDetails>, AppError> {
    let now = now_str();
    let mut tx = pool.begin().await?;

    let header =
        sqlx::query_as::<_, TransferHeader>("SELECT * FROM ttm_transfers WHERE transfer_id = ?")
            .bind(transfer_id)
            .fetch_one(&mut *tx)
            .await?;

    if header.transfer_type != "TRANSFER" {
        return Err(AppError::BadRequest(
            "Only TRANSFER transactions can be received".into(),
        ));
    }
    if header.status != "SENT" {
        return Err(AppError::BadRequest(format!(
            "Cannot receive transfer in '{}' status (must be 'SENT')",
            header.status
        )));
    }

    let to_division_id = header
        .to_division_id
        .ok_or_else(|| AppError::BadRequest("Missing to_division_id on transfer".into()))?;

    for line in &req.items {
        let detail = sqlx::query_as::<_, TransferDetail>(
            "SELECT
                transfer_detail_id,
                transfer_id,
                item_id,
                CAST(qty_sent AS REAL) AS qty_sent,
                CAST(qty_received AS REAL) AS qty_received,
                notes,
                created_by,
                created_at,
                updated_by,
                updated_at
             FROM ttd_transfers
             WHERE transfer_detail_id = ? AND transfer_id = ?",
        )
        .bind(line.transfer_detail_id)
        .bind(transfer_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| {
            AppError::BadRequest(format!(
                "transfer_detail_id {} does not belong to transfer_id {}",
                line.transfer_detail_id, transfer_id
            ))
        })?;

        sqlx::query(
            "UPDATE ttd_transfers
             SET qty_received = ?, notes = COALESCE(?, notes), updated_by = ?, updated_at = ?
             WHERE transfer_detail_id = ?",
        )
        .bind(line.qty_received)
        .bind(&line.notes)
        .bind(&req.received_by)
        .bind(&now)
        .bind(line.transfer_detail_id)
        .execute(&mut *tx)
        .await?;

        if line.qty_received > 0.0 {
            apply_stock_movement(
                &mut tx,
                transfer_id,
                detail.transfer_detail_id,
                to_division_id,
                detail.item_id,
                "TRANSFER_IN",
                line.qty_received,
                &req.received_by,
                &now,
            )
            .await?;
        }
    }

    sqlx::query(
        "UPDATE ttm_transfers
         SET status = 'RECEIVED', received_by = ?, received_at = ?, updated_by = ?, updated_at = ?
         WHERE transfer_id = ?",
    )
    .bind(&req.received_by)
    .bind(&now)
    .bind(&req.received_by)
    .bind(&now)
    .bind(transfer_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    let result = fetch_transfer_with_details(&pool, transfer_id).await?;
    Ok(Json(result))
}

// --- 4. CONSUME ITEMS (Used / Gone, Status: COMPLETED) ---

pub async fn consume_items(
    State(pool): State<SqlitePool>,
    Json(req): Json<ConsumeReq>,
) -> Result<(StatusCode, Json<TransferWithDetails>), AppError> {
    if req.items.is_empty() {
        return Err(AppError::BadRequest("At least one item is required".into()));
    }

    let now = now_str();
    let transfer_no = generate_transfer_no();
    let mut tx = pool.begin().await?;

    let hdr_res = sqlx::query(
        "INSERT INTO ttm_transfers (
            transfer_no, ref_number, transfer_type, from_division_id, to_division_id, status,
            sent_by, sent_at, notes, created_by, created_at, updated_by, updated_at
        ) VALUES (?, ?, 'CONSUME', ?, NULL, 'COMPLETED', ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&transfer_no)
    .bind(&req.ref_number)
    .bind(req.from_division_id)
    .bind(&req.created_by)
    .bind(&now)
    .bind(&req.notes)
    .bind(&req.created_by)
    .bind(&now)
    .bind(&req.created_by)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let transfer_id = hdr_res.last_insert_rowid();

    for line in &req.items {
        let det_res = sqlx::query(
            "INSERT INTO ttd_transfers (
                transfer_id, item_id, qty_sent, qty_received, notes,
                created_by, created_at, updated_by, updated_at
            ) VALUES (?, ?, ?, NULL, ?, ?, ?, ?, ?)",
        )
        .bind(transfer_id)
        .bind(line.item_id)
        .bind(line.qty)
        .bind(&line.notes)
        .bind(&req.created_by)
        .bind(&now)
        .bind(&req.created_by)
        .bind(&now)
        .execute(&mut *tx)
        .await?;

        apply_stock_movement(
            &mut tx,
            transfer_id,
            det_res.last_insert_rowid(),
            req.from_division_id,
            line.item_id,
            "CONSUME",
            -line.qty,
            &req.created_by,
            &now,
        )
        .await?;
    }

    tx.commit().await?;
    let result = fetch_transfer_with_details(&pool, transfer_id).await?;
    Ok((StatusCode::CREATED, Json(result)))
}

// --- 5. CANCEL SENT TRANSFER (Restores Stock to Sending Division) ---

pub async fn cancel_transfer(
    State(pool): State<SqlitePool>,
    Path(transfer_id): Path<i64>,
    Json(req): Json<CancelTransferReq>,
) -> Result<Json<TransferWithDetails>, AppError> {
    let now = now_str();
    let mut tx = pool.begin().await?;

    let header =
        sqlx::query_as::<_, TransferHeader>("SELECT * FROM ttm_transfers WHERE transfer_id = ?")
            .bind(transfer_id)
            .fetch_one(&mut *tx)
            .await?;

    if header.transfer_type != "TRANSFER" || header.status != "SENT" {
        return Err(AppError::BadRequest(
            "Only SENT transfers can be cancelled".into(),
        ));
    }

    let from_division_id = header
        .from_division_id
        .ok_or_else(|| AppError::BadRequest("Missing from_division_id".into()))?;

    let details = sqlx::query_as::<_, TransferDetail>(
        "SELECT
            transfer_detail_id,
            transfer_id,
            item_id,
            CAST(qty_sent AS REAL) AS qty_sent,
            CAST(qty_received AS REAL) AS qty_received,
            notes,
            created_by,
            created_at,
            updated_by,
            updated_at
         FROM ttd_transfers
         WHERE transfer_id = ?",
    )
    .bind(transfer_id)
    .fetch_all(&mut *tx)
    .await?;

    for detail in &details {
        // Restore deducted stock back to the sending division
        apply_stock_movement(
            &mut tx,
            transfer_id,
            detail.transfer_detail_id,
            from_division_id,
            detail.item_id,
            "TRANSFER_IN",
            detail.qty_sent,
            &req.updated_by,
            &now,
        )
        .await?;
    }

    sqlx::query(
        "UPDATE ttm_transfers
         SET status = 'CANCELLED', notes = COALESCE(?, notes), updated_by = ?, updated_at = ?
         WHERE transfer_id = ?",
    )
    .bind(&req.notes)
    .bind(&req.updated_by)
    .bind(&now)
    .bind(transfer_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    let result = fetch_transfer_with_details(&pool, transfer_id).await?;
    Ok(Json(result))
}

#[cfg(test)]
mod tests {
    use super::list_stock_in;
    use crate::models::TransferFilter;
    use axum::extract::{Query, State};
    use sqlx::sqlite::SqlitePoolOptions;

    #[tokio::test]
    async fn lists_limited_stock_ins_with_grouped_items() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::raw_sql(
            "CREATE TABLE ttm_transfers (
                transfer_id INTEGER PRIMARY KEY,
                transfer_type TEXT NOT NULL,
                ref_number TEXT,
                status TEXT NOT NULL,
                received_at TEXT,
                notes TEXT,
                created_by TEXT NOT NULL,
                to_division_id INTEGER
             );
             CREATE TABLE ttd_transfers (
                transfer_detail_id INTEGER PRIMARY KEY,
                transfer_id INTEGER NOT NULL,
                item_id INTEGER NOT NULL,
                qty_sent REAL NOT NULL,
                qty_received REAL,
                notes TEXT
             );
             INSERT INTO ttm_transfers VALUES
                (1, 'STOCK_IN', 'RCV-OLD', 'COMPLETED', '2026-12-23', NULL, 'Jane Doe', 1),
                (2, 'STOCK_IN', 'RCV-001', 'COMPLETED', '2026-12-24 09:30:00', 'Supplier A', 'Jane Doe', 1),
                (3, 'TRANSFER', 'TRF-001', 'RECEIVED', '2026-12-24', NULL, 'Jane Doe', 1);
             INSERT INTO ttd_transfers VALUES
                (1, 2, 42, 10, 10, 'Optional item note'),
                (2, 2, 43, 3, NULL, NULL),
                (3, 1, 44, 1, 1, NULL);",
        )
        .execute(&pool)
        .await
        .unwrap();

        let response = list_stock_in(
            State(pool.clone()),
            Query(TransferFilter {
                status: None,
                to_division_id: None,
                from_division_id: None,
                limit: Some(1),
            }),
        )
        .await
        .unwrap();

        assert_eq!(response.0.len(), 1);
        let stock_in = &response.0[0];
        assert_eq!(stock_in.stock_in_id, 2);
        assert_eq!(stock_in.ref_number.as_deref(), Some("RCV-001"));
        assert_eq!(stock_in.received_at.as_deref(), Some("2026-12-24"));
        assert_eq!(stock_in.to_division_id, Some(1));
        assert_eq!(stock_in.items.len(), 2);
        assert_eq!(stock_in.items[0].item_id, 42);
        assert_eq!(stock_in.items[0].qty, 10.0);
        assert_eq!(
            stock_in.items[0].notes.as_deref(),
            Some("Optional item note")
        );
        assert_eq!(stock_in.items[1].item_id, 43);
        assert_eq!(stock_in.items[1].qty, 3.0);

        pool.close().await;
    }
}
