//! The few requests Islera makes, each for something the user asked
//! for: logos and desktop pictures. No cookies and nothing in Windows' web
//! cache. After PixelPerch `src/net.rs` (MIT).

use std::time::{Duration, Instant};

use windows::Foundation::{AsyncStatus, IAsyncOperationWithProgress, Uri};
use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};
use windows::Web::Http::Filters::{HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, HttpCookieUsageBehavior};
use windows::Web::Http::{HttpClient, HttpCompletionOption};
use windows::Win32::Foundation::{E_OUTOFMEMORY, ERROR_TIMEOUT};
use windows::core::{HSTRING, Result};

pub struct Net(HttpClient);

impl Net {
    pub fn new() -> Result<Net> {
        let filter = HttpBaseProtocolFilter::new()?;
        filter.SetAllowUI(false)?;
        // The weather's packed answer failed to unpack here (0x80072F8F, "content
        // decoding"); all that is asked for is small enough as it is.
        filter.SetAutomaticDecompression(false)?;
        filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
        let cache = filter.CacheControl()?;
        cache.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
        cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
        let client = HttpClient::Create(&filter)?;
        // Some services turn away a request that says nothing of itself.
        client.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&HSTRING::from(concat!("Islera/", env!("CARGO_PKG_VERSION"))))?;
        Ok(Net(client))
    }

    /// Piece by piece, up to `most` bytes and `secs` seconds: nobody is
    /// trusted to send only what was asked for.
    pub fn bytes(&self, url: &str, most: usize, secs: u64) -> Result<Vec<u8>> {
        let end = Instant::now() + Duration::from_secs(secs);
        let answer = wait(self.0.GetWithOptionAsync(&Uri::CreateUri(&HSTRING::from(url))?, HttpCompletionOption::ResponseHeadersRead)?, end)?;
        answer.EnsureSuccessStatusCode()?;
        let stream = wait(answer.Content()?.ReadAsInputStreamAsync()?, end)?;
        let buffer = Buffer::Create(64 << 10)?;
        let mut bytes = Vec::new();
        loop {
            let part = wait(stream.ReadAsync(&buffer, buffer.Capacity()?, InputStreamOptions::Partial)?, end)?;
            let n = part.Length()? as usize;
            if n == 0 {
                return Ok(bytes);
            }
            if bytes.len() + n > most {
                return Err(E_OUTOFMEMORY.into());
            }
            let at = bytes.len();
            bytes.resize(at + n, 0);
            DataReader::FromBuffer(&part)?.ReadBytes(&mut bytes[at..])?;
        }
    }

    /// A small answer of JSON; what isn't JSON is nothing.
    pub fn json(&self, url: &str) -> Result<Option<serde_json::Value>> {
        Ok(serde_json::from_slice(&self.bytes(url, 4 << 20, 15)?).ok())
    }
}

/// Waits for `what`, but not longer than until `end`.
fn wait<T: windows::core::RuntimeType + 'static, P: windows::core::RuntimeType + 'static>(what: IAsyncOperationWithProgress<T, P>, end: Instant) -> Result<T> {
    while what.Status()? == AsyncStatus::Started {
        if Instant::now() >= end {
            what.Cancel()?;
            return Err(ERROR_TIMEOUT.into());
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    what.GetResults()
}
