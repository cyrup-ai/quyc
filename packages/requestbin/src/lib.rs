//! Requestbin - Universal HTTP Testing Server
//!
//! A comprehensive Axum-based test server for HTTP client development and testing.
//! Provides endpoints for all HTTP methods with request/response logging.

use std::net::SocketAddr;
use std::time::Duration;

use axum::{
    Router,
    middleware::{self as axum_middleware, map_response},
    routing::{get, post, put},
};
use tokio::task::JoinHandle;
use tracing::debug;

pub mod handlers;
pub mod middleware;
pub mod types;

pub use handlers::*;
pub use middleware::{add_alt_svc_header, requestbin_logger};
pub use types::*;

/// Custom error type for RequestbinServer operations
#[derive(Debug)]
pub enum RequestbinError {
    /// Failed to bind to the specified address
    BindFailure(std::io::Error),
    /// Server startup timed out
    StartupTimeout,
    /// Health check failed - server not responding
    HealthCheckFailed(String),
    /// Server task panicked during startup
    TaskPanic(String),
    /// HTTP request error during health check
    HttpError(reqwest::Error),
}

impl std::fmt::Display for RequestbinError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RequestbinError::BindFailure(e) => write!(f, "Failed to bind server: {}", e),
            RequestbinError::StartupTimeout => write!(f, "Server startup timed out"),
            RequestbinError::HealthCheckFailed(msg) => write!(f, "Health check failed: {}", msg),
            RequestbinError::TaskPanic(msg) => write!(f, "Server task panicked: {}", msg),
            RequestbinError::HttpError(e) => write!(f, "HTTP request error: {}", e),
        }
    }
}

