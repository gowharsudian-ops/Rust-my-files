# My Files (Rust / `macroquad` + `cargo-apk`)

Standalone Rust implementation of **My Files** targeting `aarch64-linux-android` via `cargo-apk`, matching the included GitHub Actions workflow (`.github/workflows/build.yml`).

## Features
- Dark rounded left sidebar with unboxed category icons, dotted dividers, expandable **Internal storage** (`Android folder`), **SD card**, **Cloud storage** with **`+`** button (OneDrive, Google Drive, TeraBox, Dropbox, MEGA, Box, pCloud, Nextcloud, Custom), and **Manage storage**.
- **Manage storage** view with percentage-used pill bar, two-column category breakdown (`Show more`/`Show less`), 3-dot pager, **Top 3 biggest files** spotlight card, and **Trash**, **Installation packages**, **Duplicate files** (pure-Rust SHA-256), and **Large files (> 25 MB)** cleanup rows.
- File operations: recursive scanning (optional `Android/` scan toggle), search, sorting, rename, copy/cut/paste without overwriting, folder creation, **Create file** format selector (`.txt`, `.rtf`, `.md`, `.html`, `.csv`, `.json`, custom), and Trash move/restore/empty.

## Build locally or on GitHub Actions
```bash
cargo test
cargo apk build --release --target aarch64-linux-android
```
Push the contents of `rust-app/` to a GitHub repository with these secrets configured to run `.github/workflows/build.yml` and download `my-files-signed-apk`:
- `ANDROID_KEYSTORE_BASE64`
- `ANDROID_KEYSTORE_PASSWORD`
- `KEY_ALIAS`
- `KEY_PASSWORD`
