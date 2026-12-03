use axum::{routing::get, Router};
use std::net::SocketAddr;

#[tokio::main]
async fn main() {
    let app = Router::new().route("/", get(|| async { "VeriRoute V1 Shadow API Truth Board" }));

    let addr = SocketAddr::from(([127, 0, 0, 1], 3000));
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    println!("VeriRoute Gateway running on http://127.0.0.1:3000");
    axum::serve(listener, app).await.unwrap();
}
