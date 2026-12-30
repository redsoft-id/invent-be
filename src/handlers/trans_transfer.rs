use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use sqlx::SqlitePool;

use crate::{
    error::AppError,
    models::{
        now_str, CancelTransferReq, ReceiveTransferReq, SendTransferReq, TransferDetail,
        TransferHeader, TransferWithDetails,
    },
};

use super::transfers::{apply_stock_movement, fetch_transfer_with_details, generate_transfer_no};

// --- 2. SEND TRANSFER (Division A -> Division B, Status: PENDING) ---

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
        ) VALUES (?, ?, 'TRANSFER', ?, ?, 'PENDING', ?, ?, ?, ?, ?, ?, ?)",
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
    if header.status != "PENDING" && header.status != "SENT" {
        return Err(AppError::BadRequest(format!(
            "Cannot receive transfer in '{}' status (must be 'PENDING')",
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

// --- 5. CANCEL PENDING TRANSFER (Restores Stock to Sending Division) ---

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

    if header.transfer_type != "TRANSFER"
        || (header.status != "PENDING" && header.status != "SENT")
    {
        return Err(AppError::BadRequest(
            "Only PENDING transfers can be cancelled".into(),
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
