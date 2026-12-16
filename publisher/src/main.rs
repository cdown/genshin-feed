mod publish;
mod wiki;

use std::env;
use std::io::{self, Write};

use anyhow::{Context, Result};
use lambda_runtime::{LambdaEvent, service_fn};
use serde::de::IgnoredAny;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let wiki = wiki::Wiki::new()?;
    if env::var_os("AWS_LAMBDA_RUNTIME_API").is_none() {
        let feed = wiki.get_feed().await?;
        io::stdout().lock().write_all(&feed.body)?;
        return Ok(());
    }

    let bucket = env::var("FEED_BUCKET").context("reading FEED_BUCKET")?;
    let publisher = publish::Publisher::new(bucket).await;
    lambda_runtime::run(service_fn(|_: LambdaEvent<IgnoredAny>| {
        publisher.refresh(&wiki)
    }))
    .await
    .map_err(anyhow::Error::from_boxed)
}
