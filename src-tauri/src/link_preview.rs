//! Website preview assets (og:image + real site icon) for open_url actions.
//!
//! Assets are fetched once in the background (on save and at startup) and kept
//! under `<orbit dir>/previews`; the overlay only checks the disk, so showing the
//! overlay never waits on the network. SVG icons are displayed through <img>,
//! where scripts inside them do not run. Raster og:images are shrunk first: the
//! webview holds them decoded, so their resolution is what costs memory.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use image::codecs::{jpeg::JpegEncoder, png::PngDecoder, webp::WebPDecoder};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use tracing::{info, warn};

use crate::app::get_orbit_dir;
use crate::app_icons;
use crate::config::{ActionConfig, AppConfig};

const PAGE_LIMIT_BYTES: u64 = 1_000_000;
const ASSET_LIMIT_BYTES: u64 = 4_000_000;
const FETCH_TIMEOUT: Duration = Duration::from_secs(6);
/// og:images are drawn as a 128 CSS px circle: enough for 200 % scaling.
const IMAGE_SHORT_SIDE: u32 = 256;
const JPEG_QUALITY: u8 = 85;
/// Decoding limits, because the files come from arbitrary sites.
const DECODE_MAX_SIDE: u32 = 10_000;
const DECODE_MAX_BYTES: u64 = 128_000_000;

static REFRESH_RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Default, PartialEq)]
pub struct PreviewLinks {
    pub image: Option<String>,
    pub icon: Option<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct PreviewAssets {
    pub image: Option<PathBuf>,
    pub icon: Option<PathBuf>,
}

pub fn previews_dir() -> Option<PathBuf> {
    get_orbit_dir().map(|dir| dir.join("previews"))
}

/// The URL Orbit actually opens: values without a scheme are treated as https.
pub fn normalize_site_url(value: &str) -> Option<String> {
    let value = value.trim();
    if value.starts_with("http://") || value.starts_with("https://") {
        Some(value.to_string())
    } else if !value.is_empty() && !value.contains("://") && !value.contains(' ') {
        Some(format!("https://{value}"))
    } else {
        None
    }
}

/// FNV-1a 64-bit: stable across Rust versions, unlike `DefaultHasher`.
pub fn cache_stem(url: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in url.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub fn cached_assets(dir: &Path, url: &str) -> PreviewAssets {
    let stem = cache_stem(url);
    let mut assets = PreviewAssets::default();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return assets;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(&format!("{stem}-image.")) {
            assets.image = Some(entry.path());
        } else if name.starts_with(&format!("{stem}-icon.")) {
            assets.icon = Some(entry.path());
        }
    }
    assets
}

fn origin(url: &str) -> Option<&str> {
    let scheme_end = url.find("://")?;
    let scheme = &url[..scheme_end];
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let host_start = scheme_end + 3;
    let host_end = url[host_start..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |i| host_start + i);
    Some(&url[..host_end])
}

pub fn resolve_url(base: &str, href: &str) -> Option<String> {
    let href = href.trim();
    if href.starts_with("http://") || href.starts_with("https://") {
        return Some(href.to_string());
    }
    let base_origin = origin(base)?;
    if let Some(rest) = href.strip_prefix("//") {
        let scheme = &base[..base.find("://")?];
        return Some(format!("{scheme}://{rest}"));
    }
    if href.starts_with('/') {
        return Some(format!("{base_origin}{href}"));
    }
    // Any other scheme (data:, javascript:, ...) is not fetchable.
    let first_sep = href.find(['/', '?', '#']).unwrap_or(href.len());
    if href.is_empty() || href[..first_sep].contains(':') {
        return None;
    }
    let path = &base[base_origin.len()..];
    let path = &path[..path.find(['?', '#']).unwrap_or(path.len())];
    let dir = &path[..path.rfind('/').map_or(0, |i| i + 1)];
    let dir = if dir.is_empty() { "/" } else { dir };
    Some(format!("{base_origin}{dir}{href}"))
}

fn decode_entities(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&#x2F;", "/")
}

/// Attributes of every `<name ...>` tag, names lowercased.
fn tag_attributes(html: &str, name: &str) -> Vec<Vec<(String, String)>> {
    let lower = html.to_ascii_lowercase();
    let open = format!("<{name}");
    let mut tags = Vec::new();
    let mut from = 0;
    while let Some(found) = lower[from..].find(&open) {
        let start = from + found + open.len();
        let Some(len) = lower[start..].find('>') else {
            break;
        };
        tags.push(parse_attributes(&html[start..start + len]));
        from = start + len;
    }
    tags
}

fn parse_attributes(raw: &str) -> Vec<(String, String)> {
    let chars: Vec<char> = raw.chars().collect();
    let mut attrs = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && (chars[i].is_whitespace() || chars[i] == '/') {
            i += 1;
        }
        let name_start = i;
        while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '=' {
            i += 1;
        }
        let name: String = chars[name_start..i].iter().collect::<String>().to_ascii_lowercase();
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < chars.len() && chars[i] == '=' {
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if i < chars.len() && (chars[i] == '"' || chars[i] == '\'') {
                let quote = chars[i];
                i += 1;
                let value_start = i;
                while i < chars.len() && chars[i] != quote {
                    i += 1;
                }
                value = chars[value_start..i].iter().collect();
                i += 1;
            } else {
                let value_start = i;
                while i < chars.len() && !chars[i].is_whitespace() {
                    i += 1;
                }
                value = chars[value_start..i].iter().collect();
            }
        }
        if !name.is_empty() {
            attrs.push((name, decode_entities(&value)));
        }
    }
    attrs
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
}

