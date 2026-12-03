//! Optional statistics with [Umami](https://umami.is), through the shared
//! building block `hp-umami.js` of all brands.
//!
//! `UMAMI_URL` is the address of the Umami server (or the full URL of its
//! tracker script, e.g. `https://umami.example.com/hp.js`). Two websites are
//! counted separately, each only when its id is set:
//! - `UMAMI_WEBSITE_ID`: the app itself, loaded through [`get_analytics`]
//!   (paths `/app/<area>`);
//! - `UMAMI_LINKS_ID`: the public share pages (shared by all services on the
//!   links address), embedded with [`share_tag`] (path `/link/`) and
//!   [`hint_tag`] (path `/link/hinweis`).
//!
//! `UMAMI_DOMAINS` (optional, comma separated) lists the real hosts; visits
//! from any other host (local tests, test deploys) are not counted.
//!
//! Every page gets two lines, in this order: `hp-umami.js` from this server
//! (same origin) and the Umami tracker with `data-before-send="hpSend"`. The
//! building block reports fixed paths, the tag [`BRAND`], an empty title and
//! (on link pages) an empty referrer, and drops everything else. Code only
//! calls `hp.page(…)` and `hp.track(…)`, never Umami directly.

use axum::http::{header, HeaderValue};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;

/// The shared building block, a byte-identical copy of the one source in
/// Smart Albums (checked by [`tests::building_block_is_the_shared_copy`]).
pub const HP_UMAMI_JS: &str = include_str!("hp-umami.js");

/// Umami tag of this brand (app and share pages).
pub const BRAND: &str = "face-timelapse";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Umami {
    /// URL of the tracker script
    pub script: String,
    pub website_id: String,
    /// The brand, `data-tag` and `data-brand`
    pub tag: &'static str,
    /// `data-domains`: the real hosts, comma separated; none = all hosts count
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domains: Option<String>,
}

/// Umami settings of the app from the environment, `None` when not configured.
pub fn umami() -> Option<Umami> {
    umami_for("UMAMI_WEBSITE_ID")
}

/// Umami settings of the share pages, `None` without `UMAMI_LINKS_ID`.
fn umami_links() -> Option<Umami> {
    umami_for("UMAMI_LINKS_ID")
}

fn umami_for(id_var: &str) -> Option<Umami> {
    let env = |k: &str| std::env::var(k).ok();
    from_values(
        env("UMAMI_URL").as_deref(),
        env(id_var).as_deref(),
        env("UMAMI_DOMAINS").as_deref(),
    )
}

fn from_values(url: Option<&str>, id: Option<&str>, domains: Option<&str>) -> Option<Umami> {
    let url = url?.trim().trim_end_matches('/');
    let id = id?.trim();
    let url_ok = (url.starts_with("https://") || url.starts_with("http://"))
        && url.len() > "https://".len()
        && !url
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '\\'));
    let id_ok = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !url_ok || !id_ok {
        if !url.is_empty() || !id.is_empty() {
            tracing::warn!("UMAMI_URL or an Umami website id is invalid, statistics are off");
        }
        return None;
    }
    let script = if url.ends_with(".js") {
        url.to_string()
    } else {
        format!("{url}/script.js")
    };
    Some(Umami {
        script,
        website_id: id.to_string(),
        tag: BRAND,
        domains: clean_domains(domains.unwrap_or("")),
    })
}

/// Host names of `UMAMI_DOMAINS`: letters, digits, `.`, `-` and a port;
/// anything else is dropped. `None` when nothing is left.
fn clean_domains(list: &str) -> Option<String> {
    let hosts: Vec<String> = list
        .split(',')
        .map(|h| h.trim().to_ascii_lowercase())
        .filter(|h| {
            !h.is_empty()
                && h.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
        })
        .collect();
    (!hosts.is_empty()).then(|| hosts.join(","))
}

/// `GET /api/analytics`: tracker for the app, `null` when off.
pub async fn get_analytics() -> Json<Option<Umami>> {
    Json(umami())
}

