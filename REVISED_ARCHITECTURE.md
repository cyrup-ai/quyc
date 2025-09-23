# REVISED H2 ARCHITECTURE

## Core Objective

**Eliminate HTTP/2 deadlocks and race conditions** by rearchitecting the H2 implementation using crossbeam channels for coordination and DashMap for connection pooling. The current implementation causes infinite hanging in `download_partitioned` and `together_ai` examples due to improper thread coordination between connection drivers and response polling.

## Current Problems Analysis

### Critical Issues in Existing Code

1. **Race Conditions in Response Handling**: 
   - [`packages/client/src/protocols/h2/strategy.rs:537-540`](./packages/client/src/protocols/h2/strategy.rs) spawns connection driver in separate thread
   - [`packages/client/src/protocols/h2/strategy.rs:612-630`](./packages/client/src/protocols/h2/strategy.rs) polls response_future in main thread
   - **Result**: Response polling happens before connection driver is ready

2. **Mixed Async/Sync Patterns**: 
   - [`packages/client/src/protocols/h2/adapter.rs:45`](./packages/client/src/protocols/h2/adapter.rs) uses `spawn_task` with AsyncStream
   - [`packages/client/src/protocols/h2/strategy.rs:606`](./packages/client/src/protocols/h2/strategy.rs) uses manual polling with noop_waker
   - **Result**: Deadlocks and infinite hanging

3. **No Connection Pooling**: Each request creates new connections instead of reusing existing ones

4. **Fake Stream IDs**: Converting real `h2::StreamId` to `u64` loses H2 semantics

5. **Tangled Responsibilities**: Both adapter.rs and strategy.rs handle connection + request/response logic

## Research Findings

### H2 Crate Patterns (Source: [`tmp/h2/examples/client.rs`](./tmp/h2/examples/client.rs))

```rust
// Correct H2 pattern from h2 crate examples
let (mut client, h2) = client::handshake(tcp).await?;
let (response, mut stream) = client.send_request(request, false).unwrap();

// Connection driver MUST run concurrently with response handling
tokio::spawn(async move {
    if let Err(e) = h2.await {
        println!("GOT ERR={:?}", e);
    }
});

// Response can be awaited after connection driver is spawned
let response = response.await?;
```

### Crossbeam Channel Patterns (Source: [`tmp/crossbeam/crossbeam-channel/src/lib.rs`](./tmp/crossbeam/crossbeam-channel/src/lib.rs))

```rust
// Multi-producer multi-consumer channels
use crossbeam_channel::{bounded, unbounded, Sender, Receiver};

// Bounded channel for backpressure
let (request_tx, request_rx) = bounded(100);

// Unbounded for responses (no blocking)  
let (response_tx, response_rx) = unbounded();
```

### DashMap Patterns (Source: [`tmp/dashmap/src/lib.rs`](./tmp/dashmap/src/lib.rs))

```rust
// Thread-safe concurrent HashMap
use dashmap::DashMap;

// Connection pooling by (host, port)
let connections: DashMap<ConnectionKey, ConnectionPool> = DashMap::new();
```

## Proposed Architecture

### Component Responsibilities

#### 1. Connection Manager (`packages/client/src/protocols/h2/connection_manager.rs`) - **NEW FILE**
- **Single Responsibility**: Manage H2 connection lifecycle and pooling
- **Technology**: DashMap for thread-safe connection storage
- **Replaces**: Manual connection creation in strategy.rs

```rust
use dashmap::DashMap;
use crossbeam_channel::{Receiver, Sender};

pub struct H2ConnectionManager {
    // Connection pool by (host, port)
    connections: DashMap<ConnectionKey, H2ConnectionPool>,
    // Events from connection drivers
    connection_events: Receiver<ConnectionEvent>,
    // Requests to route to connections
    request_router: Sender<RequestMessage>,
}

#[derive(Hash, Eq, PartialEq)]
pub struct ConnectionKey {
    host: String,
    port: u16,
    is_https: bool,
}
```

#### 2. Request Router (`packages/client/src/protocols/h2/request_router.rs`) - **NEW FILE**
- **Single Responsibility**: Route requests to appropriate connections
- **Technology**: Crossbeam channels for coordination
- **Replaces**: Direct request execution in adapter.rs

```rust
pub struct RequestRouter {
    // Incoming requests from clients
    incoming_requests: Receiver<RequestMessage>,
    // Connection manager for routing
    connection_manager: Arc<H2ConnectionManager>,
    // Response coordinator for multiplexing
    response_coordinator: Sender<ResponseMessage>,
}
```

#### 3. Response Coordinator (`packages/client/src/protocols/h2/response_coordinator.rs`) - **NEW FILE**
- **Single Responsibility**: Multiplex responses back to callers
- **Technology**: Crossbeam channels + DashMap for response tracking
- **Replaces**: Direct response handling in strategy.rs

