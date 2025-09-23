use once_cell::sync::OnceCell;
use std::sync::Arc;
use tokio::runtime::{Handle, Runtime};

static GLOBAL_RUNTIME: OnceCell<Arc<Runtime>> = OnceCell::new();

pub struct GlobalRuntime;

impl GlobalRuntime {
    /// Initialize the global runtime (call once at application startup)
    ///
    /// # Errors
    ///
    /// Returns an error if the runtime cannot be created or if the global runtime is already initialized.
    pub fn init() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let runtime = Runtime::new()?;
        GLOBAL_RUNTIME
            .set(Arc::new(runtime))
            .map_err(|_| "Global runtime already initialized")?;
        Ok(())
    }

    /// Get runtime handle for async operations
    ///
    /// # Errors
    ///
    /// Returns an error if the global runtime has not been initialized.
    pub fn handle() -> Result<Handle, &'static str> {
        match GLOBAL_RUNTIME.get() {
            Some(runtime) => Ok(runtime.handle().clone()),
            None => Err("Global runtime not initialized"),
        }
    }

    /// Execute async code from sync context
    ///
    /// # Errors
    ///
    /// Returns an error if the global runtime has not been initialized.
    pub fn block_on<F: std::future::Future>(future: F) -> Result<F::Output, &'static str> {
        match GLOBAL_RUNTIME.get() {
            Some(runtime) => Ok(runtime.block_on(future)),
            None => Err("Global runtime not initialized"),
        }
    }

    /// Spawn task on global runtime
    ///
    /// # Errors
    ///
    /// Returns an error if the global runtime has not been initialized.
    pub fn spawn<F>(future: F) -> Result<tokio::task::JoinHandle<F::Output>, &'static str>
    where
        F: std::future::Future + Send + 'static,
        F::Output: Send + 'static,
    {
        match GLOBAL_RUNTIME.get() {
            Some(runtime) => Ok(runtime.spawn(future)),
            None => Err("Global runtime not initialized"),
        }
    }
}

/// Execute async code with global runtime context
///
/// # Errors
///
/// Returns an error if the global runtime has not been initialized.
pub fn with_runtime<F, R>(f: F) -> Result<R, &'static str>
where
    F: FnOnce(&Handle) -> R,
{
    let handle = GlobalRuntime::handle()?;
    Ok(f(&handle))
}

/// Execute future on global runtime from sync context
///
/// # Errors
///
/// Returns an error if the global runtime has not been initialized.
pub fn execute_async<F: std::future::Future>(future: F) -> Result<F::Output, &'static str> {
    GlobalRuntime::block_on(future)
}
