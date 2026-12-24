//! Persistent custom cloud storage definitions (TeraBox, Dropbox, MEGA, Box, pCloud, Nextcloud, Custom).

use std::{fs, path::Path};

#[derive(Clone, Debug, PartialEq)]
pub struct CloudService {
    pub id: String,
    pub name: String,
    pub package_name: String,
    pub web_url: String,
    pub color_rgb: [u8; 3],
}

pub struct CloudPreset {
    pub name: &'static str,
    pub package_name: &'static str,
    pub web_url: &'static str,
    pub color_rgb: [u8; 3],
}

pub const PRESETS: [CloudPreset; 6] = [
    CloudPreset {
        name: "TeraBox",
        package_name: "com.dubox.drive",
        web_url: "https://www.terabox.com",
        color_rgb: [31, 123, 255],
    },
    CloudPreset {
        name: "Dropbox",
        package_name: "com.dropbox.android",
        web_url: "https://www.dropbox.com",
        color_rgb: [0, 97, 255],
    },
    CloudPreset {
        name: "MEGA",
        package_name: "mega.privacy.android.app",
        web_url: "https://mega.nz",
        color_rgb: [217, 39, 46],
    },
    CloudPreset {
        name: "Box",
        package_name: "com.box.android",
        web_url: "https://app.box.com",
        color_rgb: [0, 97, 213],
    },
    CloudPreset {
        name: "pCloud",
        package_name: "com.pcloud.pcloud",
        web_url: "https://my.pcloud.com",
        color_rgb: [22, 178, 212],
    },
    CloudPreset {
        name: "Nextcloud",
        package_name: "com.nextcloud.client",
        web_url: "",
        color_rgb: [0, 130, 201],
    },
];

fn config_path(root: &Path) -> std::path::PathBuf {
    root.join(".myfiles_clouds.tsv")
}

fn sanitize_field(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ").trim().to_string()
}

pub fn load_custom_clouds(root: &Path) -> Vec<CloudService> {
    let Ok(text) = fs::read_to_string(config_path(root)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() >= 7 {
            let r = parts[4].parse::<u8>().unwrap_or(60);
            let g = parts[5].parse::<u8>().unwrap_or(183);
            let b = parts[6].parse::<u8>().unwrap_or(212);
            out.push(CloudService {
                id: parts[0].to_string(),
                name: parts[1].to_string(),
                package_name: parts[2].to_string(),
                web_url: parts[3].to_string(),
                color_rgb: [r, g, b],
            });
        }
    }
    out
}

pub fn save_custom_clouds(root: &Path, clouds: &[CloudService]) {
    let mut buf = String::new();
    for c in clouds {
        buf.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            sanitize_field(&c.id),
            sanitize_field(&c.name),
            sanitize_field(&c.package_name),
            sanitize_field(&c.web_url),
            c.color_rgb[0],
            c.color_rgb[1],
            c.color_rgb[2],
        ));
    }
    let _ = fs::write(config_path(root), buf);
}

pub fn make_custom_cloud(
    name: &str,
    package_name: &str,
    web_url: &str,
    color_rgb: [u8; 3],
    existing_count: usize,
) -> CloudService {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let trimmed = slug.trim_matches('_');
    let id = format!(
        "CLOUD_{}_{}",
        if trimmed.is_empty() { "service" } else { trimmed },
        existing_count + 1
    );
    CloudService {
        id,
        name: name.trim().to_string(),
        package_name: package_name.trim().to_string(),
        web_url: web_url.trim().to_string(),
        color_rgb,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_cloud_storage_config() {
        let dir = std::env::temp_dir().join(format!("myfiles-cloud-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let c = make_custom_cloud("TeraBox", "com.dubox.drive", "https://www.terabox.com", [31, 123, 255], 0);
        save_custom_clouds(&dir, &[c.clone()]);
        let loaded = load_custom_clouds(&dir);
        assert_eq!(loaded, vec![c]);
        let _ = fs::remove_dir_all(&dir);
    }
}
