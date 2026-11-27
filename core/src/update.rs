//! Update check, as in Oxide/Hearth: look at the GitHub releases, take the newest APK with a higher version.
use serde_json::Value;

pub fn semver(v: &str) -> (u32, u32, u32) {
    let mut p = v.trim_start_matches(|c: char| !c.is_ascii_digit()).split(|c: char| !c.is_ascii_digit()).map(|x| x.parse().unwrap_or(0));
    (p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0))
}

/// From the GitHub `releases` JSON: the highest version that has an asset ending in `asset_suffix`
/// (e.g. "-phone.apk"), as (version, download url). Drafts and prereleases are skipped.
pub fn newest_apk(json: &str, prefix: &str, asset_suffix: &str) -> Option<(String, String)> {
    let v: Value = serde_json::from_str(json).ok()?;
    let mut best: Option<(String, String)> = None;
    for rel in v.as_array()? {
        if rel["draft"].as_bool() == Some(true) || rel["prerelease"].as_bool() == Some(true) {
            continue;
        }
        let tag = rel["tag_name"].as_str().unwrap_or("");
        if !tag.starts_with(prefix) {
            continue;
        }
        let ver = tag[prefix.len()..].to_string();
        for a in rel["assets"].as_array().into_iter().flatten() {
            let name = a["name"].as_str().unwrap_or("");
            let url = a["browser_download_url"].as_str().unwrap_or("");
            if name.ends_with(asset_suffix) && !url.is_empty() && best.as_ref().map_or(true, |(b, _)| semver(&ver) > semver(b)) {
                best = Some((ver.clone(), url.to_string()));
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picks_newest() {
        let j = r#"[{"tag_name":"phone-v0.1.0","assets":[{"name":"smplanner-phone.apk","browser_download_url":"u1"}]},
                    {"tag_name":"phone-v0.2.0","assets":[{"name":"smplanner-phone.apk","browser_download_url":"u2"}]}]"#;
        assert_eq!(newest_apk(j, "phone-v", "phone.apk"), Some(("0.2.0".into(), "u2".into())));
        assert!(semver("0.10.0") > semver("0.9.9"));
    }
}

/// Same as Oxide: read GitHub's `releases.atom` feed (no API rate limit). Tags look like "phone-v0.2.0"; the APK
/// is `<repo>/releases/download/<tag>/<file_prefix>-<version>.apk`. Returns (version, download url).
pub fn newest_from_atom(feed: &str, repo_url: &str, tag_prefix: &str, file_prefix: &str) -> Option<(String, String)> {
    let mut best: Option<String> = None;
    for part in feed.split("/releases/tag/").skip(1) {
        let tag: String = part.chars().take_while(|c| !matches!(c, '"' | '<' | '&' | ' ')).collect();
        let Some(v) = tag.strip_prefix(tag_prefix) else { continue };
        if best.as_ref().map_or(true, |b| semver(v) > semver(b)) {
            best = Some(v.to_string());
        }
    }
    best.map(|v| (v.clone(), format!("{repo_url}/releases/download/{tag_prefix}{v}/{file_prefix}-{v}.apk")))
}

#[cfg(test)]
mod atom_tests {
    use super::*;
    #[test]
    fn atom() {
        let f = r#"<link href="https://github.com/x/y/releases/tag/phone-v0.1.0"/><link href="https://github.com/x/y/releases/tag/watch-v9.0.0"/><link href="https://github.com/x/y/releases/tag/phone-v0.2.0"/>"#;
        let (v, u) = newest_from_atom(f, "https://github.com/x/y", "phone-v", "smplanner-phone").unwrap();
        assert_eq!(v, "0.2.0");
        assert!(u.ends_with("/phone-v0.2.0/smplanner-phone-0.2.0.apk"));
    }
}