pub fn find_preview_links(html: &str, page_url: &str) -> PreviewLinks {
    let metas = tag_attributes(html, "meta");
    let meta_image = |key: &str| {
        metas.iter().find_map(|tag| {
            let matches = attr(tag, "property").or(attr(tag, "name"))?.eq_ignore_ascii_case(key);
            if matches { attr(tag, "content") } else { None }
        })
    };
    let image = meta_image("og:image")
        .or_else(|| meta_image("twitter:image"))
        .and_then(|href| resolve_url(page_url, href));

    let links = tag_attributes(html, "link");
    let rel_has = |tag: &[(String, String)], wanted: &str| {
        attr(tag, "rel").is_some_and(|rel| {
            rel.split_whitespace().any(|part| part.eq_ignore_ascii_case(wanted))
        })
    };
    let is_svg = |tag: &[(String, String)]| {
        attr(tag, "type").is_some_and(|t| t.contains("svg"))
            || attr(tag, "href").is_some_and(|h| h.split(['?', '#']).next().unwrap_or(h).ends_with(".svg"))
    };
    let icon_href = links
        .iter()
        .find(|tag| rel_has(tag, "icon") && is_svg(tag))
        .or_else(|| links.iter().find(|tag| rel_has(tag, "apple-touch-icon")))
        .or_else(|| links.iter().find(|tag| rel_has(tag, "icon")))
        .and_then(|tag| attr(tag, "href"));
    let icon = icon_href
        .and_then(|href| resolve_url(page_url, href))
        .or_else(|| origin(page_url).map(|o| format!("{o}/favicon.ico")));

    PreviewLinks { image, icon }
}

pub fn asset_extension(content_type: &str, url: &str) -> Option<&'static str> {
    let mime = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    let by_mime = match mime.as_str() {
        "image/svg+xml" => Some("svg"),
        "image/png" => Some("png"),
        "image/x-icon" | "image/vnd.microsoft.icon" => Some("ico"),
        "image/jpeg" | "image/jpg" => Some("jpg"),
        "image/webp" => Some("webp"),
        "image/gif" => Some("gif"),
        _ => None,
    };
    if by_mime.is_some() || mime.starts_with("text/") {
        return by_mime;
    }
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    let ext = path.rsplit('/').next()?.rsplit_once('.')?.1.to_string();
    match ext.as_str() {
        "svg" => Some("svg"),
        "png" => Some("png"),
        "ico" => Some("ico"),
        "jpg" | "jpeg" => Some("jpg"),
        "webp" => Some("webp"),
        "gif" => Some("gif"),
        _ => None,
    }
}

