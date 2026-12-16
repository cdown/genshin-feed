use std::borrow::Cow;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::{Client, Url};
use scraper::{ElementRef, Selector};
use serde::{Deserialize, de::DeserializeOwned};

pub(crate) const WIKI_URL: &str = "https://genshin-impact.fandom.com";

#[derive(Deserialize)]
#[serde(untagged)]
enum Reply<T> {
    Success { parse: T },
    Failure { error: WikiError },
}

#[derive(Deserialize)]
struct WikiError {
    code: String,
}

#[derive(Deserialize)]
struct Contents {
    tocdata: TableOfContents,
}

#[derive(Deserialize)]
struct TableOfContents {
    sections: Vec<Section>,
}

#[derive(Deserialize)]
struct Section {
    anchor: String,
    index: String,
}

#[derive(Deserialize)]
struct RenderedSection {
    text: String,
}

pub struct Wiki {
    client: Client,
    base: Url,
}

impl Wiki {
    pub fn new() -> Result<Self> {
        Ok(Self {
            client: Client::builder()
                .user_agent("ChrisDownGenshinFeed/1.0 (+https://chrisdown.name/)")
                .timeout(Duration::from_secs(8))
                .build()
                .context("building the wiki HTTP client")?,
            base: Url::parse(WIKI_URL).expect("BUG: invalid wiki URL"),
        })
    }

    async fn fetch<T: DeserializeOwned>(
        &self,
        page: &str,
        section: Option<&str>,
        prop: &str,
    ) -> Result<T> {
        let mut url = self.base.clone();
        url.set_path("/api.php");
        {
            let mut query = url.query_pairs_mut();
            query.append_pair("action", "parse");
            query.append_pair("page", page);
            if let Some(section) = section {
                query.append_pair("section", section);
            }
            query.append_pair("prop", prop);
            query.append_pair("format", "json");
            query.append_pair("formatversion", "2");
        }

        let res = self
            .client
            .get(url)
            .send()
            .await
            .with_context(|| format!("fetching {page} {prop}"))?
            .error_for_status()
            .with_context(|| format!("fetching {page} {prop}"))?;
        match res
            .json()
            .await
            .context("decoding the MediaWiki response")?
        {
            Reply::Success { parse } => Ok(parse),
            Reply::Failure { error } => bail!("MediaWiki API error: {}", error.code),
        }
    }

    pub(crate) fn base(&self) -> &Url {
        &self.base
    }

    pub(crate) async fn section(&self, page: &str, anchor: &str) -> Result<String> {
        let contents: Contents = self.fetch(page, None, "tocdata|revid").await?;
        let section = contents
            .tocdata
            .sections
            .into_iter()
            .find(|section| section.anchor == anchor)
            .with_context(|| format!("missing section {anchor} on {page}"))?;
        self.rendered(page, &section.index).await
    }

    pub(crate) async fn rendered(&self, page: &str, section: &str) -> Result<String> {
        let rendered: RenderedSection = self.fetch(page, Some(section), "text|revid").await?;
        Ok(rendered.text)
    }
}

pub(crate) fn selector(value: &str) -> Selector {
    Selector::parse(value).expect("BUG: invalid table selector")
}

pub(crate) fn text(element: ElementRef<'_>) -> String {
    element
        .text()
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn spreadsheet_text(value: &str) -> Cow<'_, [u8]> {
    if value.starts_with(['=', '+', '-', '@', '\r', '\n', '\t']) {
        Cow::Owned(format!("'{value}").into_bytes())
    } else {
        Cow::Borrowed(value.as_bytes())
    }
}
