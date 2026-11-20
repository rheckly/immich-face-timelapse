//! Optional page-view statistics with [Umami](https://umami.is).
//!
//! `UMAMI_URL` is the address of the Umami server (or the full URL of its
//! tracker script). Two websites are counted separately, each only when its
//! id is set:
//! - `UMAMI_WEBSITE_ID`: the app itself, loaded through [`get_analytics`];
//! - `UMAMI_LINKS_ID`: the public share pages (shared by all services on the
//!   links address), embedded with [`share_tag`], which reports the page
//!   without its secret token and tags it with [`LINKS_TAG`].

use axum::Json;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Umami {
    /// URL of the tracker script
    pub script: String,
    pub website_id: String,
}

/// Umami settings of the app from the environment, `None` when not configured.
pub fn umami() -> Option<Umami> {
    umami_for("UMAMI_WEBSITE_ID")
}

/// Umami tag of the share pages; the services name their tags after their
/// app hosts (smart-album, mosaic, collage, reel, face-timelapse).
pub const LINKS_TAG: &str = "face-timelapse";

/// Umami settings of the share pages, `None` without `UMAMI_LINKS_ID`.
fn umami_links() -> Option<Umami> {
    umami_for("UMAMI_LINKS_ID")
}

fn umami_for(id_var: &str) -> Option<Umami> {
    from_values(
        std::env::var("UMAMI_URL").ok().as_deref(),
        std::env::var(id_var).ok().as_deref(),
    )
}

fn from_values(url: Option<&str>, id: Option<&str>) -> Option<Umami> {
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
    })
}

/// `GET /api/analytics`: tracker for the app, `null` when off.
pub async fn get_analytics() -> Json<Option<Umami>> {
    Json(umami())
}

/// Script tag for a public share page (website `UMAMI_LINKS_ID`, empty
/// without it). The share link holds a secret token, so the page is reported
/// as `<prefix>/` instead of its real address and without referrer; the
/// fixed tag [`LINKS_TAG`] keeps the services sharing the links website apart.
pub fn share_tag(prefix: &str) -> String {
    match umami_links() {
        Some(u) => tag(&u, prefix, None),
        None => String::new(),
    }
}

/// The same for a hint page of a link (design decision 52), with the event
/// `Hinweis` and its `grund` (`ungueltig`, `abgelaufen`, `nicht-aktiv`,
/// `noch-nicht`, `passwort` or `basis`).
pub fn hint_tag(prefix: &str, reason: &str) -> String {
    match umami_links() {
        Some(u) => tag(&u, prefix, Some(reason)),
        None => String::new(),
    }
}

fn tag(u: &Umami, prefix: &str, reason: Option<&str>) -> String {
    let tag = LINKS_TAG;
    // Only plain names go into the script (prefix and reason are ours)
    let safe = |v: &str| {
        v.chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'))
            .collect::<String>()
    };
    let prefix = safe(prefix);
    // Only the function form of umami.track: it replaces the url (which holds
    // the secret code) and the referrer. The form track('name', data) would
    // send the real address of the page.
    let event = reason
        .map(|r| {
            format!(
                " umami.track(function (p) {{ return Object.assign({{}}, p, \
                 {{ url: '{prefix}/', referrer: '', name: 'Hinweis', \
                 data: {{ grund: '{}' }} }}); }});",
                safe(r)
            )
        })
        .unwrap_or_default();
    format!(
        "<script defer src=\"{}\" data-website-id=\"{}\" data-tag=\"{tag}\" \
         data-auto-track=\"false\" \
         onload=\"umami.track(function (p) {{ p.url = '{prefix}/'; p.referrer = ''; \
         return p; }});{event}\"></script>\n",
        u.script, u.website_id
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_both_values() {
        assert_eq!(from_values(None, Some("abc")), None);
        assert_eq!(from_values(Some("https://umami.example.com"), None), None);
        assert_eq!(from_values(Some(""), Some("")), None);
    }

    #[test]
    fn builds_script_url() {
        let u = from_values(Some(" https://umami.example.com/ "), Some("1234-abcd")).unwrap();
        assert_eq!(u.script, "https://umami.example.com/script.js");
        assert_eq!(u.website_id, "1234-abcd");
        let u = from_values(Some("https://stats.example.com/x.js"), Some("1")).unwrap();
        assert_eq!(u.script, "https://stats.example.com/x.js");
    }

    #[test]
    fn rejects_unsafe_values() {
        assert_eq!(from_values(Some("javascript:alert(1)"), Some("1")), None);
        assert_eq!(
            from_values(Some("https://a.com/\"><script>"), Some("1")),
            None
        );
        assert_eq!(
            from_values(Some("https://a.com"), Some("1\" onload=\"x")),
            None
        );
    }

    #[test]
    fn share_tag_hides_token() {
        let u = from_values(Some("https://umami.example.com"), Some("abc")).unwrap();
        let t = tag(&u, "/face-timelapses", None);
        assert!(t.contains("data-auto-track=\"false\""));
        assert!(t.contains("p.url = '/face-timelapses/'"));
        assert!(t.contains("p.referrer = ''"));
        assert!(!t.contains("Hinweis"));
        assert!(t.contains("data-website-id=\"abc\""));
        assert!(t.contains("data-tag=\"face-timelapse\""));
    }

    #[test]
    fn hint_tag_reports_the_reason() {
        let u = from_values(Some("https://umami.example.com"), Some("abc")).unwrap();
        let t = tag(&u, "/face-timelapses", Some("noch-nicht"));
        assert!(t.contains("p.url = '/face-timelapses/'; p.referrer = ''"));
        assert!(t.contains(
            "umami.track(function (p) { return Object.assign({}, p, { url: '/face-timelapses/', \
             referrer: '', name: 'Hinweis', data: { grund: 'noch-nicht' } }); });"
        ));
        // Every call is the function form and sets url and referrer itself:
        // track('name', ..) would send the real address, code included
        for t in [&t, &tag(&u, "/face-timelapses", None)] {
            let calls = t.matches("umami.track(").count();
            assert!(calls > 0);
            assert_eq!(calls, t.matches("umami.track(function (p)").count());
            let urls = t.matches("p.url = '/face-timelapses/'").count()
                + t.matches("url: '/face-timelapses/'").count();
            assert_eq!(urls, calls);
            assert_eq!(t.matches("referrer").count(), calls);
        }
        // No id, no script
        if std::env::var("UMAMI_LINKS_ID").is_err() {
            assert_eq!(hint_tag("/face-timelapses", "basis"), "");
        }
    }
}
