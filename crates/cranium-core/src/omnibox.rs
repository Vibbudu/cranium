use std::collections::HashSet;

use crate::models::{BookmarkEntry, HistoryEntry, SearchEngineId, Tab};

pub struct SearchEngineConfig {
    pub id: SearchEngineId,
    pub name: &'static str,
    pub search_url_template: &'static str,
    pub suggest_url_template: &'static str,
}

pub fn get_search_engine(id: SearchEngineId) -> SearchEngineConfig {
    match id {
        SearchEngineId::Google => SearchEngineConfig {
            id,
            name: "Google",
            search_url_template: "https://www.google.com/search?q={query}",
            suggest_url_template: "https://suggestqueries.google.com/complete/search?client=firefox&q={query}",
        },
        SearchEngineId::DuckDuckGo => SearchEngineConfig {
            id,
            name: "DuckDuckGo",
            search_url_template: "https://duckduckgo.com/?q={query}",
            suggest_url_template: "https://duckduckgo.com/ac/?q={query}&type=list",
        },
        SearchEngineId::Bing => SearchEngineConfig {
            id,
            name: "Bing",
            search_url_template: "https://www.bing.com/search?q={query}",
            suggest_url_template: "https://api.bing.com/osjson.aspx?query={query}",
        },
        SearchEngineId::Brave => SearchEngineConfig {
            id,
            name: "Brave Search",
            search_url_template: "https://search.brave.com/search?q={query}",
            suggest_url_template: "https://search.brave.com/api/suggest?q={query}",
        },
        SearchEngineId::Perplexity => SearchEngineConfig {
            id,
            name: "Perplexity",
            search_url_template: "https://www.perplexity.ai/search?q={query}",
            suggest_url_template: "https://suggestqueries.google.com/complete/search?client=firefox&q={query}",
        },
    }
}

