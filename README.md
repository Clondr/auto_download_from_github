# Auto Download from GitHub

A lightweight Rust CLI tool for downloading files from GitHub (and other websites) with automatic filename detection.

## Features

- **Interactive URL input** - Prompts for the download URL
- **Smart filename detection** - Automatically determines the filename from:
  - `Content-Disposition` header (including RFC 5987 encoded filenames)
  - URL path segments
  - `Content-Type` header for extension fallback
- **HTML handling** - Correctly assigns `.html` extension for HTML content
- **Safe filename sanitization** - Strips path traversal, control characters, and invalid names
- **Percent-decoding** - Handles URL-encoded filenames
- **Zero-config** - No configuration files needed

## Installation

```bash
cargo build --release
# Binary at target/release/auto_download_from_github
```

Or install directly:

```bash
cargo install --path .
```

## Usage

```bash
auto_download_from_github
```

The program will prompt:
```
Enter the GitHub URL to download from or another site:
```

Enter any HTTP/HTTPS URL. The file will be downloaded to the current working directory with the detected filename.

## How Filename Detection Works

The tool follows this priority order:

1. **`Content-Disposition: attachment; filename="..."`** - Standard filename parameter
2. **`Content-Disposition: attachment; filename*=UTF-8''...`** - RFC 5987 encoded filename (supports Unicode)
3. **URL path** - Last segment of the URL path, percent-decoded
4. **Default** - "download" with extension from Content-Type

### Extension Resolution

- If the detected filename has no extension, one is added based on:
  - `Content-Type: text/html` → `.html`
  - `Content-Type: application/pdf` → `.pdf`
  - `Content-Type: application/zip` → `.zip`
  - URL path extension (e.g., `.zip` in `.../archive.zip`)
  - Default → `.bin`

- If `Content-Type` is `text/html` but the filename has a different extension, it's corrected to `.html`

## Safety

- **Path traversal protection** - Filenames with `/`, `\`, `..`, or `.` are rejected
- **Control character rejection** - Filenames containing control characters are rejected
- **Empty filename fallback** - Falls back to "download" if no valid filename found

## Testing

```bash
cargo test
```

## Dependencies

| Crate | Purpose |
|-------|---------|
| `tokio` | Async runtime |
| `reqwest` | HTTP client |
| `inquire` | Interactive terminal prompt |

## License

MIT