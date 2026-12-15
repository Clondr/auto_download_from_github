use std::path::PathBuf;

/// Downloads a file from a user-provided URL interactively.
///
/// Prompts the user for a URL, fetches the resource, determines an appropriate
/// filename from response headers and URL, writes the content to disk, and
/// returns the path to the saved file.
///
/// # Returns
/// - `Ok(PathBuf)` - Path to the downloaded file on success
/// - `Err(Box<dyn Error>)` - If input reading, HTTP request, or file write fails
///
/// # Panics
/// Panics if the interactive prompt fails to read input (e.g., stdin closed).
pub async fn download_from_github() -> Result<PathBuf, Box<dyn std::error::Error>> {
    // Prompt user for the URL to download from
    let url = inquire::Text::new("Enter the GitHub URL to download from or another site:")
        .prompt()
        .expect("Failed to read input");

    // Fetch the resource
    let response = reqwest::get(url).await?;

    // Extract Content-Type header for MIME type detection
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok());

    // Extract Content-Disposition header for server-suggested filename
    let content_disposition = response
        .headers()
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|value| value.to_str().ok());

    // Determine the filename using headers and URL
    let filename = downloaded_filename(response.url(), content_type, content_disposition);

    // Download the full response body
    let bytes = response.bytes().await?;

    // Write to current working directory
    let path = PathBuf::from(filename);
    std::fs::write(&path, &bytes)?;

    Ok(path)
}

/// Determines the final filename for a downloaded file.
///
/// Uses a priority-based approach:
/// 1. `Content-Disposition` header (RFC 5987 `filename*` preferred over `filename`)
/// 2. Last segment of URL path, percent-decoded
/// 3. Fallback to "download"
///
/// Then ensures the file has an appropriate extension based on Content-Type
/// or URL path extension. HTML content always gets `.html` extension.
///
/// # Arguments
/// - `url` - The final URL after redirects
/// - `content_type` - Optional `Content-Type` header value
/// - `content_disposition` - Optional `Content-Disposition` header value
///
/// # Returns
/// A sanitized filename with appropriate extension.
fn downloaded_filename(
    url: &reqwest::Url,
    content_type: Option<&str>,
    content_disposition: Option<&str>,
) -> String {
    // Try to extract filename from Content-Disposition, then URL path
    let filename = content_disposition
        .and_then(content_disposition_filename)
        .and_then(|name| safe_filename(&name))
        .or_else(|| {
            url.path_segments()
                .and_then(|mut segments| segments.next_back())
                .and_then(percent_decode)
                .and_then(|name| safe_filename(&name))
        })
        .unwrap_or_else(|| "download".to_owned());

    // Determine extension from Content-Type or URL
    let extension = file_extension(url, content_type);
    let is_html = extension == "html";

    if is_html {
        // HTML content must have .html extension - correct if needed
        let current_extension = std::path::Path::new(&filename)
            .extension()
            .and_then(|extension| extension.to_str());
        if !current_extension.is_some_and(|ext| ext.eq_ignore_ascii_case("html")) {
            let mut filename = PathBuf::from(filename);
            filename.set_extension("html");
            return filename.to_string_lossy().into_owned();
        }
    } else if std::path::Path::new(&filename).extension().is_none() {
        // Non-HTML: add extension if filename has none
        return format!("{filename}.{extension}");
    }

    filename
}

/// Parses a `Content-Disposition` header value to extract the filename.
///
/// Handles both `filename` and `filename*` (RFC 5987) parameters.
/// The `filename*` parameter takes precedence as it supports UTF-8 encoding.
///
/// # Arguments
/// - `header` - Raw `Content-Disposition` header value (e.g., `attachment; filename="file.pdf"`)
///
/// # Returns
/// `Some(filename)` if a valid filename parameter is found, `None` otherwise.
fn content_disposition_filename(header: &str) -> Option<String> {
    // Split header into parts by semicolon, respecting quoted strings
    let mut parts = Vec::new();
    let (mut start, mut quoted, mut escaped) = (0, false, false);

    for (index, character) in header.char_indices() {
        if escaped {
            escaped = false;
        } else {
            match character {
                '\\' if quoted => escaped = true,
                '"' => quoted = !quoted,
                ';' if !quoted => {
                    parts.push(&header[start..index]);
                    start = index + 1;
                }
                _ => {}
            }
        }
    }
    parts.push(&header[start..]);

    // Skip the first part (disposition type: "attachment", "inline", etc.)
    let mut filename = None;
    for part in parts.into_iter().skip(1) {
        let Some((key, value)) = part.trim().split_once('=') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("filename*") {
            // RFC 5987 encoded filename (UTF-8) - preferred
            if let Some(decoded) = decode_extended_filename(value.trim()) {
                return Some(decoded);
            }
        } else if key.trim().eq_ignore_ascii_case("filename") {
            // Legacy filename parameter
            filename = Some(unquote(value.trim()));
        }
    }
    filename
}

/// Decodes an RFC 5987 `filename*` parameter value.
///
/// Format: `charset'language'encoded-value` (e.g., `UTF-8''file%20name.pdf`)
/// Only UTF-8 charset is supported.
///
/// # Arguments
/// - `value` - The raw `filename*` parameter value
///
/// # Returns
/// `Some(decoded_filename)` if decoding succeeds, `None` otherwise.
fn decode_extended_filename(value: &str) -> Option<String> {
    let mut parts = value.splitn(3, '\'');
    let charset = parts.next()?;
    let _language = parts.next()?;
    let encoded = parts.next()?;

    if !charset.eq_ignore_ascii_case("utf-8") {
        return None;
    }

    percent_decode(encoded)
}

