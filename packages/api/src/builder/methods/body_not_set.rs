//! HTTP method implementations for requests without bodies
//!
//! Terminal methods for executing HTTP requests (GET, DELETE, `download_file`)
//! when no request body is required.

use ystream::AsyncStream;
use http::Method;
use url::Url;

use crate::builder::core::{BodyNotSet, Http3Builder};

// Re-export types from client package - using direct types, no confusing aliases
pub use quyc_client::http::response::{HttpChunk, HttpBodyChunk};
pub use quyc_client::builder::fluent::DownloadBuilder;

// Terminal methods for BodyNotSet (no body required)
impl Http3Builder<BodyNotSet> {
    /// Execute a GET request
    ///
    /// # Arguments
    /// * `url` - The URL to send the GET request to
    ///
    /// # Returns
    /// `AsyncStream<T, 1024>` for streaming deserialized response data
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Http3Builder;
    ///
    /// let response = Http3Builder::json()
    ///     .get::<User>("https://api.example.com/users");
    /// ```
    #[must_use]
    pub fn get<T>(mut self, url: &str) -> AsyncStream<T, 1024> 
    where 
        T: serde::de::DeserializeOwned + ystream::prelude::MessageChunk + Default + Send + 'static,
    {
        // Convert to owned string to avoid lifetime issues
        let url_string = url.to_string();
        
        // Parse URL for validation
        let parsed_url = match url_string.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                // Return parse error stream for invalid URLs
                return AsyncStream::with_channel(move |sender| {
                    ystream::emit!(sender, T::bad_chunk(format!("Invalid URL '{url_string}': {parse_error}")));
                });
            }
        };

        self.request = self
            .request
            .with_method(Method::GET)
            .with_url(parsed_url);

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: GET {url_string}");
        }

        // Execute request and delegate to JSON response processor
        let response = self.client.execute(self.request);
        quyc_client::jsonpath::process_json_response::<T>(response)
    }

    /// Execute a DELETE request
    ///
    /// # Arguments
    /// * `url` - The URL to send the DELETE request to
    ///
    /// # Returns
    /// `AsyncStream<HttpChunk, 1024>` for streaming the response
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Http3Builder;
    ///
    /// let response = Http3Builder::json()
    ///     .delete("https://api.example.com/users/123");
    /// ```
    #[must_use]
    pub fn delete(mut self, url: &str) -> AsyncStream<HttpChunk, 1024> {
        // Parse URL for validation
        let parsed_url = match url.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                let url_string = url.to_string();
                return AsyncStream::with_channel(move |sender| {
                    ystream::emit!(sender, HttpChunk::Error(format!("Invalid URL '{url_string}': {parse_error}")));
                });
            }
        };

        self.request = self
            .request
            .with_method(Method::DELETE)
            .with_url(parsed_url);

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: DELETE {url}");
        }

        // Execute request and delegate to raw response processor
        let response = self.client.execute(self.request);
        quyc_client::jsonpath::process_raw_response(response)
    }

    /// Initiate a file download
    ///
    /// Creates a specialized download stream with progress tracking and
    /// file writing capabilities.
    ///
    /// # Arguments
    /// * `url` - The URL to download from
    ///
    /// # Returns
    /// `DownloadBuilder` for configuring the download
    ///
    /// # Examples
    /// ```no_run
    /// use quyc::Http3Builder;
    ///
    /// let download = Http3Builder::new(&client)
    ///     .download_file("https://example.com/large-file.zip")
    ///     .destination("/tmp/downloaded-file.zip")
    ///     .start();
    /// ```
    #[must_use]
    pub fn download_file(mut self, url: &str) -> DownloadBuilder {
        // Parse URL for validation
        let parsed_url = match url.parse::<Url>() {
            Ok(url) => url,
            Err(parse_error) => {
                let url_string = url.to_string();
                let error_stream = ystream::AsyncStream::with_channel(move |sender| {
                    use quyc_client::http::response::HttpDownloadChunk;
                    ystream::emit!(sender, HttpDownloadChunk::Error { message: format!("Invalid URL '{url_string}': {parse_error}") });
                });
                return DownloadBuilder::new(error_stream);
            }
        };

        self.request = self
            .request
            .with_method(Method::GET)
            .with_url(parsed_url);

        if self.debug_enabled {
            log::debug!("HTTP3 Builder: DOWNLOAD {url}");
        }

        // Use the standard HttpClient.execute() pattern
        let response = self.client.execute(self.request);
        
        // Extract total size from response headers before converting to stream
        let total_size = response.headers()
            .iter()
            .find(|header| header.name == http::header::CONTENT_LENGTH)
            .and_then(|header| header.value.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());
        
        // Convert HttpResponse body stream to download stream
        let download_stream = ystream::AsyncStream::with_channel(move |sender| {
            use quyc_client::http::response::HttpDownloadChunk;
            
            let body_stream = response.into_body_stream();
            for chunk in body_stream {
                let download_chunk = if chunk.is_final { HttpDownloadChunk::Complete } else { HttpDownloadChunk::Data {
                    chunk: chunk.data.to_vec(),
                    downloaded: chunk.offset + chunk.data.len() as u64,
                    total_size,
                } };
                
                ystream::emit!(sender, download_chunk);
                
                if chunk.is_final {
                    break;
                }
            }
        });
        
        DownloadBuilder::new(download_stream)
    }
}