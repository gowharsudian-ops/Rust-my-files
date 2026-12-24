//! Pure file-system engine with zero UI dependencies so it can be unit tested on any host.

use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub const ROOT: &str = "/storage/emulated/0";
pub const LARGE_FILE_THRESHOLD: u64 = 25 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: SystemTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Images,
    Videos,
    Audio,
    Documents,
    Archives,
    Apks,
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SortOrder {
    NameAsc,
    NewestFirst,
    LargestFirst,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StorageCategory {
    Documents,
    Images,
    Videos,
    Archives,
    Audio,
    Apks,
    Other,
    SystemAndApps,
}

impl StorageCategory {
    pub fn label(self) -> &'static str {
        match self {
            StorageCategory::Documents => "Documents",
            StorageCategory::Images => "Images",
            StorageCategory::Videos => "Videos",
            StorageCategory::Archives => "Compressed files",
            StorageCategory::Audio => "Audio files",
            StorageCategory::Apks => "Installation files",
            StorageCategory::Other => "Other files",
            StorageCategory::SystemAndApps => "Apps & system",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CategoryStat {
    pub category: StorageCategory,
    pub count: usize,
    pub bytes: u64,
    pub share_of_used: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DuplicateGroup {
    pub hash: String,
    pub file_size: u64,
    pub files: Vec<Item>,
}

impl DuplicateGroup {
    pub fn wasted_bytes(&self) -> u64 {
        self.file_size * self.files.len().saturating_sub(1) as u64
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiskStats {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StorageReport {
    pub disk: DiskStats,
    pub categories: Vec<CategoryStat>,
    pub largest_files: Vec<Item>,
    pub large_over_25mb: Vec<Item>,
    pub duplicate_groups: Vec<DuplicateGroup>,
    pub duplicate_wasted_bytes: u64,
    pub trash_files: Vec<Item>,
    pub trash_bytes: u64,
    pub apk_bytes: u64,
    pub apk_count: usize,
    pub scanned_count: usize,
    pub scanned_bytes: u64,
}

pub const FORMAT_OPTIONS: [(&str, &str); 6] = [
    ("Plain Text (.txt)", "txt"),
    ("Rich Text Format (.rtf)", "rtf"),
    ("Markdown (.md)", "md"),
    ("HTML Document (.html)", "html"),
    ("CSV Spreadsheet (.csv)", "csv"),
    ("JSON Data (.json)", "json"),
];

pub fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|v| v.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

pub fn ext(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}

pub fn kind_matches(p: &Path, kind: Kind) -> bool {
    let e = ext(p);
    let e = e.as_str();
    match kind {
        Kind::Images => ["jpg", "jpeg", "png", "gif", "webp", "bmp", "heic"].contains(&e),
        Kind::Videos => ["mp4", "mkv", "mov", "webm", "avi", "3gp"].contains(&e),
        Kind::Audio => ["mp3", "wav", "m4a", "aac", "ogg", "flac"].contains(&e),
        Kind::Documents => [
            "pdf", "txt", "rtf", "md", "html", "htm", "doc", "docx", "xls", "xlsx", "ppt", "pptx",
            "csv", "json", "xml",
        ]
        .contains(&e),
        Kind::Archives => ["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "tgz", "iso"].contains(&e),
        Kind::Apks => e == "apk",
        Kind::Any => true,
    }
}

pub fn categorize_file(p: &Path) -> StorageCategory {
    if kind_matches(p, Kind::Images) {
        StorageCategory::Images
    } else if kind_matches(p, Kind::Videos) {
        StorageCategory::Videos
    } else if kind_matches(p, Kind::Audio) {
        StorageCategory::Audio
    } else if kind_matches(p, Kind::Documents) {
        StorageCategory::Documents
    } else if kind_matches(p, Kind::Archives) {
        StorageCategory::Archives
    } else if kind_matches(p, Kind::Apks) {
        StorageCategory::Apks
    } else {
        StorageCategory::Other
    }
}

fn make_item(path: PathBuf) -> Option<Item> {
    let md = fs::metadata(&path).ok()?;
    Some(Item {
        name: file_name(&path),
        is_dir: md.is_dir(),
        size: if md.is_dir() { 0 } else { md.len() },
        modified: md.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        path,
    })
}

/// One folder level, folders first, then case-insensitive by name.
pub fn list_dir(dir: &Path) -> Vec<Item> {
    let mut v: Vec<Item> = fs::read_dir(dir)
        .map(|r| {
            r.filter_map(|e| e.ok().and_then(|x| make_item(x.path())))
                .collect()
        })
        .unwrap_or_default();
    sort_items(&mut v, SortOrder::NameAsc);
    v
}

/// Recursively collect files under `root` matching `kind`.
/// Skips hidden folders/files (starting with `.`), optionally skips `root/Android`,
/// stops at `limit` files, and does not follow symlinks.
pub fn scan(root: &Path, kind: Kind, limit: usize, include_android: bool) -> Vec<Item> {
    let mut out = Vec::new();
    if !root.exists() || !root.is_dir() || limit == 0 {
        return out;
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            if out.len() >= limit {
                return out;
            }
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(ft) = e.file_type() else {
                continue;
            };
            if ft.is_symlink() || name.starts_with('.') {
                continue;
            }
            if ft.is_dir() {
                if dir == root && name == "Android" && !include_android {
                    continue;
                }
                stack.push(path);
            } else if ft.is_file() && kind_matches(&path, kind) {
                if let Some(it) = make_item(path) {
                    out.push(it);
                }
            }
        }
    }
    out
}

pub fn sort_newest(v: &mut [Item]) {
    v.sort_by(|a, b| b.modified.cmp(&a.modified));
}

pub fn sort_items(v: &mut [Item], order: SortOrder) {
    match order {
        SortOrder::NameAsc => {
            v.sort_by_key(|i| (!i.is_dir, i.name.to_lowercase()));
        }
        SortOrder::NewestFirst => {
            v.sort_by(|a, b| (!a.is_dir).cmp(&(!b.is_dir)).then_with(|| b.modified.cmp(&a.modified)));
        }
        SortOrder::LargestFirst => {
            v.sort_by(|a, b| (!a.is_dir).cmp(&(!b.is_dir)).then_with(|| b.size.cmp(&a.size)));
        }
    }
}

pub fn human_size(bytes: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{} B", bytes);
    }
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    format!("{:.1} {}", v, U[i])
}

pub fn human_size_analysis(bytes: u64) -> String {
    if bytes < 1024 * 1024 {
        return human_size(bytes);
    }
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    let formatted = format!("{:.2}", v);
    let clean = formatted.strip_suffix(".00").unwrap_or(&formatted);
    format!("{} {}", clean, U[i])
}

/// `dest` if free, otherwise "name (1).ext", "name (2).ext", ...
pub fn unique_dest(dest: &Path) -> PathBuf {
    if !dest.exists() {
        return dest.to_path_buf();
    }
    let stem = dest
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext_part = dest
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let parent = dest.parent().unwrap_or_else(|| Path::new(""));
    (1..)
        .map(|n| parent.join(format!("{} ({}){}", stem, n, ext_part)))
        .find(|p| !p.exists())
        .unwrap()
}

fn copy_rec(src: &Path, dst: &Path) -> io::Result<()> {
    if src.is_dir() {
        fs::create_dir_all(dst)?;
        for child in fs::read_dir(src)? {
            let child = child?;
            copy_rec(&child.path(), &dst.join(child.file_name()))?;
        }
    } else {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dst)?;
    }
    Ok(())
}

/// Copy or move `src` into folder `dir`. Never overwrites and refuses pasting a folder into itself.
pub fn paste(src: &Path, dir: &Path, cut: bool) -> io::Result<PathBuf> {
    if src.is_dir() && dir.starts_with(src) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "cannot paste a folder into itself",
        ));
    }
    if cut && src.parent() == Some(dir) {
        return Ok(src.to_path_buf());
    }
    let dest = unique_dest(&dir.join(file_name(src)));
    if cut {
        if fs::rename(src, &dest).is_err() {
            copy_rec(src, &dest)?;
            if src.is_dir() {
                fs::remove_dir_all(src)?;
            } else {
                fs::remove_file(src)?;
            }
        }
    } else {
        copy_rec(src, &dest)?;
    }
    Ok(dest)
}

pub fn valid_name(name: &str) -> bool {
    let n = name.trim();
    !n.is_empty() && n != "." && n != ".." && !n.contains('/') && !n.contains('\\') && !n.contains('\0')
}

pub fn sanitize_extension(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('.')
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect()
}

pub fn build_file_name_with_ext(raw_name: &str, raw_ext: &str) -> String {
    let trimmed = raw_name.trim();
    let clean_ext = sanitize_extension(raw_ext);
    if clean_ext.is_empty() {
        return trimmed.to_string();
    }
    let stem = match trimmed.rfind('.') {
        Some(idx) if idx > 0 => &trimmed[..idx],
        _ => trimmed,
    };
    format!("{}.{}", stem, clean_ext)
}

pub fn format_content_for_ext(content: &str, raw_ext: &str) -> String {
    match sanitize_extension(raw_ext).as_str() {
        "rtf" => {
            if content.trim_start().starts_with("{\\rtf") {
                content.to_string()
            } else {
                let mut escaped = String::with_capacity(content.len() + 32);
                for ch in content.chars() {
                    match ch {
                        '\\' => escaped.push_str("\\\\"),
                        '{' => escaped.push_str("\\{"),
                        '}' => escaped.push_str("\\}"),
                        '\r' => {}
                        '\n' => escaped.push_str("\\par\n"),
                        _ => escaped.push(ch),
                    }
                }
                format!("{{\\rtf1\\ansi\\deff0{{\\fonttbl{{\\f0 Arial;}}}}\\fs22 {}}}", escaped)
            }
        }
        "html" | "htm" => {
            if content.to_lowercase().contains("<html") {
                content.to_string()
            } else {
                let escaped = content
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
                    .replace('\n', "<br>\n");
                format!(
                    "<!DOCTYPE html>\n<html>\n<head><meta charset=\"utf-8\"></head>\n<body>\n<p>{}</p>\n</body>\n</html>\n",
                    escaped
                )
            }
        }
        _ => content.to_string(),
    }
}

pub fn create_formatted_file(
    dir: &Path,
    raw_base_name: &str,
    raw_ext: &str,
    content: &str,
) -> io::Result<PathBuf> {
    let fname = build_file_name_with_ext(raw_base_name, raw_ext);
    if !valid_name(&fname) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid file name"));
    }
    fs::create_dir_all(dir)?;
    let dest = unique_dest(&dir.join(fname));
    let formatted = format_content_for_ext(content, raw_ext);
    fs::write(&dest, formatted.as_bytes())?;
    Ok(dest)
}

pub fn trash_dir(root: &Path) -> PathBuf {
    root.join(".trash")
}

pub fn move_to_trash(src: &Path, root: &Path) -> io::Result<PathBuf> {
    let td = trash_dir(root);
    fs::create_dir_all(&td)?;
    if src.starts_with(&td) {
        if src.is_dir() {
            fs::remove_dir_all(src)?;
        } else {
            fs::remove_file(src)?;
        }
        return Ok(src.to_path_buf());
    }
    paste(src, &td, true)
}

pub fn list_trash(root: &Path) -> Vec<Item> {
    let td = trash_dir(root);
    if !td.exists() {
        return Vec::new();
    }
    list_dir(&td).into_iter().filter(|i| !i.is_dir).collect()
}

pub fn restore_from_trash(src: &Path, dest_root: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(dest_root)?;
    paste(src, dest_root, true)
}

pub fn empty_trash(root: &Path) -> io::Result<usize> {
    let td = trash_dir(root);
    if !td.exists() {
        return Ok(0);
    }
    let mut removed = 0usize;
    for entry in fs::read_dir(&td)?.flatten() {
        let p = entry.path();
        if p.is_dir() {
            fs::remove_dir_all(&p)?;
        } else {
            fs::remove_file(&p)?;
        }
        removed += 1;
    }
    Ok(removed)
}

#[cfg(unix)]
pub fn disk_stats(path: &Path) -> DiskStats {
    use std::ffi::CString;
    use std::mem::MaybeUninit;
    use std::os::unix::ffi::OsStrExt;

    let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else {
        return DiskStats::default();
    };
    let mut buf = MaybeUninit::<libc::statvfs>::uninit();
    let res = unsafe { libc::statvfs(c_path.as_ptr(), buf.as_mut_ptr()) };
    if res != 0 {
        return DiskStats::default();
    }
    let st = unsafe { buf.assume_init() };
    let block_size = st.f_frsize as u64;
    let total = (st.f_blocks as u64).saturating_mul(block_size);
    let avail = (st.f_bavail as u64).saturating_mul(block_size);
    let used = total.saturating_sub(avail);
    DiskStats {
        total_bytes: total,
        available_bytes: avail,
        used_bytes: used,
    }
}

#[cfg(not(unix))]
pub fn disk_stats(_path: &Path) -> DiskStats {
    DiskStats::default()
}

pub fn find_duplicate_groups(items: &[Item]) -> Vec<DuplicateGroup> {
    let mut by_size: HashMap<u64, Vec<Item>> = HashMap::new();
    for item in items {
        if !item.is_dir && item.size > 0 {
            by_size.entry(item.size).or_default().push(item.clone());
        }
    }
    let mut groups = Vec::new();
    for (size, candidates) in by_size {
        if candidates.len() < 2 {
            continue;
        }
        let mut by_hash: HashMap<String, Vec<Item>> = HashMap::new();
        for item in candidates {
            if let Ok(hash) = sha256_file(&item.path) {
                by_hash.entry(hash).or_default().push(item);
            }
        }
        for (hash, mut files) in by_hash {
            if files.len() >= 2 {
                files.sort_by_key(|f| f.modified);
                groups.push(DuplicateGroup {
                    hash,
                    file_size: size,
                    files,
                });
            }
        }
    }
    groups.sort_by(|a, b| b.wasted_bytes().cmp(&a.wasted_bytes()));
    groups
}

pub fn analyze_storage(root: &Path, include_android: bool) -> StorageReport {
    let disk = disk_stats(root);
    let all_files = scan(root, Kind::Any, 25_000, include_android);

    let mut counts: HashMap<StorageCategory, usize> = HashMap::new();
    let mut bytes_by_cat: HashMap<StorageCategory, u64> = HashMap::new();

    for f in &all_files {
        let cat = categorize_file(&f.path);
        *counts.entry(cat).or_insert(0) += 1;
        *bytes_by_cat.entry(cat).or_insert(0) += f.size;
    }

    let scanned_bytes: u64 = bytes_by_cat.values().sum();
    let sys_bytes = disk.used_bytes.saturating_sub(scanned_bytes);
    let denom = disk.used_bytes.max(scanned_bytes).max(1) as f32;

    let order = [
        StorageCategory::Documents,
        StorageCategory::Images,
        StorageCategory::Videos,
        StorageCategory::Archives,
        StorageCategory::Audio,
        StorageCategory::Apks,
        StorageCategory::Other,
    ];
    let mut categories = Vec::with_capacity(8);
    for cat in order {
        let b = *bytes_by_cat.get(&cat).unwrap_or(&0);
        let c = *counts.get(&cat).unwrap_or(&0);
        categories.push(CategoryStat {
            category: cat,
            count: c,
            bytes: b,
            share_of_used: (b as f32 / denom).clamp(0.0, 1.0),
        });
    }
    if sys_bytes > 0 {
        categories.push(CategoryStat {
            category: StorageCategory::SystemAndApps,
            count: 0,
            bytes: sys_bytes,
            share_of_used: (sys_bytes as f32 / denom).clamp(0.0, 1.0),
        });
    }

    let mut largest_files: Vec<Item> = all_files.iter().filter(|f| !f.is_dir && f.size > 0).cloned().collect();
    largest_files.sort_by(|a, b| b.size.cmp(&a.size));
    let large_over_25mb: Vec<Item> = largest_files
        .iter()
        .filter(|f| f.size >= LARGE_FILE_THRESHOLD)
        .cloned()
        .collect();
    largest_files.truncate(15);

    let duplicate_groups = find_duplicate_groups(&all_files);
    let duplicate_wasted_bytes = duplicate_groups.iter().map(|g| g.wasted_bytes()).sum();

    let trash_files = list_trash(root);
    let trash_bytes = trash_files.iter().map(|f| f.size).sum();

    let apk_count = *counts.get(&StorageCategory::Apks).unwrap_or(&0);
    let apk_bytes = *bytes_by_cat.get(&StorageCategory::Apks).unwrap_or(&0);

    StorageReport {
        disk,
        categories,
        largest_files,
        large_over_25mb,
        duplicate_groups,
        duplicate_wasted_bytes,
        trash_files,
        trash_bytes,
        apk_bytes,
        apk_count,
        scanned_count: all_files.len(),
        scanned_bytes,
    }
}

// ---------- Minimal pure-Rust SHA-256 (zero external crate needed for Android cross-compile) ----------

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut [a, b, c, d, e, f, g, h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(SHA256_K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    fn update(&mut self, data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        let mut offset = 0;
        while offset < data.len() {
            let take = (64 - self.buf_len).min(data.len() - offset);
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[offset..offset + take]);
            self.buf_len += take;
            offset += take;
            if self.buf_len == 64 {
                Self::compress(&mut self.state, &self.buf);
                self.buf_len = 0;
            }
        }
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..] {
                *b = 0;
            }
            Self::compress(&mut self.state, &self.buf);
            self.buf_len = 0;
        }
        for b in &mut self.buf[self.buf_len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        Self::compress(&mut self.state, &self.buf);

        let mut out = String::with_capacity(64);
        for word in self.state {
            out.push_str(&format!("{:08x}", word));
        }
        out
    }
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize_hex()
}

pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = file.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        hasher.update(&chunk[..n]);
    }
    Ok(hasher.finalize_hex())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("myfiles-rust-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sizes_and_analysis_formatting() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(human_size_analysis(179 * 1024 * 1024), "179 MB");
        assert_eq!(human_size_analysis(1536 * 1024 * 1024), "1.50 GB");
    }

    #[test]
    fn scan_respects_android_toggle_and_archives() {
        let r = tmp("scan");
        fs::create_dir_all(r.join("Android/data")).unwrap();
        fs::write(r.join("Android/data/inside.png"), b"1").unwrap();
        fs::write(r.join("backup.zip"), b"12").unwrap();
        fs::write(r.join("photo.png"), b"123").unwrap();

        assert_eq!(scan(&r, Kind::Images, 50, false).len(), 1);
        assert_eq!(scan(&r, Kind::Images, 50, true).len(), 2);
        assert_eq!(scan(&r, Kind::Archives, 50, false).len(), 1);
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn duplicate_detection_uses_content_hash() {
        let r = tmp("dups");
        fs::write(r.join("a.txt"), b"same-payload").unwrap();
        fs::write(r.join("b.txt"), b"same-payload").unwrap();
        fs::write(r.join("c.txt"), b"diff-payload").unwrap();
        let items = list_dir(&r);
        let groups = find_duplicate_groups(&items);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].files.len(), 2);
        assert_eq!(groups[0].wasted_bytes(), 12);
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn trash_move_restore_and_empty() {
        let r = tmp("trash");
        let f = r.join("note.txt");
        fs::write(&f, b"hello").unwrap();
        let trashed = move_to_trash(&f, &r).unwrap();
        assert!(!f.exists() && trashed.exists());
        assert_eq!(list_trash(&r).len(), 1);

        let restored = restore_from_trash(&trashed, &r).unwrap();
        assert!(restored.exists());
        assert_eq!(list_trash(&r).len(), 0);

        move_to_trash(&restored, &r).unwrap();
        assert_eq!(empty_trash(&r).unwrap(), 1);
        assert_eq!(list_trash(&r).len(), 0);
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn formatted_file_generation() {
        assert_eq!(build_file_name_with_ext("notes.txt", ".rtf"), "notes.rtf");
        let rtf = format_content_for_ext("Hi {all}\nBye", "rtf");
        assert!(rtf.starts_with("{\\rtf1"));
        assert!(rtf.contains("\\{all\\}"));
        assert!(rtf.contains("\\par"));
    }
}