```rust
pub struct ResponseCoordinator {
    // Track response channels by real H2 stream ID
    response_streams: DashMap<h2::StreamId, ResponseSender>,
    // Incoming responses from connection drivers
    incoming_responses: Receiver<ResponseMessage>,
    // Connection events for cleanup
    connection_events: Sender<ConnectionEvent>,
}
```

#### 4. Connection Driver (`packages/client/src/protocols/h2/connection_driver.rs`) - **NEW FILE**
- **Single Responsibility**: Drive individual H2 connections
- **Technology**: Pure async with proper coordination
- **Replaces**: spawn_task patterns in strategy.rs

```rust
pub struct ConnectionDriver {
    // Real H2 connection from h2 crate
    connection: h2::client::Connection<TlsStream>,
    // Requests to execute on this connection
    outgoing_requests: Receiver<H2Request>,
    // Responses to send back to coordinator
    incoming_responses: Sender<H2Response>,
    // Registry of active streams with REAL H2 stream IDs
    stream_registry: DashMap<h2::StreamId, RequestContext>,
}
```

### Message Types (`packages/client/src/protocols/h2/messages.rs`) - **NEW FILE**

```rust
#[derive(Debug)]
pub enum RequestMessage {
    Execute {
        request: HttpRequest,
        response_sender: oneshot::Sender<HttpResponse>,
        // Use real H2 stream ID, not fake u64
        stream_id: h2::StreamId,
    },
    HealthCheck {
        connection_key: ConnectionKey,
    },
}

#[derive(Debug)]
pub enum ResponseMessage {
    Headers {
        // CRITICAL: Use real H2 stream ID throughout
        stream_id: h2::StreamId,
        status: http::StatusCode,
        headers: http::HeaderMap,
    },
    Data {
        stream_id: h2::StreamId,
        chunk: bytes::Bytes,
    },
    Complete {
        stream_id: h2::StreamId,
    },
    Error {
        stream_id: h2::StreamId,
        error: H2Error,
    },
}
```

## Required Changes to Existing Files

### 1. **REWRITE** `packages/client/src/protocols/h2/adapter.rs`

**Current Problems**:
- Lines 45-50: Uses spawn_task with unclear coordination
- No connection pooling
- Mixed responsibilities

**Required Changes**:
```rust
// REMOVE: spawn_task patterns
// REMOVE: Direct H2Connection usage
// ADD: Channel-based request routing

pub fn execute_h2_request(
    request: HttpRequest,
    config: H2Config,
    middleware_stack: Option<MiddlewareStack>,
) -> AsyncStream<HttpResponse, 1> {
    AsyncStream::with_channel(move |sender| {
        // Send request via channel to router
        let (response_tx, response_rx) = oneshot::channel();
        let request_msg = RequestMessage::Execute {
            request,
            response_sender: response_tx,
            stream_id: generate_stream_id(),
        };
        
        // Route through connection manager
        GLOBAL_REQUEST_ROUTER.send(request_msg).unwrap();
        
        // Wait for response via channel
        match response_rx.recv() {
            Ok(response) => sender.send(response),
            Err(e) => sender.send(create_error_response(e)),
        }
    })
}
```

### 2. **REWRITE** `packages/client/src/protocols/h2/strategy.rs`

**Current Problems**:
- Lines 537-540: spawn_task creates race condition
- Lines 612-630: Manual polling causes deadlocks
- Lines 633-634: Converts real H2 StreamId to fake u64

**Required Changes**:
```rust
// REMOVE: All spawn_task usage
// REMOVE: Manual polling with noop_waker
// REMOVE: Stream ID conversion to u64
// ADD: Channel-based coordination

impl ProtocolStrategy for H2Strategy {
    fn execute(&self, request: HttpRequest) -> HttpResponse {
        // Delegate to connection manager via channels
        let connection_key = ConnectionKey::from_request(&request);
        let (response_tx, response_rx) = oneshot::channel();
        
        let request_msg = RequestMessage::Execute {
            request,
            response_sender: response_tx,
            stream_id: self.allocate_stream_id(),
        };
        
        // Send via channel - no direct connection handling
        self.connection_manager.route_request(request_msg);
        
        // Return response stream that reads from channel
        create_response_stream(response_rx)
    }
}
```

### 3. **MODIFY** `packages/client/src/protocols/h2/connection.rs`

**Current Problems**:
- Uses old streaming patterns
- No connection pooling integration

**Required Changes**:
```rust
// ADD: Integration with connection manager
// ADD: Real H2 stream ID preservation
// REMOVE: Direct polling patterns

impl H2Connection {
    // Integration point with new architecture
    pub fn into_pooled_connection(self) -> PooledH2Connection {
        PooledH2Connection::new(self.manager, self.config)
    }
}
```

## Channel Coordination Flow

