//! Loading a message's remote pictures once the user allows it.
//!
//! The backend fetches each picture (`public.image`: public hosts only, https,
//! size and type checked) and renders it back in as data (`reader.render`).
//! noirMail itself never requests a remote address.

use serde_json::{Map, Value, json};

use crate::backend::Backend;

/// The most pictures one message may load.
const MAX_IMAGES: usize = 256;

/// What a render asks for: remote pictures allowed, with the ones fetched so
/// far as data.
pub fn render_params(account: &str, id: &str, reader_key: &str, data: &Map<String, Value>) -> Value {
    json!({"accountId": account, "id": id, "readerKey": reader_key,
           "now": chrono::Utc::now().timestamp_millis(),
           "options": {"allowRemoteImages": true, "remoteImageData": data,
                       "withReader": true, "maxImages": MAX_IMAGES, "keepColors": true}})
}

/// The distinct remote sources a render names, in order, at most
/// [`MAX_IMAGES`]. Anything but a string is ignored.
pub fn sources(rendered: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for source in rendered["nativeRender"]["remoteImageSources"].as_array().into_iter().flatten() {
        if let Some(url) = source.as_str()
            && !out.iter().any(|s| s == url)
            && out.len() < MAX_IMAGES
        {
            out.push(url.to_owned());
        }
    }
    out
}

/// After how many pictures to paint again: the first few soon, the rest in
/// growing batches, and always after the last.
pub fn paints_after(index: usize, total: usize) -> bool {
    index + 1 == total || matches!(index, 3 | 11 | 27 | 59 | 123)
}

/// Fetches the message's pictures and hands each new render to `deliver`
/// (`Some`), or just asks whether to go on (`None`); `deliver` returns false
/// once the message is no longer shown. Returns how many pictures failed, or
/// `None` when the first render was refused.
pub async fn load(
    backend: &Backend,
    account: &str,
    id: &str,
    reader_key: &str,
    mut deliver: impl FnMut(Option<&Value>) -> bool,
) -> Option<usize> {
    let first = backend
        .request("reader.render", render_params(account, id, reader_key, &Map::new()))
        .await
        .ok()?;
    let sources = sources(&first);
    let total = sources.len();
    let mut data = Map::new();
    let mut failed = 0;
    for (i, url) in sources.into_iter().enumerate() {
        if !deliver(None) {
            return Some(failed);
        }
        match backend.request("public.image", json!({"url": url})).await {
            Ok(result) => match result["data"].as_str() {
                Some(bytes) if bytes.starts_with("data:image/") => {
                    data.insert(url, json!(bytes));
                }
                _ => failed += 1,
            },
            Err(error) => {
                log::warn!("remote image not loaded: {error}");
                failed += 1;
            }
        }
        if !data.is_empty()
            && paints_after(i, total)
            && let Ok(rendered) = backend
                .request("reader.render", render_params(account, id, reader_key, &data))
                .await
            && !deliver(Some(&rendered))
        {
            return Some(failed);
        }
    }
    if data.is_empty() {
        deliver(Some(&first));
    }
    Some(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_are_distinct_bounded_and_strings_only() {
        let many: Vec<Value> = (0..300).map(|i| json!(format!("https://example.org/{i}.png"))).collect();
        let mut list = vec![json!("https://example.org/a.png"), json!(7), json!("https://example.org/a.png")];
        list.extend(many);
        let rendered = json!({"nativeRender": {"remoteImageSources": list}});
        let found = sources(&rendered);
        assert_eq!(found[0], "https://example.org/a.png");
        assert_eq!(found.iter().filter(|s| *s == "https://example.org/a.png").count(), 1);
        assert_eq!(found.len(), MAX_IMAGES, "a message cannot ask for more than the cap");
        assert!(sources(&json!({})).is_empty());
    }

    #[test]
    fn renders_ask_for_remote_pictures_only_as_data() {
        let mut data = Map::new();
        data.insert("https://example.org/a.png".into(), json!("data:image/png;base64,AA"));
        let params = render_params("acc", "id", "key", &data);
        assert_eq!(params["options"]["allowRemoteImages"], true);
        assert_eq!(params["options"]["remoteImageData"]["https://example.org/a.png"], "data:image/png;base64,AA");
        assert_eq!(params["readerKey"], "key");
    }

    #[test]
    fn the_last_picture_always_paints() {
        assert!(paints_after(0, 1));
        assert!(!paints_after(0, 10));
        assert!(paints_after(3, 10));
        assert!(paints_after(9, 10));
    }
}
