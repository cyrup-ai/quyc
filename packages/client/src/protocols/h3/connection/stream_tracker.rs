//! HTTP/3 Stream Tracker
//!
//! Manages multiple concurrent HTTP/3 streams on single connection, tracks stream states
//! (pending, `headers_received`, `body_streaming`, finished), and routes events to correct
//! response channels. Uses `HashMap`<u64, `StreamState`> for efficient stream lookup.

use std::collections::HashMap;
use std::time::Instant;

use crossbeam_channel::Sender;

use crate::error::HttpError;
use crate::http::HttpChunk;

/// Stream lifecycle states for HTTP/3 streams
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StreamLifecycleState {
    /// Stream has been created but no headers received yet
    Pending,
    /// Headers have been received and processed
    HeadersReceived,
    /// Currently streaming body data
    BodyStreaming,
    /// Stream has finished successfully
    Finished,
    /// Stream was reset or encountered an error
    Error,
}

/// Detailed stream state tracking for HTTP/3 streams
#[derive(Debug)]
pub struct TrackedStreamState {
    /// Stream lifecycle state
    pub state: StreamLifecycleState,
    /// Response sender for this stream
    pub response_tx: Sender<Result<HttpChunk, HttpError>>,
    /// Stream creation timestamp for timeout tracking
    pub created_at: Instant,
    /// Last activity timestamp for idle detection
    pub last_activity: Instant,
    /// Number of data chunks received
    pub chunks_received: u64,
    /// Total bytes received
    pub bytes_received: u64,
    /// Whether headers have been sent to client
    pub headers_sent: bool,
    /// Stream priority (if specified)
    pub priority: Option<u8>,
}

impl TrackedStreamState {
    /// Create new stream state
    #[must_use]
    pub fn new(response_tx: Sender<Result<HttpChunk, HttpError>>) -> Self {
        let now = Instant::now();
        Self {
            state: StreamLifecycleState::Pending,
            response_tx,
            created_at: now,
            last_activity: now,
            chunks_received: 0,
            bytes_received: 0,
            headers_sent: false,
            priority: None,
        }
    }

    /// Update last activity timestamp
    pub fn touch(&mut self) {
        self.last_activity = Instant::now();
    }

    /// Record data chunk received
    pub fn record_data_chunk(&mut self, size: usize) {
        self.chunks_received += 1;
        self.bytes_received += size as u64;
        self.touch();
    }

    /// Mark headers as sent
    pub fn mark_headers_sent(&mut self) {
        self.headers_sent = true;
        self.state = StreamLifecycleState::HeadersReceived;
        self.touch();
    }

    /// Mark as body streaming
    pub fn mark_body_streaming(&mut self) {
        if self.state == StreamLifecycleState::HeadersReceived {
            self.state = StreamLifecycleState::BodyStreaming;
        }
        self.touch();
    }

    /// Mark as finished
    pub fn mark_finished(&mut self) {
        self.state = StreamLifecycleState::Finished;
        self.touch();
    }

    /// Mark as error
    pub fn mark_error(&mut self) {
        self.state = StreamLifecycleState::Error;
        self.touch();
    }

    /// Check if stream is finished (either successfully or with error)
    #[must_use]
    pub fn is_finished(&self) -> bool {
        matches!(
            self.state,
            StreamLifecycleState::Finished | StreamLifecycleState::Error
        )
    }

    /// Get stream age in milliseconds
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn age_ms(&self) -> u64 {
        self.created_at.elapsed().as_millis() as u64
    }

    /// Get time since last activity in milliseconds
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn idle_time_ms(&self) -> u64 {
        self.last_activity.elapsed().as_millis() as u64
    }

    /// Set stream priority
    pub fn set_priority(&mut self, priority: u8) {
        self.priority = Some(priority);
    }
}

/// HTTP/3 Stream Tracker
///
/// Manages multiple concurrent HTTP/3 streams on single connection with detailed
/// state tracking, metrics collection, and lifecycle management.
pub struct H3StreamTracker {
    /// Active streams with detailed state tracking
    streams: HashMap<u64, TrackedStreamState>,
    /// Next available stream ID (client streams are odd)
    next_stream_id: u64,
    /// Maximum allowed concurrent streams
    max_concurrent_streams: u64,
    /// Stream timeout in milliseconds
    stream_timeout_ms: u64,
    /// Total streams created (for metrics)
    total_streams_created: u64,
    /// Total streams completed successfully
    total_streams_completed: u64,
    /// Total streams that encountered errors
    total_streams_errored: u64,
}