pub fn url_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavigationKind {
    Url,
    Search,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationResolution {
    pub url: String,
    pub kind: NavigationKind,
    pub display_label: String,
}

fn has_known_scheme(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    if let Some(pos) = lower.find("://") {
        let scheme = &lower[..pos];
        return !scheme.is_empty()
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'));
    }
    ["about:", "file:", "data:", "mailto:", "cranium:", "chrome:", "devtools:"]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

fn is_localhost_or_ip(s: &str) -> bool {
    let host_part = s.split('/').next().unwrap_or(s);
    let host_only = host_part.split(':').next().unwrap_or(host_part);
    if host_only.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let octets: Vec<&str> = host_only.split('.').collect();
    octets.len() == 4 && octets.iter().all(|o| !o.is_empty() && o.parse::<u8>().is_ok())
}

fn is_domain_like(s: &str) -> bool {
    let host_part = s.split('/').next().unwrap_or(s);
    let host_only = host_part.split(':').next().unwrap_or(host_part);
    let parts: Vec<&str> = host_only.split('.').collect();
    if parts.len() < 2 {
        return false;
    }
    let tld = parts.last().copied().unwrap_or("");
    tld.len() >= 2
        && tld.bytes().all(|b| b.is_ascii_alphabetic())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

pub fn resolve_navigation_input(raw_input: &str, engine_id: SearchEngineId) -> NavigationResolution {
    let trimmed = raw_input.trim();
    if trimmed.is_empty() {
        return NavigationResolution {
            url: "about:blank".to_string(),
            kind: NavigationKind::Url,
            display_label: "New Tab".to_string(),
        };
    }

    if !trimmed.contains(' ') {
        if is_localhost_or_ip(trimmed) {
            return NavigationResolution {
                url: format!("http://{trimmed}"),
                kind: NavigationKind::Url,
                display_label: trimmed.to_string(),
            };
        }
        if has_known_scheme(trimmed) {
            return NavigationResolution {
                url: trimmed.to_string(),
                kind: NavigationKind::Url,
                display_label: trimmed.to_string(),
            };
        }
        if is_domain_like(trimmed) {
            return NavigationResolution {
                url: format!("https://{trimmed}"),
                kind: NavigationKind::Url,
                display_label: trimmed.to_string(),
            };
        }
    }

    let engine = get_search_engine(engine_id);
    let encoded = url_encode_component(trimmed);
    NavigationResolution {
        url: engine.search_url_template.replace("{query}", &encoded),
        kind: NavigationKind::Search,
        display_label: format!("{trimmed} — Search {}", engine.name),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandItemKind {
    Navigate,
    Search,
    OpenTab,
    Bookmark,
    History,
    Suggestion,
    Command,
}

#[derive(Debug, Clone)]
pub struct CommandPaletteItem {
    pub id: String,
    pub kind: CommandItemKind,
    pub title: String,
    pub subtitle: String,
    pub url: Option<String>,
    pub tab_id: Option<String>,
    pub command_id: Option<String>,
    pub score: i32,
}

pub struct BuiltInCommandDef {
    pub id: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub keywords: &'static [&'static str],
}

pub const BUILTIN_COMMANDS: &[BuiltInCommandDef] = &[
    BuiltInCommandDef {
        id: "new-tab",
        title: "New Tab",
        subtitle: "Open a new tab in the active space",
        keywords: &["tab", "open"],
    },
    BuiltInCommandDef {
        id: "toggle-sidebar",
        title: "Toggle Sidebar",
        subtitle: "Show or hide the sidebar (Ctrl+S)",
        keywords: &["sidebar", "hide", "collapse"],
    },
    BuiltInCommandDef {
        id: "split-view",
        title: "Toggle Split View",
        subtitle: "View two tabs side by side (Ctrl+Shift+\\)",
        keywords: &["split", "pane", "side"],
    },
    BuiltInCommandDef {
        id: "toggle-reader",
        title: "Toggle Reader Mode",
        subtitle: "Clean distraction-free article styling",
        keywords: &["reader", "article", "clean"],
    },
    BuiltInCommandDef {
        id: "open-downloads",
        title: "Show Downloads",
        subtitle: "View recent and active downloads (Ctrl+J)",
        keywords: &["downloads", "files"],
    },
    BuiltInCommandDef {
        id: "open-history",
        title: "Show History",
        subtitle: "Search browsing history (Ctrl+H)",
        keywords: &["history", "recent"],
    },
    BuiltInCommandDef {
        id: "open-bookmarks",
        title: "Show Bookmarks",
        subtitle: "Manage saved bookmarks",
        keywords: &["bookmarks", "favorites"],
    },
    BuiltInCommandDef {
        id: "open-settings",
        title: "Open Settings",
        subtitle: "Preferences, theme, profiles & shortcuts (Ctrl+,)",
        keywords: &["settings", "preferences", "theme"],
    },
    BuiltInCommandDef {
        id: "toggle-devtools",
        title: "Toggle Developer Tools",
        subtitle: "Inspect page DOM and console (F12)",
        keywords: &["devtools", "inspect", "console"],
    },
    BuiltInCommandDef {
        id: "clear-today",
        title: "Clear Today Tabs",
        subtitle: "Close all unpinned Today tabs in this space",
        keywords: &["clear", "archive", "today"],
    },
];

pub fn rank_command_results(
    query: &str,
    search_engine: SearchEngineId,
    tabs: &[Tab],
    bookmarks: &[BookmarkEntry],
    history: &[HistoryEntry],
    suggestions: &[String],
) -> Vec<CommandPaletteItem> {
    let q = query.trim().to_ascii_lowercase();
    let mut results = Vec::new();
    let mut seen_urls = HashSet::new();

    if !q.is_empty() && !q.starts_with('>') {
        let resolved = resolve_navigation_input(query, search_engine);
        let engine = get_search_engine(search_engine);
        let is_url = resolved.kind == NavigationKind::Url;
        results.push(CommandPaletteItem {
            id: "primary-action".to_string(),
            kind: if is_url {
                CommandItemKind::Navigate
            } else {
                CommandItemKind::Search
            },
            title: if is_url {
                format!("Go to {}", resolved.display_label)
            } else {
                query.trim().to_string()
            },
            subtitle: if is_url {
                resolved.url.clone()
            } else {
                format!("Search with {}", engine.name)
            },
            url: Some(resolved.url),
            tab_id: None,
            command_id: None,
            score: 1000,
        });
    }

    for tab in tabs {
        let tl = tab.title.to_ascii_lowercase();
        let ul = tab.url.to_ascii_lowercase();
        if q.is_empty() || tl.contains(&q) || ul.contains(&q) {
            let score = if q.is_empty() {
                500
            } else if tl.starts_with(&q) {
                880
            } else {
                780
            };
            results.push(CommandPaletteItem {
                id: format!("tab:{}", tab.id),
                kind: CommandItemKind::OpenTab,
                title: if tab.title.is_empty() {
                    tab.url.clone()
                } else {
                    tab.title.clone()
                },
                subtitle: format!("Switch to Tab · {}", tab.url),
                url: Some(tab.url.clone()),
                tab_id: Some(tab.id.clone()),
                command_id: None,
                score,
            });
            seen_urls.insert(tab.url.clone());
        }
    }

    for bm in bookmarks {
        if seen_urls.contains(&bm.url) {
            continue;
        }
        let tl = bm.title.to_ascii_lowercase();
        let ul = bm.url.to_ascii_lowercase();
        if q.is_empty() || tl.contains(&q) || ul.contains(&q) {
            let score = if q.is_empty() {
                420
            } else if tl.starts_with(&q) {
                820
            } else {
                720
            };
            results.push(CommandPaletteItem {
                id: format!("bm:{}", bm.id),
                kind: CommandItemKind::Bookmark,
                title: bm.title.clone(),
                subtitle: format!("Bookmark · {}", bm.url),
                url: Some(bm.url.clone()),
                tab_id: None,
                command_id: None,
                score,
            });
            seen_urls.insert(bm.url.clone());
        }
    }

    for entry in history {
        if seen_urls.contains(&entry.url) {
            continue;
        }
        let tl = entry.title.to_ascii_lowercase();
        let ul = entry.url.to_ascii_lowercase();
        if q.is_empty() || tl.contains(&q) || ul.contains(&q) {
            let base = if q.is_empty() {
                320
            } else if tl.starts_with(&q) {
                740
            } else {
                640
            };
            results.push(CommandPaletteItem {
                id: format!("hist:{}", entry.id),
                kind: CommandItemKind::History,
                title: if entry.title.is_empty() {
                    entry.url.clone()
                } else {
                    entry.title.clone()
                },
                subtitle: entry.url.clone(),
                url: Some(entry.url.clone()),
                tab_id: None,
                command_id: None,
                score: base + entry.visit_count.min(40) as i32,
            });
            seen_urls.insert(entry.url.clone());
        }
    }

    if !q.is_empty() && !q.starts_with('>') {
        let engine = get_search_engine(search_engine);
        for sug in suggestions {
            if sug.eq_ignore_ascii_case(&q) {
                continue;
            }
            let resolved = resolve_navigation_input(sug, search_engine);
            results.push(CommandPaletteItem {
                id: format!("sug:{sug}"),
                kind: CommandItemKind::Suggestion,
                title: sug.clone(),
                subtitle: format!("Search {}", engine.name),
                url: Some(resolved.url),
                tab_id: None,
                command_id: None,
                score: 580,
            });
        }
    }

    let clean_q = q.strip_prefix('>').map(str::trim).unwrap_or(&q);
    for cmd in BUILTIN_COMMANDS {
        let match_title = cmd.title.to_ascii_lowercase().contains(clean_q);
        let match_kw = cmd.keywords.iter().any(|kw| kw.contains(clean_q));
        if clean_q.is_empty() || match_title || match_kw {
            results.push(CommandPaletteItem {
                id: format!("cmd:{}", cmd.id),
                kind: CommandItemKind::Command,
                title: cmd.title.to_string(),
                subtitle: cmd.subtitle.to_string(),
                url: None,
                tab_id: None,
                command_id: Some(cmd.id.to_string()),
                score: if q.starts_with('>') {
                    950
                } else if match_title {
                    610
                } else {
                    520
                },
            });
        }
    }

    results.sort_by(|a, b| b.score.cmp(&a.score));
    results.truncate(14);
    results
}