impl std::error::Error for RequestbinError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RequestbinError::BindFailure(e) => Some(e),
            RequestbinError::HttpError(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for RequestbinError {
    fn from(error: std::io::Error) -> Self {
        RequestbinError::BindFailure(error)
    }
}

impl From<reqwest::Error> for RequestbinError {
    fn from(error: reqwest::Error) -> Self {
        RequestbinError::HttpError(error)
    }
}

impl From<tokio::task::JoinError> for RequestbinError {
    fn from(error: tokio::task::JoinError) -> Self {
        RequestbinError::TaskPanic(error.to_string())
    }
}

/// Requestbin server configuration
#[derive(Debug, Clone)]
pub struct RequestbinConfig {
    pub addr: SocketAddr,
    pub enable_logging: bool,
    pub enable_alt_svc: bool,
}

impl Default for RequestbinConfig {
    fn default() -> Self {
        // Use random port in range 40000-50000 to avoid conflicts
        use rand::Rng;
        let mut rng = rand::thread_rng();
        let port = rng.gen_range(40000..50000);
        Self {
            addr: SocketAddr::from(([127, 0, 0, 1], port)),
            enable_logging: true,
            enable_alt_svc: true,
        }
    }
}

/// Requestbin server instance
pub struct RequestbinServer {
    pub addr: SocketAddr,
    pub handle: JoinHandle<std::io::Result<()>>,
}

impl RequestbinServer {
    /// Start a new requestbin server with default configuration
    pub async fn start() -> Result<Self, RequestbinError> {
        Self::start_with_config(RequestbinConfig::default()).await
    }

    /// Start a requestbin server with custom configuration
    pub async fn start_with_config(config: RequestbinConfig) -> Result<Self, RequestbinError> {
        let mut app = Router::new()
            .route("/hello", get(handle_get_hello).delete(handle_delete))
            .route("/json", get(handle_get_json))
            .route("/test", post(handle_post))
            .route("/put/json", put(handle_put_json))
            .route("/put/form", put(handle_put_form))
            .route("/put/binary", put(handle_put_binary))
            .route("/put/body", put(handle_put_body))
            .route(
                "/download/file.csv",
                get(handle_csv_download).head(handle_csv_download_head),
            )
            .route(
                "/download/large-file.bin",
                get(handle_large_file_download).head(handle_large_file_download_head),
            );

        if config.enable_logging {
            app = app.layer(axum_middleware::from_fn(requestbin_logger));
        }

        if config.enable_alt_svc {
            app = app.layer(map_response(add_alt_svc_header));
        }

        println!("🌍 Requestbin server starting on http://{}", config.addr);

        let listener = tokio::net::TcpListener::bind(config.addr).await?;
        let actual_addr = listener.local_addr()?;

        println!("🔧 Server bound to {}", actual_addr);
        debug!(
            "RequestbinServer successfully bound to address: {}",
            actual_addr
        );

        // Create oneshot channel for server startup signaling
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<()>();

        debug!("Starting RequestbinServer task with readiness signaling");
        let server_handle = quyc_client::runtime::GlobalRuntime::spawn(async move {
            println!("🚀 Server task started, calling axum::serve...");
            // Signal that server is ready to start accepting connections
            let _ = ready_tx.send(());
            // axum::serve runs forever, any errors will bubble up through JoinHandle
            axum::serve(listener, app).await
        })
        .map_err(|e| RequestbinError::TaskPanic(format!("Failed to spawn server task: {}", e)))?;

        // Wait for server to signal readiness or timeout
        tokio::time::timeout(Duration::from_secs(10), ready_rx)
            .await
            .map_err(|_| RequestbinError::StartupTimeout)?
            .map_err(|_| {
                RequestbinError::TaskPanic("Server startup signaling failed".to_string())
            })?;

        debug!("RequestbinServer readiness signal received successfully");

        // Check if server task finished early (indicating failure)
        if server_handle.is_finished() {
            // Task completed unexpectedly, check what went wrong
            match server_handle.await {
                Ok(Ok(())) => {
                    // Server completed successfully (should never happen with axum::serve)
                    return Err(RequestbinError::TaskPanic(
                        "Server completed unexpectedly".to_string(),
                    ));
                }
                Ok(Err(io_err)) => {
                    // axum::serve returned an IO error
                    return Err(RequestbinError::BindFailure(io_err));
                }
                Err(join_err) => {
                    // Task panicked
                    return Err(RequestbinError::TaskPanic(format!(
                        "Server task panicked: {}",
                        join_err
                    )));
                }
            }
        }

        // Verify server is actually responding to HTTP requests
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(RequestbinError::HttpError)?;

        let base_url = format!("http://{}", actual_addr);
        let health_url = format!("{}/hello", base_url);

        debug!(
            "Starting RequestbinServer health check against: {}",
            health_url
        );

        // Retry health check up to 10 times with 100ms delays
        let mut last_error = None;
        for attempt in 0..10 {
            debug!(
                "RequestbinServer health check attempt {} of 10",
                attempt + 1
            );
            match client.get(&health_url).send().await {
                Ok(response) => {
                    if response.status().is_success() {
                        // Server is responding successfully
                        debug!(
                            "RequestbinServer health check passed on attempt {}, server is ready",
                            attempt + 1
                        );
                        return Ok(RequestbinServer {
                            addr: actual_addr,
                            handle: server_handle,
                        });
                    } else {
                        let error_msg = format!("Server returned status: {}", response.status());
                        debug!(
                            "RequestbinServer health check attempt {} failed: {}",
                            attempt + 1,
                            error_msg
                        );
                        last_error = Some(error_msg);
                    }
                }
                Err(e) => {
                    let error_msg = format!("Request failed: {}", e);
                    debug!(
                        "RequestbinServer health check attempt {} failed: {}",
                        attempt + 1,
                        error_msg
                    );
                    last_error = Some(error_msg);
                }
            }

            // Wait before next attempt (except on last attempt)
            if attempt < 9 {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }

        // All health check attempts failed
        let error_msg = last_error.unwrap_or_else(|| "Unknown health check failure".to_string());
        Err(RequestbinError::HealthCheckFailed(format!(
            "Server not responding after 10 attempts: {}",
            error_msg
        )))
    }

    /// Get the base URL for this server
    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Get a specific endpoint URL
    pub fn url(&self, path: &str) -> String {
        let path = if path.starts_with('/') {
            path
        } else {
            &format!("/{}", path)
        };
        format!("{}{}", self.base_url(), path)
    }

    /// Stop the server
    pub fn stop(self) {
        self.handle.abort();
    }
}