/// Percent-decodes a URL-encoded string.
///
/// Converts `%XX` sequences to their corresponding bytes, then interprets
/// the result as UTF-8.
///
/// # Arguments
/// - `value` - Percent-encoded string (e.g., `my%20file.txt`)
///
/// # Returns
/// `Some(decoded_string)` if valid UTF-8, `None` if invalid encoding or UTF-8.
fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] == b'%' {
            // Parse two hex digits after %
            let hex = std::str::from_utf8(bytes.get(index + 1..index + 3)?).ok()?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }

    String::from_utf8(decoded).ok()
}

/// Removes surrounding quotes and processes escape sequences in a quoted string.
///
/// Handles RFC 2616 quoted-string format: `\"quoted\"` with `\\` and `\"` escapes.
///
/// # Arguments
/// - `value` - Potentially quoted string (e.g., `\"file.txt\"` or `file.txt`)
///
/// # Returns
/// Unquoted string with escape sequences processed.
fn unquote(value: &str) -> String {
    // Strip surrounding quotes if present
    let value = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(value);

    let mut unquoted = String::with_capacity(value.len());
    let mut escaped = false;

    for character in value.chars() {
        if escaped {
            unquoted.push(character);
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else {
            unquoted.push(character);
        }
    }

    // Handle trailing backslash
    if escaped {
        unquoted.push('\\');
    }
    unquoted
}

/// Sanitizes a filename to prevent path traversal and invalid names.
///
/// Rejects:
/// - Empty strings
/// - `.` and `..`
/// - Any path separator (`/` or `\`) - keeps only the final segment
/// - Control characters
///
/// # Arguments
/// - `filename` - Raw filename from header or URL
///
/// # Returns
/// `Some(safe_filename)` if valid, `None` if rejected.
fn safe_filename(filename: &str) -> Option<String> {
    // Extract basename (strip any directory components)
    let filename = filename
        .rsplit(|character| character == '/' || character == '\\')
        .next()?
        .trim();

    // Reject empty, dot, dot-dot, and control characters
    if filename.is_empty()
        || filename == "."
        || filename == ".."
        || filename.chars().any(char::is_control)
    {
        None
    } else {
        Some(filename.to_owned())
    }
}

/// Determines the file extension from Content-Type or URL path.
///
/// Priority:
/// 1. `text/html` → `html`
/// 2. Extension from URL path (e.g., `.zip` in `/archive.zip`)
/// 3. MIME type mapping: `application/pdf` → `pdf`, `application/zip` → `zip`
/// 4. Default: `bin`
///
/// # Arguments
/// - `url` - The download URL
/// - `content_type` - Optional `Content-Type` header value
///
/// # Returns
/// File extension without leading dot (e.g., "html", "pdf", "zip", "bin").
fn file_extension(url: &reqwest::Url, content_type: Option<&str>) -> String {
    // Extract media type (strip charset and other parameters)
    let media_type = content_type
        .and_then(|value| value.split(';').next())
        .map(str::trim)
        .unwrap_or_default();

    // HTML always gets .html extension
    if media_type.eq_ignore_ascii_case("text/html") {
        return "html".to_owned();
    }

    // Try to get extension from URL path
    if let Some(extension) = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .and_then(|name| std::path::Path::new(name).extension())
        .and_then(|extension| extension.to_str())
    {
        return extension.to_owned();
    }

    // Fallback to MIME type mapping
    match media_type.to_ascii_lowercase().as_str() {
        "application/pdf" => "pdf".to_owned(),
        "application/zip" | "application/x-zip-compressed" => "zip".to_owned(),
        _ => "bin".to_owned(),
    }
}
// Unit tests for the filename and extension determination logic
#[cfg(test)]
mod tests {
    use super::{downloaded_filename, file_extension};

    #[test]
    fn html_content_type_uses_html_extension() {
        let url = reqwest::Url::parse("https://example.com/page").unwrap();

        assert_eq!(
            file_extension(&url, Some("text/html; charset=utf-8")),
            "html"
        );
    }

    #[test]
    fn file_url_extension_is_preserved() {
        let url = reqwest::Url::parse("https://example.com/archive.zip?download=1").unwrap();

        assert_eq!(
            file_extension(&url, Some("application/octet-stream")),
            "zip"
        );
    }

    #[test]
    fn pdf_content_type_supplies_missing_extension() {
        let url = reqwest::Url::parse("https://example.com/download").unwrap();

        assert_eq!(file_extension(&url, Some("application/pdf")), "pdf");
    }

    #[test]
    fn content_disposition_filename_is_preserved() {
        let url = reqwest::Url::parse("https://example.com/download").unwrap();

        assert_eq!(
            downloaded_filename(
                &url,
                Some("application/pdf"),
                Some("attachment; filename=\"annual report.pdf\"")
            ),
            "annual report.pdf"
        );
    }

    #[test]
    fn encoded_url_filename_is_preserved() {
        let url = reqwest::Url::parse("https://example.com/releases/my%20archive.zip").unwrap();

        assert_eq!(
            downloaded_filename(&url, Some("application/zip"), None),
            "my archive.zip"
        );
    }

    #[test]
    fn extended_content_disposition_filename_is_decoded() {
        let url = reqwest::Url::parse("https://example.com/download").unwrap();

        assert_eq!(
            downloaded_filename(
                &url,
                Some("application/pdf"),
                Some("attachment; filename*=UTF-8''rapport%20annuel.pdf")
            ),
            "rapport annuel.pdf"
        );
    }
}