fn read_limited(response: ureq::Response, limit: u64) -> std::io::Result<Vec<u8>> {
    let mut body = Vec::new();
    response.into_reader().take(limit).read_to_end(&mut body)?;
    Ok(body)
}

fn download_asset(agent: &ureq::Agent, dir: &Path, stem: &str, kind: &str, url: &str) -> Result<(), String> {
    let response = agent.get(url).call().map_err(|e| e.to_string())?;
    let content_type = response.content_type().to_string();
    let ext = asset_extension(&content_type, url).ok_or_else(|| format!("not an image: {content_type}"))?;
    let body = read_limited(response, ASSET_LIMIT_BYTES).map_err(|e| e.to_string())?;
    if body.is_empty() {
        return Err("empty body".to_string());
    }
    let shrunk = if kind == "image" { shrink_image(&body) } else { None };
    let (body, ext) = shrunk.unwrap_or((body, ext));
    store_asset(dir, stem, kind, ext, &body)
}

/// Write `<stem>-<kind>.<ext>` atomically and drop the same asset under any
/// other extension, so a stem never keeps two files of one kind.
pub(crate) fn store_asset(dir: &Path, stem: &str, kind: &str, ext: &str, body: &[u8]) -> Result<(), String> {
    let target = dir.join(format!("{stem}-{kind}.{ext}"));
    // Named so that cached_assets does not take a half-written file for an asset.
    let temp = dir.join(format!("part-{stem}-{kind}"));
    std::fs::write(&temp, body).map_err(|e| e.to_string())?;
    std::fs::rename(&temp, &target).map_err(|e| e.to_string())?;

    let prefix = format!("{stem}-{kind}.");
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        if entry.file_name().to_string_lossy().starts_with(&prefix) && entry.path() != target {
            std::fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Re-encode an image whose shorter side exceeds IMAGE_SHORT_SIDE, as PNG when
/// it has alpha and JPEG otherwise. None means keep the file as it is: small
/// enough, animated, or not decodable (SVG included).
fn shrink_image(bytes: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    if is_animated(bytes, reader.format()?) {
        return None;
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(DECODE_MAX_SIDE);
    limits.max_image_height = Some(DECODE_MAX_SIDE);
    limits.max_alloc = Some(DECODE_MAX_BYTES);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    let short = width.min(height);
    if short <= IMAGE_SHORT_SIDE || decoder.total_bytes() > DECODE_MAX_BYTES {
        return None;
    }
    // Re-encoding drops the EXIF rotation, so it is applied to the pixels.
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let scaled = |side: u32| (f64::from(side) * f64::from(IMAGE_SHORT_SIDE) / f64::from(short)).round() as u32;
    let mut image = DynamicImage::from_decoder(decoder).ok()?.resize_exact(
        scaled(width),
        scaled(height),
        image::imageops::FilterType::Triangle,
    );
    image.apply_orientation(orientation);

    let mut out = Cursor::new(Vec::new());
    if image.color().has_alpha() {
        image.into_rgba8().write_to(&mut out, ImageFormat::Png).ok()?;
        Some((out.into_inner(), "png"))
    } else {
        JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY).encode_image(&image.into_rgb8()).ok()?;
        Some((out.into_inner(), "jpg"))
    }
}

/// GIFs always count as animated: a still one is not worth telling apart.
fn is_animated(bytes: &[u8], format: ImageFormat) -> bool {
    match format {
        ImageFormat::Gif => true,
        ImageFormat::WebP => WebPDecoder::new(Cursor::new(bytes)).is_ok_and(|d| d.has_animation()),
        ImageFormat::Png => PngDecoder::new(Cursor::new(bytes)).is_ok_and(|d| d.is_apng().unwrap_or(false)),
        _ => false,
    }
}

/// Shrink og:images cached before shrinking existed. Only the header of each
/// file is read unless it is oversized.
fn shrink_cached_images(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let Some((stem, ext)) = name.split_once("-image.") else {
            continue;
        };
        if ext == "part" || !is_oversized(&path) {
            continue;
        }
        let Some((body, ext)) = std::fs::read(&path).ok().and_then(|bytes| shrink_image(&bytes)) else {
            continue;
        };
        match store_asset(dir, stem, "image", ext, &body) {
            Ok(()) => info!("link preview {name} shrunk"),
            Err(e) => warn!("shrinking link preview {name} failed: {e}"),
        }
    }
}

fn is_oversized(path: &Path) -> bool {
    ImageReader::open(path)
        .and_then(|reader| reader.with_guessed_format())
        .is_ok_and(|reader| reader.into_dimensions().is_ok_and(|(w, h)| w.min(h) > IMAGE_SHORT_SIDE))
}

/// Where to look for an icon: what the page declares, then the usual places.
fn icon_candidates(declared: Option<String>, site: &str) -> Vec<String> {
    let mut urls: Vec<String> = declared.into_iter().collect();
    if let Some(origin) = origin(site) {
        for path in ["/apple-touch-icon.png", "/favicon.ico"] {
            let url = format!("{origin}{path}");
            if !urls.contains(&url) {
                urls.push(url);
            }
        }
    }
    urls
}

fn fetch_page_links(agent: &ureq::Agent, site: &str) -> Result<PreviewLinks, String> {
    let response = agent.get(site).call().map_err(|e| e.to_string())?;
    // Redirects (e.g. youtube.com -> www.youtube.com) change the base for relative links.
    let final_url = response.get_url().to_string();
    let page = read_limited(response, PAGE_LIMIT_BYTES).map_err(|e| e.to_string())?;
    Ok(find_preview_links(&String::from_utf8_lossy(&page), &final_url))
}

fn fetch_site(agent: &ureq::Agent, dir: &Path, site: &str) -> Result<(), String> {
    // Some sites (claude.ai) refuse their page to anything but a browser and
    // still serve their icon.
    let links = fetch_page_links(agent, site).unwrap_or_else(|e| {
        warn!("link preview page for {site} failed: {e}");
        PreviewLinks::default()
    });
    let stem = cache_stem(site);
    if let Some(url) = links.image {
        if let Err(e) = download_asset(agent, dir, &stem, "image", &url) {
            warn!("link preview image for {site} failed: {e}");
        }
    }
    let mut last_error = "no icon address".to_string();
    for url in icon_candidates(links.icon, site) {
        match download_asset(agent, dir, &stem, "icon", &url) {
            Ok(()) => return Ok(()),
            Err(e) => last_error = e,
        }
    }
    Err(format!("no icon: {last_error}"))
}

fn site_urls(config: &AppConfig) -> Vec<String> {
    let mut urls: Vec<String> = config
        .all_actions()
        .filter_map(|action| match action {
            ActionConfig::OpenUrl { value, .. } => normalize_site_url(value),
            _ => None,
        })
        .collect();
    urls.sort();
    urls.dedup();
    urls
}

fn app_values(config: &AppConfig) -> Vec<String> {
    let mut values: Vec<String> = config
        .all_actions()
        .filter_map(|action| match action {
            ActionConfig::OpenApp { value, .. } => Some(value.clone()),
            _ => None,
        })
        .collect();
    values.sort();
    values.dedup();
    values
}

/// Cached real icon per raw open_url or open_app value, for the settings action grid.
pub fn icon_paths(config: &AppConfig, dir: &Path) -> std::collections::HashMap<String, String> {
    config
        .all_actions()
        .filter_map(|action| {
            let (value, icon) = match action {
                ActionConfig::OpenUrl { value, .. } => (value, cached_assets(dir, &normalize_site_url(value)?).icon?),
                ActionConfig::OpenApp { value, .. } => (value, app_icons::cached_icon(dir, value)?),
                _ => return None,
            };
            Some((value.clone(), icon.to_string_lossy().into_owned()))
        })
        .collect()
}

/// Bring the cache up to date on a background thread: shrink old og:images,
/// extract missing app icons, fetch missing site previews. A refresh already running is
/// not doubled; the next save or start picks up anything it missed.
pub fn refresh_in_background(config: &AppConfig) {
    let Some(dir) = previews_dir() else {
        return;
    };
    let urls = site_urls(config);
    let apps = app_values(config);
    if REFRESH_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        if let Err(e) = std::fs::create_dir_all(&dir) {
            warn!("link preview dir {dir:?}: {e}");
        } else {
            shrink_cached_images(&dir);
            app_icons::extract_missing(&dir, &apps);
            let agent = ureq::AgentBuilder::new()
                .timeout(FETCH_TIMEOUT)
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Orbit")
                .build();
            for site in urls {
                if cached_assets(&dir, &site).icon.is_some() {
                    continue;
                }
                match fetch_site(&agent, &dir, &site) {
                    Ok(()) => info!("link preview cached for {site}"),
                    Err(e) => warn!("link preview for {site} failed: {e}"),
                }
            }
        }
        REFRESH_RUNNING.store(false, Ordering::SeqCst);
    });
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_and_protocol_relative_urls() {
        let base = "https://www.youtube.com/feed/home?x=1";
        assert_eq!(resolve_url(base, "https://cdn.x.com/a.png").as_deref(), Some("https://cdn.x.com/a.png"));
        assert_eq!(resolve_url(base, "//cdn.x.com/a.png").as_deref(), Some("https://cdn.x.com/a.png"));
        assert_eq!(resolve_url(base, "/s/icon.svg").as_deref(), Some("https://www.youtube.com/s/icon.svg"));
        assert_eq!(resolve_url(base, "img/og.jpg").as_deref(), Some("https://www.youtube.com/feed/img/og.jpg"));
        assert_eq!(resolve_url(base, "data:image/png;base64,AAA"), None);
        assert_eq!(resolve_url(base, "javascript:alert(1)"), None);
    }

    #[test]
    fn finds_og_image_and_prefers_svg_icon() {
        let html = r#"<html><head>
            <link rel="icon" href="/favicon-32.png" sizes="32x32">
            <link href="/apple.png" rel="apple-touch-icon">
            <link rel="icon" type="image/svg+xml" href="/logo.svg">
            <meta content="https://img.site.com/og.jpg" property="og:image">
        </head></html>"#;
        let links = find_preview_links(html, "https://site.com/page");
        assert_eq!(links.image.as_deref(), Some("https://img.site.com/og.jpg"));
        assert_eq!(links.icon.as_deref(), Some("https://site.com/logo.svg"));
    }

    #[test]
    fn icon_falls_back_to_apple_touch_then_favicon_ico() {
        let apple = r#"<link rel='shortcut icon' href='/f.ico'><link rel='apple-touch-icon' href='/a.png'>"#;
        assert_eq!(find_preview_links(apple, "https://a.com/").icon.as_deref(), Some("https://a.com/a.png"));
        let plain = r#"<LINK REL="Icon" HREF="/f.png">"#;
        assert_eq!(find_preview_links(plain, "https://a.com/x").icon.as_deref(), Some("https://a.com/f.png"));
        let none = "<html><head><title>x</title></head></html>";
        let links = find_preview_links(none, "https://a.com/deep/path");
        assert_eq!(links.icon.as_deref(), Some("https://a.com/favicon.ico"));
        assert_eq!(links.image, None);
    }

    #[test]
    fn twitter_image_is_used_when_og_image_missing() {
        let html = r#"<meta name="twitter:image" content="/tw.png">"#;
        assert_eq!(find_preview_links(html, "https://b.com").image.as_deref(), Some("https://b.com/tw.png"));
    }

    #[test]
    fn html_entities_in_attribute_urls_are_decoded() {
        let html = r#"<meta property="og:image" content="https://x.com/i.jpg?a=1&amp;b=2">"#;
        assert_eq!(find_preview_links(html, "https://x.com").image.as_deref(), Some("https://x.com/i.jpg?a=1&b=2"));
    }

    #[test]
    fn extension_follows_content_type_then_url() {
        assert_eq!(asset_extension("image/svg+xml; charset=utf-8", "https://a/x"), Some("svg"));
        assert_eq!(asset_extension("image/x-icon", "https://a/x"), Some("ico"));
        assert_eq!(asset_extension("image/jpeg", "https://a/x"), Some("jpg"));
        assert_eq!(asset_extension("application/octet-stream", "https://a/f.webp?v=2"), Some("webp"));
        assert_eq!(asset_extension("text/html", "https://a/page"), None);
    }

    #[test]
    fn icon_paths_map_raw_action_values_to_cached_icons() {
        let dir = std::env::temp_dir().join(format!("orbit-icon-map-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stem = cache_stem("https://youtube.com");
        std::fs::write(dir.join(format!("{stem}-icon.png")), "png").unwrap();
        let mut config = crate::config::defaults::default_config();
        config.actions.clear();
        config.actions.insert(
            crate::config::Direction::Up,
            ActionConfig::OpenUrl { label: "yt".into(), value: "youtube.com".into() },
        );
        config.actions.insert(
            crate::config::Direction::Down,
            ActionConfig::OpenUrl { label: "x".into(), value: "https://nocache.example".into() },
        );
        let app_icon = dir.join(format!("{}-icon.png", cache_stem("app:wt.exe")));
        std::fs::write(&app_icon, "png").unwrap();
        config.actions.insert(
            crate::config::Direction::Left,
            ActionConfig::OpenApp { label: "t".into(), value: "WT.exe".into() },
        );
        let map = icon_paths(&config, &dir);
        assert_eq!(map.len(), 2);
        assert_eq!(map.get("WT.exe").map(String::as_str), Some(app_icon.to_string_lossy().as_ref()));
        assert_eq!(map.get("youtube.com").map(String::as_str), Some(dir.join(format!("{stem}-icon.png")).to_string_lossy().as_ref()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn encoded(image: DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    fn shrunk_size(bytes: &[u8]) -> Option<(&'static str, u32, u32)> {
        let (body, ext) = shrink_image(bytes)?;
        let image = image::load_from_memory(&body).unwrap();
        Some((ext, image.width(), image.height()))
    }

    #[test]
    fn shrinking_keeps_the_aspect_and_never_enlarges() {
        let wide = encoded(DynamicImage::new_rgb8(1200, 600), ImageFormat::Jpeg);
        assert_eq!(shrunk_size(&wide), Some(("jpg", 512, 256)));
        let tall = encoded(DynamicImage::new_rgba8(300, 900), ImageFormat::Png);
        assert_eq!(shrunk_size(&tall), Some(("png", 256, 768)));
        let small = encoded(DynamicImage::new_rgb8(900, 256), ImageFormat::Png);
        assert_eq!(shrunk_size(&small), None);
    }

    #[test]
    fn images_that_cannot_be_shrunk_are_kept() {
        assert_eq!(shrink_image(b"<svg xmlns='http://www.w3.org/2000/svg'/>"), None);
        assert_eq!(shrink_image(b"not an image"), None);
        let gif = encoded(DynamicImage::new_rgba8(400, 400), ImageFormat::Gif);
        assert_eq!(shrink_image(&gif), None);
        let too_wide = encoded(DynamicImage::new_luma8(DECODE_MAX_SIDE + 1, 300), ImageFormat::Png);
        assert_eq!(shrink_image(&too_wide), None);
    }

    #[test]
    fn cached_images_are_shrunk_without_leaving_the_old_file() {
        let dir = std::env::temp_dir().join(format!("orbit-shrink-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let big = encoded(DynamicImage::new_rgb8(1200, 630), ImageFormat::Png);
        let small = encoded(DynamicImage::new_rgb8(200, 100), ImageFormat::Png);
        std::fs::write(dir.join("aa-image.png"), &big).unwrap();
        std::fs::write(dir.join("aa-icon.png"), &big).unwrap();
        std::fs::write(dir.join("bb-image.png"), &small).unwrap();
        std::fs::write(dir.join("cc-image.svg"), "<svg/>").unwrap();

        shrink_cached_images(&dir);

        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["aa-icon.png", "aa-image.jpg", "bb-image.png", "cc-image.svg"]);
        assert_eq!(image::image_dimensions(dir.join("aa-image.jpg")).unwrap(), (488, 256));
        assert_eq!(std::fs::read(dir.join("aa-icon.png")).unwrap(), big);
        assert_eq!(std::fs::read(dir.join("bb-image.png")).unwrap(), small);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nested_sites_and_apps_are_collected() {
        let mut config = crate::config::defaults::default_config();
        config.actions.clear();
        let steps = vec![
            ActionConfig::OpenUrl { label: String::new(), value: "a.com".into() },
            ActionConfig::OpenApp { label: String::new(), value: "wt.exe".into() },
        ];
        config
            .actions
            .insert(crate::config::Direction::Up, ActionConfig::Sequence { label: "s".into(), steps });
        assert_eq!(site_urls(&config), ["https://a.com"]);
        assert_eq!(app_values(&config), ["wt.exe"]);
    }

    #[test]
    fn cache_stem_is_stable_and_distinct() {
        assert_eq!(cache_stem("https://a.com"), cache_stem("https://a.com"));
        assert_ne!(cache_stem("https://a.com"), cache_stem("https://b.com"));
        assert_eq!(cache_stem("https://a.com").len(), 16);
    }

    #[test]
    fn cached_assets_are_found_by_kind() {
        let dir = std::env::temp_dir().join(format!("orbit-preview-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stem = cache_stem("https://c.com");
        std::fs::write(dir.join(format!("{stem}-icon.svg")), "<svg/>").unwrap();
        let found = cached_assets(&dir, "https://c.com");
        assert_eq!(found.icon, Some(dir.join(format!("{stem}-icon.svg"))));
        assert_eq!(found.image, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Answers each path from `routes` (status, type, body); anything else is a 404.
    fn serve(routes: &'static [(&'static str, u16, &'static str, &'static str)]) -> String {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let site = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream);
                let mut request = String::new();
                reader.read_line(&mut request).unwrap();
                let mut header = String::new();
                while reader.read_line(&mut header).unwrap() > 2 {
                    header.clear();
                }
                let path = request.split(' ').nth(1).unwrap();
                let (status, mime, body) = routes
                    .iter()
                    .find(|route| route.0 == path)
                    .map_or((404, "text/html", "no"), |r| (r.1, r.2, r.3));
                write!(
                    reader.get_mut(),
                    "HTTP/1.1 {status} X\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        site
    }

    fn fetched_icon(site: &str) -> (Result<(), String>, Option<String>) {
        let dir = std::env::temp_dir().join(format!("orbit-icon-test-{}", cache_stem(site)));
        std::fs::create_dir_all(&dir).unwrap();
        let result = fetch_site(&ureq::Agent::new(), &dir, site);
        let icon = cached_assets(&dir, site).icon.map(|path| std::fs::read_to_string(path).unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
        (result, icon)
    }

    #[test]
    fn a_site_that_refuses_its_page_still_gets_its_icon() {
        let site = serve(&[("/", 403, "text/html", "no"), ("/apple-touch-icon.png", 200, "image/png", "touch")]);
        assert_eq!(fetched_icon(&site), (Ok(()), Some("touch".into())));
    }

    #[test]
    fn a_broken_declared_icon_falls_back_to_the_usual_places() {
        let site = serve(&[
            ("/", 200, "text/html", "<link rel=icon href=/gone.png>"),
            ("/favicon.ico", 200, "image/x-icon", "ico"),
        ]);
        assert_eq!(fetched_icon(&site), (Ok(()), Some("ico".into())));
    }

    #[test]
    fn a_site_without_any_icon_reports_it() {
        let (result, icon) = fetched_icon(&serve(&[]));
        assert!(result.is_err());
        assert_eq!(icon, None);
    }
}
