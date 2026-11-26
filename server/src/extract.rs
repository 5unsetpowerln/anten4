use anyhow::{Context, bail};
use dom_smoothie::Readability;
use reqwest::header::CONTENT_TYPE;
use url::Url;

pub struct Extracted {
    pub title: String,
    pub markdown: String,
}

/// Drops the fragment and `utm_*` tracking parameters so the same article
/// reached from different feeds is stored once.
pub fn normalize_url(raw: &str) -> anyhow::Result<String> {
    let mut url = Url::parse(raw.trim()).with_context(|| format!("invalid URL: {raw}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        bail!("unsupported URL scheme: {}", url.scheme());
    }
    url.set_fragment(None);
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(key, _)| !key.starts_with("utm_"))
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    if kept.is_empty() {
        url.set_query(None);
    } else {
        url.query_pairs_mut().clear().extend_pairs(kept);
    }
    Ok(url.into())
}

pub async fn fetch_and_extract(http: &reqwest::Client, url: &str) -> anyhow::Result<Extracted> {
    let response = http.get(url).send().await?.error_for_status()?;
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    if !content_type.contains("html") {
        bail!("not an HTML page (content-type: {content_type:?})");
    }
    let final_url = response.url().to_string();
    let html = response.text().await?;
    extract_html(&html, &final_url)
}

pub fn extract_html(html: &str, url: &str) -> anyhow::Result<Extracted> {
    let article = Readability::new(html, Some(url), None)?.parse()?;
    let markdown = htmd::convert(article.content.as_ref())?;
    if markdown.trim().is_empty() {
        bail!("no article content found");
    }
    Ok(Extracted { title: article.title.trim().to_owned(), markdown })
}

#[cfg(test)]
mod tests {
    use super::normalize_url;

    #[test]
    fn strips_fragment_and_tracking_parameters() {
        assert_eq!(
            normalize_url("https://example.com/a?utm_source=hn&id=3&utm_medium=x#top").unwrap(),
            "https://example.com/a?id=3"
        );
        assert_eq!(normalize_url("https://example.com/a?utm_source=hn").unwrap(), "https://example.com/a");
    }

    #[test]
    fn keeps_meaningful_query() {
        assert_eq!(
            normalize_url("https://news.ycombinator.com/item?id=42").unwrap(),
            "https://news.ycombinator.com/item?id=42"
        );
    }

    #[test]
    fn rejects_non_http() {
        assert!(normalize_url("ftp://example.com/a").is_err());
        assert!(normalize_url("not a url").is_err());
    }
}