impl H3StreamTracker {
    /// Create new stream tracker
    ///
    /// # Arguments
    /// * `max_concurrent_streams` - Maximum number of concurrent streams allowed
    /// * `stream_timeout_ms` - Stream timeout in milliseconds
    #[must_use]
    pub fn new(max_concurrent_streams: u64, stream_timeout_ms: u64) -> Self {
        Self {
            streams: HashMap::new(),
            next_stream_id: 1, // Client streams start at 1 (odd numbers)
            max_concurrent_streams,
            stream_timeout_ms,
            total_streams_created: 0,
            total_streams_completed: 0,
            total_streams_errored: 0,
        }
    }

    /// Add new stream to tracking
    ///
    /// # Arguments
    /// * `response_tx` - Channel sender for response stream
    ///
    /// # Returns
    /// Stream ID for the new stream, or None if maximum concurrent streams exceeded
    pub fn add_stream(&mut self, response_tx: Sender<Result<HttpChunk, HttpError>>) -> Option<u64> {
        // Check concurrent stream limit
        #[allow(clippy::cast_possible_truncation)]
        if self.streams.len() >= (self.max_concurrent_streams as usize) {
            return None;
        }

        let stream_id = self.next_stream_id;
        self.next_stream_id += 2; // Client streams increment by 2 (odd numbers only)

        let stream_state = TrackedStreamState::new(response_tx);
        self.streams.insert(stream_id, stream_state);
        self.total_streams_created += 1;

        Some(stream_id)
    }

    /// Get mutable reference to stream state
    pub fn get_stream_mut(&mut self, stream_id: u64) -> Option<&mut TrackedStreamState> {
        self.streams.get_mut(&stream_id)
    }

    /// Get immutable reference to stream state
    #[must_use]
    pub fn get_stream(&self, stream_id: u64) -> Option<&TrackedStreamState> {
        self.streams.get(&stream_id)
    }

    /// Check if stream exists
    #[must_use]
    pub fn has_stream(&self, stream_id: u64) -> bool {
        self.streams.contains_key(&stream_id)
    }

    /// Remove stream from tracking
    ///
    /// # Arguments
    /// * `stream_id` - Stream ID to remove
    ///
    /// # Returns
    /// The removed stream state, if it existed
    pub fn remove_stream(&mut self, stream_id: u64) -> Option<TrackedStreamState> {
        if let Some(stream_state) = self.streams.remove(&stream_id) {
            // Update completion metrics
            match stream_state.state {
                StreamLifecycleState::Finished => {
                    self.total_streams_completed += 1;
                }
                StreamLifecycleState::Error => {
                    self.total_streams_errored += 1;
                }
                _ => {}
            }
            Some(stream_state)
        } else {
            None
        }
    }

    /// Mark stream headers as received
    pub fn mark_headers_received(&mut self, stream_id: u64) {
        if let Some(stream) = self.streams.get_mut(&stream_id) {
            stream.mark_headers_sent();
        }
    }

    /// Mark stream as body streaming
    pub fn mark_body_streaming(&mut self, stream_id: u64) {
        if let Some(stream) = self.streams.get_mut(&stream_id) {
            stream.mark_body_streaming();
        }
    }

    /// Record data chunk received for stream
    pub fn record_data_chunk(&mut self, stream_id: u64, chunk_size: usize) {
        if let Some(stream) = self.streams.get_mut(&stream_id) {
            stream.record_data_chunk(chunk_size);
        }
    }

    /// Mark stream as finished
    pub fn mark_stream_finished(&mut self, stream_id: u64) {
        if let Some(stream) = self.streams.get_mut(&stream_id) {
            stream.mark_finished();
        }
    }

    /// Mark stream as error
    pub fn mark_stream_error(&mut self, stream_id: u64) {
        if let Some(stream) = self.streams.get_mut(&stream_id) {
            stream.mark_error();
        }
    }

    /// Get list of timed out streams
    ///
    /// # Returns
    /// Vector of stream IDs that have exceeded the timeout
    #[must_use]
    pub fn get_timed_out_streams(&self) -> Vec<u64> {
        self.streams
            .iter()
            .filter_map(|(&stream_id, stream_state)| {
                if stream_state.age_ms() > self.stream_timeout_ms {
                    Some(stream_id)
                } else {
                    None
                }
            })
            .collect()
    }

