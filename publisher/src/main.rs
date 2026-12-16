mod publish;

use std::env;
use std::io::{self, Write};

use anyhow::{Context, Result};
use clap::{Parser, ValueEnum};
use genshin_feeds::{Feed, Wiki};
use lambda_runtime::{LambdaEvent, service_fn};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize, ValueEnum)]
#[serde(rename_all = "kebab-case")]
enum FeedKind {
    #[default]
    Characters,
    Artifacts,
}

impl FeedKind {
    async fn generate(self, wiki: &Wiki) -> Result<Feed> {
        match self {
            Self::Characters => wiki.characters().await,
            Self::Artifacts => wiki.artifacts().await,
        }
    }
}

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Config {
    #[arg(value_enum, default_value = "characters", help = "Feed to write")]
    feed: FeedKind,
}

#[derive(Deserialize)]
struct RefreshEvent {
    #[serde(default)]
    feed: FeedKind,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let wiki = Wiki::new()?;
    if env::var_os("AWS_LAMBDA_RUNTIME_API").is_none() {
        let feed = Config::parse().feed.generate(&wiki).await?;
        io::stdout().lock().write_all(&feed.body)?;
        return Ok(());
    }

    let bucket = env::var("FEED_BUCKET").context("reading FEED_BUCKET")?;
    let publisher = publish::Publisher::new(bucket).await;
    lambda_runtime::run(service_fn(|event: LambdaEvent<RefreshEvent>| {
        publisher.refresh(&wiki, event.payload.feed)
    }))
    .await
    .map_err(anyhow::Error::from_boxed)
}
