# Update Imports and Dependencies

## Task Description

Clean up import statements and dependencies after removing blocking code from HTTP/2 and HTTP/3 protocols.

## Required Changes

### 1. Remove Blocking Imports

**In `packages/client/src/protocols/h2/connection.rs`**:
```rust
// REMOVE these imports
use futures::executor::block_on;
```

**In `packages/client/src/protocols/h3/strategy/core.rs`**:
```rust
// REMOVE these imports  
use futures::executor::block_on;
use tokio::runtime::Handle;
```

### 2. Add ystream Imports

**In both files, ADD**:
```rust
// ADD ystream cooperative patterns
use ystream::{AsyncStream, emit, spawn_task};
use std::task::{Context, Poll};
use futures::task::noop_waker_ref;
```

### 3. Add Connection Management Imports

**In `packages/client/src/protocols/h2/connection.rs`**:
```rust
// ADD for streaming patterns
use super::streaming::H2ConnectionManager;
use crate::protocols::types::{H2ConnectionChunk, HttpChunk};
```

### 4. Update Cargo.toml Dependencies

**Verify these dependencies are present in `packages/client/Cargo.toml`**:
```toml
[dependencies]
ystream = { git = "https://github.com/fluent-ai/ystream", branch = "main" }
futures = "0.3"
tokio = { version = "1.0", features = ["rt", "macros"] }
h2 = "0.3"
```

### 5. Remove Unused Dependencies

**Check if these can be removed** (after confirming no other usage):
```toml
# May be removable if only used for block_on
futures-executor = "0.3"  # Check usage
```

## Success Criteria

✅ **No unused imports**: All removed blocking imports cleaned up
✅ **Required imports added**: ystream and streaming patterns available
✅ **Compilation success**: All files compile without import errors
✅ **No dependency conflicts**: Clean dependency resolution
✅ **Minimal dependencies**: Only required dependencies remain

## Dependencies

**Prerequisites**: 
- Task 0 (HTTP/2 blocking fix) 
- Task 1 (HTTP/3 blocking fix)

**Required for**:
- Task 3 (connection validation)
- Compilation of fixed code

## Verification Steps

### 1. Compilation Check
```bash
# Verify clean compilation
cargo check --package quyc_client --all-targets

# Should show no unused import warnings
cargo clippy --package quyc_client -- -W unused-imports
```

### 2. Dependency Analysis
```bash
# Check for unused dependencies
cargo machete --check

# Verify ystream integration
cargo tree | grep ystream
```

### 3. Import Verification
```bash
# Search for any remaining block_on usage
rg "block_on" packages/client/src/protocols/

# Search for any remaining Handle usage in HTTP protocols  
rg "Handle" packages/client/src/protocols/h2/ packages/client/src/protocols/h3/

# Should return no results
```

## File References

- **HTTP/2 File**: [`packages/client/src/protocols/h2/connection.rs`](../packages/client/src/protocols/h2/connection.rs)
- **HTTP/3 File**: [`packages/client/src/protocols/h3/strategy/core.rs`](../packages/client/src/protocols/h3/strategy/core.rs)
- **Dependency File**: [`packages/client/Cargo.toml`](../packages/client/Cargo.toml)