    /// Get list of idle streams
    ///
    /// # Arguments
    /// * `idle_threshold_ms` - Minimum idle time to consider stream idle
    ///
    /// # Returns
    /// Vector of stream IDs that have been idle for longer than threshold
    #[must_use]
    pub fn get_idle_streams(&self, idle_threshold_ms: u64) -> Vec<u64> {
        self.streams
            .iter()
            .filter_map(|(&stream_id, stream_state)| {
                if stream_state.idle_time_ms() > idle_threshold_ms {
                    Some(stream_id)
                } else {
                    None
                }
            })
            .collect()
    }

    /// Clean up finished streams
    ///
    /// # Returns
    /// Number of streams cleaned up
    pub fn cleanup_finished_streams(&mut self) -> usize {
        let finished_streams: Vec<u64> = self
            .streams
            .iter()
            .filter_map(|(&stream_id, stream_state)| {
                if stream_state.is_finished() {
                    Some(stream_id)
                } else {
                    None
                }
            })
            .collect();

        let count = finished_streams.len();
        for stream_id in finished_streams {
            self.remove_stream(stream_id);
        }
        count
    }

    /// Get active stream count
    #[must_use]
    pub fn active_stream_count(&self) -> usize {
        self.streams.len()
    }

    /// Get stream IDs by state
    #[must_use]
    pub fn get_streams_by_state(&self, state: &StreamLifecycleState) -> Vec<u64> {
        self.streams
            .iter()
            .filter_map(|(&stream_id, stream_state)| {
                if &stream_state.state == state {
                    Some(stream_id)
                } else {
                    None
                }
            })
            .collect()
    }

    /// Get tracker statistics
    #[must_use]
    pub fn get_statistics(&self) -> StreamTrackerStats {
        let mut by_state_counts = HashMap::new();
        let mut total_bytes = 0;
        let mut total_chunks = 0;

        for stream_state in self.streams.values() {
            *by_state_counts
                .entry(stream_state.state.clone())
                .or_insert(0) += 1;
            total_bytes += stream_state.bytes_received;
            total_chunks += stream_state.chunks_received;
        }

        StreamTrackerStats {
            active_streams: self.streams.len() as u64,
            total_streams_created: self.total_streams_created,
            total_streams_completed: self.total_streams_completed,
            total_streams_errored: self.total_streams_errored,
            total_bytes_received: total_bytes,
            total_chunks_received: total_chunks,
            streams_by_state: by_state_counts,
        }
    }

    /// Set stream priority
    pub fn set_stream_priority(&mut self, stream_id: u64, priority: u8) {
        if let Some(stream) = self.streams.get_mut(&stream_id) {
            stream.set_priority(priority);
        }
    }

    /// Get next stream ID that would be assigned
    #[must_use]
    pub const fn next_stream_id(&self) -> u64 {
        self.next_stream_id
    }

    /// Check if can create new stream (under concurrent limit)
    #[must_use]
    pub fn can_create_stream(&self) -> bool {
        (self.streams.len() as u64) < self.max_concurrent_streams
    }
}

/// Stream tracker statistics
#[derive(Debug, Clone)]
pub struct StreamTrackerStats {
    /// Number of currently active streams
    pub active_streams: u64,
    /// Total number of streams created
    pub total_streams_created: u64,
    /// Total number of streams completed successfully
    pub total_streams_completed: u64,
    /// Total number of streams that encountered errors
    pub total_streams_errored: u64,
    /// Total bytes received across all streams
    pub total_bytes_received: u64,
    /// Total chunks received across all streams
    pub total_chunks_received: u64,
    /// Count of streams by lifecycle state
    pub streams_by_state: HashMap<StreamLifecycleState, u32>,
}

