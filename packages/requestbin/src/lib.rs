//! Requestbin - Universal HTTP Testing Server
//!
//! A comprehensive Axum-based test server for HTTP client development and testing.
//! Provides endpoints for all HTTP methods with request/response logging.

use std::collections::HashMap;
use std::net::SocketAddr;

use axum::{
    Router,
    body::Body,
    extract::{Form, Json},
    http::{HeaderMap, StatusCode, Request},
    middleware::{self, Next, map_response},
    response::{Json as ResponseJson, Response},
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use tokio::task::JoinHandle;

pub mod types;
pub mod handlers;
pub mod middleware;

pub use types::*;
pub use handlers::*;
pub use middleware::*;

/// Requestbin server configuration
#[derive(Debug, Clone)]
pub struct RequestbinConfig {
    pub addr: SocketAddr,
    pub enable_logging: bool,
    pub enable_alt_svc: bool,
}

impl Default for RequestbinConfig {
    fn default() -> Self {
        Self {
            addr: SocketAddr::from(([127, 0, 0, 1], 3030)),
            enable_logging: true,
            enable_alt_svc: true,
        }
    }
}

/// Requestbin server instance
pub struct RequestbinServer {
    pub addr: SocketAddr,
    pub handle: JoinHandle<()>,
}

impl RequestbinServer {
    /// Start a new requestbin server with default configuration
    pub async fn start() -> Result<Self, Box<dyn std::error::Error>> {
        Self::start_with_config(RequestbinConfig::default()).await
    }

    /// Start a requestbin server with custom configuration
    pub async fn start_with_config(config: RequestbinConfig) -> Result<Self, Box<dyn std::error::Error>> {
        let mut app = Router::new()
            .route("/hello", get(handle_get_hello))
            .route("/test", post(handle_post))
            .route("/put/json", put(handle_put_json))
            .route("/put/form", put(handle_put_form))
            .route("/put/binary", put(handle_put_binary))
            .route("/download/file.csv", get(handle_csv_download))
            .route("/download/large-file.bin", get(handle_large_file_download));

        if config.enable_logging {
            app = app.layer(middleware::from_fn(requestbin_logger));
        }

        if config.enable_alt_svc {
            app = app.layer(map_response(add_alt_svc_header));
        }

        println!("🌍 Requestbin server starting on http://{}", config.addr);

        let listener = tokio::net::TcpListener::bind(config.addr).await?;
        let actual_addr = listener.local_addr()?;
        
        let server_handle = tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .unwrap();
        });

        // Give server time to start
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;

        Ok(RequestbinServer {
            addr: actual_addr,
            handle: server_handle,
        })
    }

    /// Get the base URL for this server
    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Get a specific endpoint URL
    pub fn url(&self, path: &str) -> String {
        let path = if path.starts_with('/') { path } else { &format!("/{}", path) };
        format!("{}{}", self.base_url(), path)
    }

    /// Stop the server
    pub fn stop(self) {
        self.handle.abort();
    }
}