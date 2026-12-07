use std::sync::{Arc, Mutex};
use std::thread;

use cranium_core::{get_search_engine, url_encode_component, SearchEngineId};

#[derive(Default)]
struct SuggestStore {
    query: String,
    results: Vec<String>,
}

pub struct SuggestClient {
    store: Arc<Mutex<SuggestStore>>,
}

impl Default for SuggestClient {
    fn default() -> Self {
        Self {
            store: Arc::new(Mutex::new(SuggestStore::default())),
        }
    }
}

impl SuggestClient {
    pub fn latest_for(&self, query: &str) -> Vec<String> {
        if let Ok(guard) = self.store.lock() {
            if guard.query == query {
                return guard.results.clone();
            }
        }
        Vec::new()
    }

    pub fn request_suggestions(&self, query: String, engine_id: SearchEngineId) {
        let store = self.store.clone();
        let engine = get_search_engine(engine_id);
        let url = engine
            .suggest_url_template
            .replace("{query}", &url_encode_component(&query));

        thread::spawn(move || {
            let fetched = fetch_opensearch_suggestions(&url).unwrap_or_default();
            if let Ok(mut guard) = store.lock() {
                guard.query = query;
                guard.results = fetched;
            }
        });
    }
}

fn fetch_opensearch_suggestions(url: &str) -> Option<Vec<String>> {
    let mut resp = ureq::get(url).call().ok()?;
    let body = resp.body_mut().read_to_string().ok()?;
    let val: serde_json::Value = serde_json::from_str(&body).ok()?;
    let arr = val.as_array()?.get(1)?.as_array()?;
    Some(
        arr.iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .take(6)
            .collect(),
    )
}