impl Default for H3StreamTracker {
    fn default() -> Self {
        Self::new(100, 30_000) // 100 concurrent streams, 30 second timeout
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossbeam_channel;

    #[test]
    fn test_stream_tracker_creation() {
        let tracker = H3StreamTracker::new(10, 5000);
        assert_eq!(tracker.active_stream_count(), 0);
        assert_eq!(tracker.next_stream_id(), 1);
        assert!(tracker.can_create_stream());
    }

    #[test]
    fn test_add_and_remove_streams() {
        let mut tracker = H3StreamTracker::new(10, 5000);
        let (tx, _rx) = crossbeam_channel::unbounded();

        // Add stream
        let stream_id = tracker.add_stream(tx).expect("Should add stream");
        assert_eq!(stream_id, 1);
        assert_eq!(tracker.active_stream_count(), 1);
        assert!(tracker.has_stream(1));
        assert_eq!(tracker.next_stream_id(), 3);

        // Remove stream
        let removed = tracker.remove_stream(1);
        assert!(removed.is_some());
        assert_eq!(tracker.active_stream_count(), 0);
        assert!(!tracker.has_stream(1));
    }

    #[test]
    fn test_stream_state_transitions() {
        let mut tracker = H3StreamTracker::new(10, 5000);
        let (tx, _rx) = crossbeam_channel::unbounded();

        let stream_id = tracker.add_stream(tx).expect("Should add stream");

        // Check initial state
        let state = tracker.get_stream(stream_id).expect("Stream should exist");
        assert_eq!(state.state, StreamLifecycleState::Pending);

        // Mark headers received
        tracker.mark_headers_received(stream_id);
        let state = tracker.get_stream(stream_id).expect("Stream should exist");
        assert_eq!(state.state, StreamLifecycleState::HeadersReceived);
        assert!(state.headers_sent);

        // Mark body streaming
        tracker.mark_body_streaming(stream_id);
        let state = tracker.get_stream(stream_id).expect("Stream should exist");
        assert_eq!(state.state, StreamLifecycleState::BodyStreaming);

        // Record data chunk
        tracker.record_data_chunk(stream_id, 1024);
        let state = tracker.get_stream(stream_id).expect("Stream should exist");
        assert_eq!(state.chunks_received, 1);
        assert_eq!(state.bytes_received, 1024);

        // Mark finished
        tracker.mark_stream_finished(stream_id);
        let state = tracker.get_stream(stream_id).expect("Stream should exist");
        assert_eq!(state.state, StreamLifecycleState::Finished);
        assert!(state.is_finished());
    }

    #[test]
    fn test_concurrent_stream_limit() {
        let mut tracker = H3StreamTracker::new(2, 5000); // Limit to 2 streams
        let (tx1, _rx1) = crossbeam_channel::unbounded();
        let (tx2, _rx2) = crossbeam_channel::unbounded();
        let (tx3, _rx3) = crossbeam_channel::unbounded();

        // Add first two streams
        assert!(tracker.add_stream(tx1).is_some());
        assert!(tracker.add_stream(tx2).is_some());
        assert_eq!(tracker.active_stream_count(), 2);
        assert!(!tracker.can_create_stream());

        // Third stream should fail
        assert!(tracker.add_stream(tx3).is_none());
        assert_eq!(tracker.active_stream_count(), 2);
    }

    #[test]
    fn test_cleanup_finished_streams() {
        let mut tracker = H3StreamTracker::new(10, 5000);
        let (tx1, _rx1) = crossbeam_channel::unbounded();
        let (tx2, _rx2) = crossbeam_channel::unbounded();

        let stream1 = tracker.add_stream(tx1).expect("Should add stream");
        let stream2 = tracker.add_stream(tx2).expect("Should add stream");

        // Mark one as finished
        tracker.mark_stream_finished(stream1);
        assert_eq!(tracker.active_stream_count(), 2);

        // Cleanup should remove finished stream
        let cleaned = tracker.cleanup_finished_streams();
        assert_eq!(cleaned, 1);
        assert_eq!(tracker.active_stream_count(), 1);
        assert!(!tracker.has_stream(stream1));
        assert!(tracker.has_stream(stream2));
    }

    #[test]
    fn test_statistics() {
        let mut tracker = H3StreamTracker::new(10, 5000);
        let (tx1, _rx1) = crossbeam_channel::unbounded();
        let (tx2, _rx2) = crossbeam_channel::unbounded();

        let stream1 = tracker.add_stream(tx1).expect("Should add stream");
        let stream2 = tracker.add_stream(tx2).expect("Should add stream");

        tracker.mark_headers_received(stream1);
        tracker.mark_stream_finished(stream1);
        tracker.record_data_chunk(stream2, 500);

        let stats = tracker.get_statistics();
        assert_eq!(stats.active_streams, 2);
        assert_eq!(stats.total_streams_created, 2);
        assert_eq!(stats.total_bytes_received, 500);
        assert_eq!(stats.total_chunks_received, 1);
    }
}
