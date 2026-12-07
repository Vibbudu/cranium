use std::collections::HashSet;
use std::sync::OnceLock;

static BLOCKED_DOMAINS: OnceLock<HashSet<&'static str>> = OnceLock::new();

fn blocked_set() -> &'static HashSet<&'static str> {
    BLOCKED_DOMAINS.get_or_init(|| {
        [
            "doubleclick.net",
            "googlesyndication.com",
            "googleadservices.com",
            "google-analytics.com",
            "googletagmanager.com",
            "adservice.google.com",
            "pagead2.googlesyndication.com",
            "connect.facebook.net",
            "pixel.facebook.com",
            "analytics.tiktok.com",
            "ads.twitter.com",
            "analytics.twitter.com",
            "ads-api.twitter.com",
            "scorecardresearch.com",
            "quantserve.com",
            "taboola.com",
            "outbrain.com",
            "criteo.com",
            "adnxs.com",
            "pubmatic.com",
            "rubiconproject.com",
            "openx.net",
            "casalemedia.com",
            "amazon-adsystem.com",
            "hotjar.com",
            "mixpanel.com",
            "segment.io",
            "amplitude.com",
            "newrelic.com",
            "nr-data.net",
            "sentry.io",
            "demdex.net",
            "krxd.net",
            "moatads.com",
            "adsrvr.org",
            "serving-sys.com",
            "zedo.com",
            "sharethrough.com",
            "mediavine.com",
            "adroll.com",
        ]
        .into_iter()
        .collect()
    })
}

pub fn should_block_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let rest = match lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")) {
        Some(r) => r,
        None => return false,
    };
    let host_port = rest.split('/').next().unwrap_or("");
    let host = host_port.split(':').next().unwrap_or("");
    if host.is_empty() {
        return false;
    }

    let set = blocked_set();
    let parts: Vec<&str> = host.split('.').collect();
    for i in 0..parts.len().saturating_sub(1) {
        let candidate = parts[i..].join(".");
        if set.contains(candidate.as_str()) {
            return true;
        }
    }
    false
}
