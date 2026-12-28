use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

pub fn now_str() -> String {
    Utc::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

// ============================================================================
// 1. MASTER MODELS (tr_)
// ============================================================================

#[derive(Debug, Serialize, FromRow)]
pub struct Division {
    pub division_id: i64,
    pub code: String,
    pub name: String,
    pub is_central: bool,
    pub is_active: bool,
    pub created_by: String,
    pub created_at: String,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct DivisionSummary {
    pub division_id: i64,
    pub code: String,
    pub name: String,
    pub is_central: bool,
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
pub struct CreateDivisionReq {
    pub code: String,
    pub name: String,
    pub created_by: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct User {
    pub user_id: i64,
    pub username: String,
    pub full_name: String,
    pub division_id: i64,
    pub email: Option<String>,
    pub role: String,
    pub is_active: bool,
    pub created_by: String,
    pub created_at: String,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct UserSummary {
    pub user_id: i64,
    pub username: String,
    pub full_name: String,
    pub division_id: i64,
    pub division_name: String,
    pub email: Option<String>,
    pub role: String,
    pub is_active: bool,
}

#[derive(Debug, Serialize, FromRow)]
pub struct UserDetail {
    pub user_id: i64,
    pub username: String,
    pub full_name: String,
    pub division_id: i64,
    pub division_name: String,
    pub email: Option<String>,
    pub role: String,
    pub is_active: bool,
    pub created_by: String,
    pub created_at: String,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserReq {
    pub username: String,
    pub full_name: String,
    pub division_id: i64,
    pub role: String,
    pub created_by: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct Item {
    pub item_id: i64,
    pub sku: String,
    pub item_name: String,
    pub unit: String,
    pub is_active: bool,
    pub created_by: String,
    pub created_at: String,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct ItemSummary {
    pub item_id: i64,
    pub sku: String,
    pub item_name: String,
    pub unit: String,
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
pub struct CreateItemReq {
    pub sku: String,
    pub item_name: String,
    pub unit: String,
    pub created_by: String,
}

// ============================================================================
// 2. TRANSFER HEADER & DETAIL MODELS (ttm_ & ttd_)
// ============================================================================

#[derive(Debug, Serialize, FromRow)]
pub struct TransferHeader {
    pub transfer_id: i64,
    pub transfer_no: String,
    pub ref_number: Option<String>,
    pub transfer_type: String,
    pub from_division_id: Option<i64>,
    pub to_division_id: Option<i64>,
    pub status: String,
    pub sent_by: Option<String>,
    pub sent_at: Option<String>,
    pub received_by: Option<String>,
    pub received_at: Option<String>,
    pub notes: Option<String>,
    pub created_by: String,
    pub created_at: String,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct TransferDetail {
    pub transfer_detail_id: i64,
    pub transfer_id: i64,
    pub item_id: i64,
    pub qty_sent: f64,
    pub qty_received: Option<f64>,
    pub notes: Option<String>,
    pub created_by: String,
    pub created_at: String,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize)]
pub struct TransferWithDetails {
    #[serde(flatten)]
    pub header: TransferHeader,
    pub items: Vec<TransferDetail>,
}

#[derive(Debug, Serialize)]
pub struct QueryTransferItem {
    pub item_id: i64,
    pub qty_sent: f64,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct QueryTransfer {
    pub transfer_id: i64,
    pub ref_number: Option<String>,
    pub status: String,
    pub sent_at: Option<String>,
    pub notes: Option<String>,
    pub from_division_id: Option<i64>,
    pub to_division_id: Option<i64>,
    pub created_by: String,
    pub items: Vec<QueryTransferItem>,
}

#[derive(Debug, Serialize)]
pub struct StockInItem {
    pub item_id: i64,
    pub qty: f64,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct StockIn {
    pub stock_in_id: i64,
    pub ref_number: Option<String>,
    pub status: String,
    pub received_at: Option<String>,
    pub notes: Option<String>,
    pub created_by: String,
    pub to_division_id: Option<i64>,
    pub items: Vec<StockInItem>,
}

// ============================================================================
// 3. TRANSACTION REQUEST PAYLOADS
// ============================================================================

#[derive(Debug, Deserialize)]
pub struct TransferLineInput {
    pub item_id: i64,
    pub qty: f64,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct StockInReq {
    pub to_division_id: i64,
    pub received_at: String,
    pub ref_number: Option<String>,
    pub notes: Option<String>,
    pub created_by: String,
    pub items: Vec<TransferLineInput>,
}

#[derive(Debug, Deserialize)]
pub struct SendTransferReq {
    pub from_division_id: i64,
    pub to_division_id: i64,
    pub ref_number: Option<String>,
    pub notes: Option<String>,
    pub sent_by: String,
    pub items: Vec<TransferLineInput>,
}

#[derive(Debug, Deserialize)]
pub struct TransferFilter {
    pub status: Option<String>,
    pub to_division_id: Option<i64>,
    pub from_division_id: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ReceiveLineInput {
    pub transfer_detail_id: i64,
    pub qty_received: f64,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ReceiveTransferReq {
    pub received_by: String,
    pub items: Vec<ReceiveLineInput>,
}

#[derive(Debug, Deserialize)]
pub struct ConsumeReq {
    pub from_division_id: i64,
    pub ref_number: Option<String>,
    pub notes: Option<String>,
    pub created_by: String,
    pub items: Vec<TransferLineInput>,
}

#[derive(Debug, Deserialize)]
pub struct CancelTransferReq {
    pub updated_by: String,
    pub notes: Option<String>,
}

// ============================================================================
// 4. INVENTORY & MOVEMENT READ MODELS (tt_)
// ============================================================================

#[derive(Debug, Deserialize)]
pub struct InventoryFilter {
    pub division_id: Option<i64>,
    pub item_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct StockBalanceFilter {
    pub division_id: Option<i64>,
    #[serde(default)]
    pub only_in_transit: bool,
    #[serde(default)]
    pub include_zero: bool,
    pub search: Option<String>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct StockBalance {
    pub division_id: i64,
    pub item_id: i64,
    pub qty_on_hand: f64,
    pub qty_intransit_in: f64,
    pub qty_intransit_out: f64,
    pub division_code: String,
    pub division_name: String,
    pub is_central: bool,
    pub sku: String,
    pub item_name: String,
    pub unit: String,
    pub is_active: bool,
}

#[derive(Debug, Serialize, FromRow)]
pub struct InventoryView {
    pub inventory_id: i64,
    pub division_id: i64,
    pub code: String,
    pub name: String,
    pub item_id: i64,
    pub sku: String,
    pub item_name: String,
    pub unit: String,
    pub qty_on_hand: f64,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct MovementView {
    pub movement_id: i64,
    pub transfer_id: i64,
    pub transfer_no: String,
    pub transfer_detail_id: i64,
    pub division_id: i64,
    pub code: String,
    pub item_id: i64,
    pub sku: String,
    pub item_name: String,
    pub movement_type: String,
    pub qty_change: f64,
    pub qty_before: f64,
    pub qty_after: f64,
    pub created_by: String,
    pub created_at: String,
}
