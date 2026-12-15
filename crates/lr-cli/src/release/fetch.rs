//! The network side of `upgrade`: the only code of this program that opens an outgoing
//! connection to a download server. Everything it downloads is verified by [`super::update`]
//! before a byte of it is used.

use std::io::Read;
use std::time::Duration;

/// The repository releases are published in.
pub const REPOSITORY: &str = "alexpantiukhin/Al.LocalRunner";

const MAX_DOWNLOAD: u64 = 256 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(120);

/// Gets a URL as bytes; tests replace it with a map.
pub trait Fetch: Send + Sync {
    /// The body at `url`, or why it could not be read.
    fn get(&self, url: &str) -> Result<Vec<u8>, String>;

    /// [`Fetch::get`] that reports the bytes read so far and the expected total (when the
    /// server says it) after every chunk; the default reports nothing.
    fn get_with(
        &self,
        url: &str,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<Vec<u8>, String> {
        let _ = progress;
        self.get(url)
    }
}

/// [`Fetch`] over HTTPS (rustls with the bundled web roots); a URL that is not `https://` is
/// refused.
pub struct UreqFetch;

impl Fetch for UreqFetch {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        self.get_with(url, &mut |_, _| {})
    }

    fn get_with(
        &self,
        url: &str,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<Vec<u8>, String> {
        if !url.starts_with("https://") {
            return Err(format!("{url}: only https downloads are allowed"));
        }
        let agent = ureq::AgentBuilder::new()
            .timeout(TIMEOUT)
            .user_agent("localrunner-upgrade")
            .build();
        let response = agent.get(url).call().map_err(|e| match e {
            ureq::Error::Status(code, response) => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                status_error(
                    url,
                    code,
                    |name| response.header(name).map(String::from),
                    now,
                )
            }
            other => format!("{url}: {other}"),
        })?;
        let total = response
            .header("Content-Length")
            .and_then(|v| v.trim().parse::<u64>().ok());
        let mut reader = response.into_reader().take(MAX_DOWNLOAD + 1);
        let mut body = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let n = reader.read(&mut chunk).map_err(|e| format!("{url}: {e}"))?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..n]);
            progress(body.len() as u64, total);
        }
        if body.len() as u64 > MAX_DOWNLOAD {
            return Err(format!("{url}: larger than {} MB", MAX_DOWNLOAD >> 20));
        }
        Ok(body)
    }
}

/// The error for an HTTP `code` of `url`. 403 and 429 from the GitHub API are most often its rate
/// limit of unauthenticated requests: the text says so, when it resets (from the headers
/// `x-ratelimit-reset` or `retry-after`, `now` is seconds since the epoch) and what avoids the call.
pub fn status_error(
    url: &str,
    code: u16,
    header: impl Fn(&str) -> Option<String>,
    now: u64,
) -> String {
    let plain = format!("{url}: status code {code}");
    if code != 403 && code != 429 {
        return plain;
    }
    let seconds = header("retry-after")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .or_else(|| {
            header("x-ratelimit-reset")
                .and_then(|v| v.trim().parse::<u64>().ok())
                .map(|at| at.saturating_sub(now))
        });
    let resets = match seconds {
        Some(s) => format!("; it resets in about {} min", s.div_ceil(60).max(1)),
        None => String::new(),
    };
    format!(
        "{plain}: most likely the rate limit of the GitHub API for requests without a token{resets}. Name the release and skip the call: localrunner upgrade --version X.Y.Z, or take a downloaded archive: localrunner upgrade --offline ARCHIVE"
    )
}

/// The release archive for the platform this binary runs on, named as `release.yml` packs it.
pub fn asset_name() -> &'static str {
    if cfg!(windows) {
        "al-localrunner-windows-x64.zip"
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "al-localrunner-macos-arm64.tar.gz"
        } else {
            "al-localrunner-macos-x64.tar.gz"
        }
    } else if cfg!(target_arch = "aarch64") {
        "al-localrunner-linux-arm64.tar.gz"
    } else {
        "al-localrunner-linux-x64.tar.gz"
    }
}

/// Whether `version` can name a release tag: digits and dots, with an optional `-suffix` of
/// letters, digits, dots and dashes.
pub fn valid_version(version: &str) -> bool {
    let (core, suffix) = version.split_once('-').unwrap_or((version, "x"));
    let numbers: Vec<&str> = core.split('.').collect();
    numbers.len() == 3
        && numbers
            .iter()
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        && suffix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// Where a file of release `version` lives.
pub fn asset_url(version: &str, file: &str) -> String {
    format!("https://github.com/{REPOSITORY}/releases/download/v{version}/{file}")
}

/// The newest release that is neither a draft nor a pre-release, as `X.Y.Z`.
pub fn latest_version(fetch: &dyn Fetch) -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases");
    let body = fetch.get(&url)?;
    let releases: serde_json::Value =
        serde_json::from_slice(&body).map_err(|e| format!("{url}: not JSON: {e}"))?;
    releases
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["draft"] != true && r["prerelease"] != true)
        .filter_map(|r| r["tag_name"].as_str())
        .map(|tag| tag.trim_start_matches('v'))
        .find(|v| valid_version(v))
        .map(String::from)
        .ok_or_else(|| "no release found".to_string())
}
