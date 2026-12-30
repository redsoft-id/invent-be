mod db;
mod error;
mod handlers;
mod models;

use axum::{
    body::{to_bytes, Body},
    extract::Request,
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use handlers::{dashboard, master, stock_movement_ledger, trans_transfer, transfers};
use std::env;

async fn log_request(request: Request, next: Next) -> Response {
    let (parts, body) = request.into_parts();
    let method = parts.method.clone();
    let uri = parts.uri.clone();
    let body = match to_bytes(body, 2 * 1024 * 1024).await {
        Ok(body) => body,
        Err(error) => {
            eprintln!(
                "Failed to read request body for {} {}: {}",
                method, uri, error
            );
            return (StatusCode::BAD_REQUEST, "Unable to read request body").into_response();
        }
    };

    if body.is_empty() {
        println!("API called: {} {} params=<none>", method, uri);
    } else {
        println!(
            "API called: {} {} params={}",
            method,
            uri,
            String::from_utf8_lossy(&body)
        );
    }

    next.run(Request::from_parts(parts, Body::from(body))).await
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    let database_url =
        env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite:inventory.db".to_string());
    let server_addr = env::var("SERVER_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".to_string());

    let pool = db::init_pool(&database_url)
        .await
        .expect("Failed to initialize SQLite database pool");

    let app = Router::new()
        .route("/dashboard", get(dashboard::get_dashboard))
        // Master routes (tr_)
        .route(
            "/divisions",
            get(master::list_divisions).post(master::create_division),
        )
        .route("/divisions/{id}", get(master::get_division))
        .route("/users", get(master::list_users).post(master::create_user))
        .route("/users/{id}", get(master::get_user))
        .route("/items", get(master::list_items).post(master::create_item))
        .route("/items/{id}", get(master::get_item))
        // Transaction routes (ttm_ & ttd_)
        .route("/qtransfers", get(transfers::list_query_transfers))
        .route("/transfers", get(transfers::list_transfers))
        .route("/transfers/{id}", get(transfers::get_transfer))
        .route(
            "/transfers/stock-in",
            get(transfers::list_stock_in).post(transfers::stock_in),
        )
        .route("/transfers/send", post(trans_transfer::send_transfer))
        .route(
            "/transfers/{id}/receive",
            post(trans_transfer::receive_transfer),
        )
        .route(
            "/transfers/{id}/cancel",
            post(trans_transfer::cancel_transfer),
        )
        .route("/transfers/consume", post(transfers::consume_items))
        // Stock & Movement audit routes (tt_)
        .route("/stock-balance", get(master::get_stock_balance))
        .route("/inventory", get(master::get_inventory))
        .route("/movements", get(master::get_movements))
        .route(
            "/stock-movement-ledger",
            get(stock_movement_ledger::list_stock_movement_ledger),
        )
        .with_state(pool)
        .layer(middleware::from_fn(log_request));

    let listener = tokio::net::TcpListener::bind(&server_addr)
        .await
        .expect("Failed to bind server address");

    println!("Office Inventory API listening on http://{}", server_addr);
    println!("Available endpoints:");
    for (method, path) in [
        ("GET", "/dashboard?role={role}&division_id={id}"),
        ("GET, POST", "/divisions"),
        ("GET", "/divisions/{id}"),
        ("GET, POST", "/users"),
        ("GET", "/users/{id}"),
        ("GET, POST", "/items"),
        ("GET", "/items/{id}"),
        ("GET", "/transfers"),
        ("GET", "/qtransfers"),
        ("GET", "/transfers/{id}"),
        ("GET, POST", "/transfers/stock-in"),
        ("POST", "/transfers/send"),
        ("POST", "/transfers/{id}/receive"),
        ("POST", "/transfers/{id}/cancel"),
        ("POST", "/transfers/consume"),
        ("GET", "/stock-balance?division_id={id}"),
        ("GET", "/inventory"),
        ("GET", "/movements"),
        ("GET", "/stock-movement-ledger"),
    ] {
        println!("  {} {}", method, path);
    }

    axum::serve(listener, app).await.unwrap();
}