/// `GET /hp-umami.js` (app and share port): the building block.
pub async fn hp_umami_js() -> Response {
    (
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/javascript; charset=utf-8"),
            ),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=300"),
            ),
        ],
        HP_UMAMI_JS,
    )
        .into_response()
}

/// Both script lines of a public share page (website `UMAMI_LINKS_ID`, empty
/// without it). The page is reported as `/link/`, never with its token.
pub fn share_tag(prefix: &str) -> String {
    match umami_links() {
        Some(u) => lines(&u, prefix, "/link/", None),
        None => String::new(),
    }
}

/// The same for a hint page of a link (design decision 52): path
/// `/link/hinweis` and the event `Hinweis` with its `grund` (`ungueltig`,
/// `abgelaufen`, `nicht-aktiv`, `noch-nicht`, `passwort`, `gesperrt` or
/// `basis`).
pub fn hint_tag(prefix: &str, reason: &str) -> String {
    match umami_links() {
        Some(u) => lines(&u, prefix, "/link/hinweis", Some(reason)),
        None => String::new(),
    }
}

/// `prefix`: path of the links (the building block comes from the same
/// address as the page, e.g. `/face-timelapses/hp-umami.js`).
fn lines(u: &Umami, prefix: &str, path: &str, reason: Option<&str>) -> String {
    // Only plain names go into the page (prefix, path and reason are ours)
    let safe = |v: &str| {
        v.chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'))
            .collect::<String>()
    };
    let event = reason
        .map(|r| {
            format!(
                "<script>window.hp && hp.track('Hinweis', {{ grund: '{}' }});</script>\n",
                safe(r)
            )
        })
        .unwrap_or_default();
    let domains = u
        .domains
        .as_deref()
        .map(|d| format!(" data-domains=\"{d}\""))
        .unwrap_or_default();
    format!(
        "<script src=\"{prefix}/hp-umami.js\" data-brand=\"{tag}\" data-path=\"{path}\"></script>\n\
         {event}\
         <script defer src=\"{script}\" data-website-id=\"{id}\" data-tag=\"{tag}\" \
         data-before-send=\"hpSend\" data-exclude-search=\"true\"{domains}></script>\n",
        prefix = safe(prefix),
        path = safe(path),
        tag = u.tag,
        script = u.script,
        id = u.website_id,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    const SHA256: &str = "7f28adbeea75e6ef7621a691b8a605e76754db70530bb6b2d11ba45718ef4486";

    fn u(domains: Option<&str>) -> Umami {
        from_values(
            Some("https://umami.example.com/hp.js"),
            Some("abc-123"),
            domains,
        )
        .unwrap()
    }

    #[test]
    fn building_block_is_the_shared_copy() {
        let hash = Sha256::digest(HP_UMAMI_JS.as_bytes());
        let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, SHA256, "hp-umami.js must stay byte-identical");
    }

    /// Only the building block talks to Umami: no direct track calls and no
    /// event attributes anywhere else in the server or the frontend.
    #[test]
    fn no_direct_umami_calls() {
        let needles = [concat!("umami", ".track("), concat!("data-umami", "-event")];
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut seen = 0;
        let mut stack = vec![root.join("src"), root.join("frontend").join("src")];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
                if !matches!(ext, "rs" | "js" | "svelte" | "html" | "mjs" | "ts") {
                    continue;
                }
                if p.file_name().and_then(|n| n.to_str()) == Some("hp-umami.js") {
                    continue;
                }
                let text = std::fs::read_to_string(&p).unwrap_or_default();
                seen += 1;
                for n in needles {
                    assert!(!text.contains(n), "{} uses {n}", p.display());
                }
            }
        }
        assert!(seen > 10, "sources not found");
    }

    #[test]
    fn needs_both_values() {
        assert_eq!(from_values(None, Some("abc"), None), None);
        assert_eq!(
            from_values(Some("https://umami.example.com"), None, None),
            None
        );
        assert_eq!(from_values(Some(""), Some(""), None), None);
    }

    #[test]
    fn builds_script_url() {
        let u = from_values(
            Some(" https://umami.example.com/ "),
            Some("1234-abcd"),
            None,
        )
        .unwrap();
        assert_eq!(u.script, "https://umami.example.com/script.js");
        assert_eq!(u.website_id, "1234-abcd");
        assert_eq!(u.tag, "face-timelapse");
        assert_eq!(u.domains, None);
        let u = from_values(Some("https://stats.example.com/hp.js"), Some("1"), None).unwrap();
        assert_eq!(u.script, "https://stats.example.com/hp.js");
    }

    #[test]
    fn rejects_unsafe_values() {
        assert_eq!(
            from_values(Some("javascript:alert(1)"), Some("1"), None),
            None
        );
        assert_eq!(
            from_values(Some("https://a.com/\"><script>"), Some("1"), None),
            None
        );
        assert_eq!(
            from_values(Some("https://a.com"), Some("1\" onload=\"x"), None),
            None
        );
    }

    #[test]
    fn domains_are_plain_hosts() {
        assert_eq!(
            clean_domains(" App.Example.com , links.example.com,,"),
            Some("app.example.com,links.example.com".into())
        );
        assert_eq!(
            clean_domains("a.com,\"><x,b.com:8443"),
            Some("a.com,b.com:8443".into())
        );
        assert_eq!(clean_domains(" , "), None);
    }

    #[test]
    fn app_settings_as_json() {
        let json = serde_json::to_value(u(Some("app.example.com"))).unwrap();
        assert_eq!(json["script"], "https://umami.example.com/hp.js");
        assert_eq!(json["website_id"], "abc-123");
        assert_eq!(json["tag"], "face-timelapse");
        assert_eq!(json["domains"], "app.example.com");
        let json = serde_json::to_value(u(None)).unwrap();
        assert!(json.get("domains").is_none());
    }

    #[test]
    fn link_page_gets_both_lines_in_order() {
        let t = lines(
            &u(Some("links.example.com")),
            "/face-timelapses",
            "/link/",
            None,
        );
        let first = t.find("/face-timelapses/hp-umami.js").unwrap();
        let second = t.find("src=\"https://umami.example.com/hp.js\"").unwrap();
        assert!(first < second);
        assert!(t.contains(
            "<script src=\"/face-timelapses/hp-umami.js\" data-brand=\"face-timelapse\" \
             data-path=\"/link/\"></script>"
        ));
        assert!(t.contains(
            "<script defer src=\"https://umami.example.com/hp.js\" data-website-id=\"abc-123\" \
             data-tag=\"face-timelapse\" data-before-send=\"hpSend\" \
             data-exclude-search=\"true\" data-domains=\"links.example.com\"></script>"
        ));
        assert!(!t.contains("Hinweis"));
        assert!(!t.contains("onload"));
        // Without UMAMI_DOMAINS every host counts
        assert!(!lines(&u(None), "/x", "/link/", None).contains("data-domains"));
    }

    #[test]
    fn hint_page_reports_the_reason() {
        let t = lines(
            &u(None),
            "/face-timelapses",
            "/link/hinweis",
            Some("noch-nicht"),
        );
        assert!(t.contains("data-path=\"/link/hinweis\""));
        assert!(t.contains(
            "<script>window.hp && hp.track('Hinweis', { grund: 'noch-nicht' });</script>"
        ));
        // The event comes after the building block and before the tracker
        let block = t.find("hp-umami.js").unwrap();
        let event = t.find("hp.track").unwrap();
        let tracker = t.find("data-website-id").unwrap();
        assert!(block < event && event < tracker);
        // Unsafe characters never reach the page
        let t = lines(&u(None), "/x\"<", "/link/hinweis", Some("a'); x('"));
        assert!(!t.contains("x\"<") && !t.contains("');"));
    }

    #[test]
    fn no_id_no_lines() {
        if std::env::var("UMAMI_LINKS_ID").is_err() {
            assert_eq!(share_tag("/face-timelapses"), "");
            assert_eq!(hint_tag("/face-timelapses", "basis"), "");
        }
    }
}