```
┌─────────────────┐    RequestMessage     ┌─────────────────┐
│   HTTP Client   │ ──────────────────► │ Request Router  │
│   (adapter.rs)  │                       │                 │
└─────────────────┘                       └─────────────────┘
         ▲                                          │
         │                                          ▼
         │                               ┌─────────────────┐
         │                               │ Connection Mgr  │
         │                               │   (DashMap)     │
         │                               └─────────────────┘
         │                                          │
         │                                          ▼
         │                               ┌─────────────────┐
         │                               │ Connection      │
         │                               │ Driver Pool     │
         │                               └─────────────────┘
         │                                          │
         │                                          ▼
         │                               ┌─────────────────┐
         │                               │ H2 Connections  │
         │                               │ (Real StreamIDs)│
         │                               └─────────────────┘
         │                                          │
         │                                          ▼
         │                               ┌─────────────────┐
         │                               │ Response        │
         │                               │ Coordinator     │
         │                               └─────────────────┘
         │                                          │
         │ ResponseMessage                          │
         └──────────────────────────────────────────┘
```

## Implementation Steps

### Phase 1: Core Infrastructure
1. **Create** `packages/client/src/protocols/h2/messages.rs` with channel message types
2. **Create** `packages/client/src/protocols/h2/connection_manager.rs` with DashMap connection pooling
3. **Create** `packages/client/src/protocols/h2/request_router.rs` with crossbeam channel routing
4. **Create** `packages/client/src/protocols/h2/response_coordinator.rs` with response multiplexing

### Phase 2: Connection Management  
1. **Create** `packages/client/src/protocols/h2/connection_driver.rs` with proper async H2 handling
2. **Modify** `packages/client/src/protocols/h2/connection.rs` to integrate with new architecture
3. **Add** real H2 stream ID management throughout
4. **Add** connection health monitoring and reconnection

### Phase 3: Integration
1. **Rewrite** `packages/client/src/protocols/h2/adapter.rs` to use channel-based coordination
2. **Rewrite** `packages/client/src/protocols/h2/strategy.rs` to use new architecture
3. **Update** `packages/client/src/protocols/h2/mod.rs` to export new components
4. **Remove** all spawn_task + manual polling patterns

## Definition of Done

1. **Zero spawn_task usage** in H2 implementation
2. **All coordination via crossbeam channels** - no manual polling
3. **Real H2 stream IDs preserved** throughout the system
4. **Connection pooling working** with DashMap
5. **download_partitioned example runs successfully** without hanging
6. **together_ai example runs successfully** without hanging
7. **All existing examples continue to work** with new architecture

## Key Patterns to Implement

### Connection Driver Pattern (Source: [`tmp/h2/examples/client.rs`](./tmp/h2/examples/client.rs))
```rust
// Proper H2 connection driving
async fn drive_connection(
    mut connection: h2::client::Connection<TlsStream>,
    request_rx: Receiver<H2Request>,
    response_tx: Sender<H2Response>,
) {
    // Drive connection and handle requests concurrently
    tokio::select! {
        // Drive the connection
        result = connection => {
            if let Err(e) = result {
                // Handle connection error
            }
        }
        // Handle incoming requests
        request = request_rx.recv() => {
            if let Ok(req) = request {
                // Execute request and send response
                let (response_future, stream) = connection.send_request(req.http_request, false)?;
                let real_stream_id = stream.stream_id(); // REAL H2 stream ID
                
                // Send response back via channel with REAL stream ID
                response_tx.send(H2Response {
                    stream_id: real_stream_id,
                    response_future,
                }).await?;
            }
        }
    }
}
```

### Channel Coordination Pattern (Source: [`tmp/crossbeam/crossbeam-channel/src/lib.rs`](./tmp/crossbeam/crossbeam-channel/src/lib.rs))
```rust
// Request routing with backpressure
let (request_tx, request_rx) = bounded(100);
let (response_tx, response_rx) = unbounded();

// Route request
request_tx.send(RequestMessage::Execute { 
    request, 
    response_sender,
    stream_id: real_h2_stream_id, // Use REAL H2 stream ID
})?;

// Multiplex response
match response_rx.recv() {
    Ok(ResponseMessage::Headers { stream_id, status, headers }) => {
        // Handle headers with real stream ID
    }
    Ok(ResponseMessage::Data { stream_id, chunk }) => {
        // Handle data with real stream ID
    }
    // ... other response types
}
```

### Connection Pooling Pattern (Source: [`tmp/dashmap/src/lib.rs`](./tmp/dashmap/src/lib.rs))
```rust
// Thread-safe connection pooling
let connections: DashMap<ConnectionKey, ConnectionPool> = DashMap::new();

// Get or create connection
let connection = connections.entry(key).or_insert_with(|| {
    ConnectionPool::new(key.clone())
});

// Use connection from pool
connection.execute_request(request).await
```

This architecture eliminates the current race conditions by ensuring all coordination happens through well-defined channels, uses real H2 stream IDs throughout, and provides proper connection pooling for performance.