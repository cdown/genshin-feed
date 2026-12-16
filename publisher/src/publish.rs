use anyhow::{Context, Result};
use aws_config::BehaviorVersion;
use aws_sdk_s3::Client;
use aws_sdk_s3::operation::head_object::{HeadObjectError, HeadObjectOutput};
use serde::Serialize;
use sha2::{Digest, Sha256};
use time::{OffsetDateTime, macros::format_description};

use genshin_feeds::Wiki;

use crate::FeedKind;

const SHA256: &str = "sha256";
const CHANGE_SEEN: &str = "last-change-seen-utc";
const CACHE_CONTROL: &str = "public, max-age=60";
const CSV_TYPE: &str = "text/csv; charset=utf-8";

impl FeedKind {
    fn keys(self) -> (&'static str, &'static str) {
        match self {
            Self::Characters => ("genshin/event-five-stars.csv", "genshin/status.csv"),
            Self::Artifacts => ("genshin/artifacts.csv", "genshin/artifacts-status.csv"),
        }
    }
}

#[derive(Serialize)]
#[serde(untagged)]
enum Count {
    Characters { characters: usize },
    Artifacts { rows: usize },
}

pub(crate) struct Publisher {
    s3: Client,
    bucket: String,
}

#[derive(Serialize)]
pub(crate) struct Refresh {
    updated: bool,
    #[serde(flatten)]
    count: Count,
    checked_at_utc: String,
    last_change_seen_utc: String,
}

impl Publisher {
    pub(crate) async fn new(bucket: String) -> Self {
        let cfg = aws_config::load_defaults(BehaviorVersion::latest()).await;
        Self {
            s3: Client::new(&cfg),
            bucket,
        }
    }

    async fn get_previous_feed(&self, key: &str) -> Result<Option<HeadObjectOutput>> {
        match self
            .s3
            .head_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
        {
            Ok(head) => Ok(Some(head)),
            Err(err)
                if err
                    .as_service_error()
                    .is_some_and(HeadObjectError::is_not_found) =>
            {
                Ok(None)
            }
            Err(err) => Err(err).context("reading the current feed's metadata"),
        }
    }

    async fn publish_feed(
        &self,
        key: &str,
        body: Vec<u8>,
        checked_at: &str,
    ) -> Result<(bool, String)> {
        let digest = format!("{:x}", Sha256::digest(&body));
        let previous = self.get_previous_feed(key).await?;
        if let Some(changed_at) = previous
            .as_ref()
            .and_then(|head| last_change(head, &digest))
        {
            return Ok((false, changed_at.to_owned()));
        }

        let put = self
            .s3
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .body(body.into())
            .content_type(CSV_TYPE)
            .cache_control(CACHE_CONTROL)
            .metadata(SHA256, digest)
            .metadata(CHANGE_SEEN, checked_at);
        let put = if let Some(head) = previous {
            put.if_match(head.e_tag().context("S3 did not return the feed ETag")?)
        } else {
            put.if_none_match("*")
        };
        put.send()
            .await
            .with_context(|| format!("publishing {key}"))?;
        Ok((true, checked_at.to_owned()))
    }

    async fn publish_status(&self, key: &str, refresh: &Refresh) -> Result<()> {
        self.s3
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .body(status_csv(refresh)?.into())
            .content_type(CSV_TYPE)
            .cache_control(CACHE_CONTROL)
            .send()
            .await
            .with_context(|| format!("publishing {key}"))?;
        Ok(())
    }

    pub(crate) async fn refresh(&self, wiki: &Wiki, kind: FeedKind) -> Result<Refresh> {
        let (feed_key, status_key) = kind.keys();
        let feed = kind.generate(wiki).await?;
        let checked_at_utc = OffsetDateTime::now_utc().format(format_description!(
            "[year]-[month]-[day]T[hour]:[minute]:[second]Z"
        ))?;
        let (updated, last_change_seen_utc) = self
            .publish_feed(feed_key, feed.body, &checked_at_utc)
            .await?;
        let refresh = Refresh {
            updated,
            count: match kind {
                FeedKind::Characters => Count::Characters {
                    characters: feed.nr_rows,
                },
                FeedKind::Artifacts => Count::Artifacts { rows: feed.nr_rows },
            },
            checked_at_utc,
            last_change_seen_utc,
        };
        self.publish_status(status_key, &refresh).await?;
        let action = if updated { "updated" } else { "unchanged" };
        println!("{feed_key} {action}, {} rows", feed.nr_rows);
        Ok(refresh)
    }
}

fn last_change<'a>(head: &'a HeadObjectOutput, digest: &str) -> Option<&'a str> {
    let metadata = head.metadata()?;
    if metadata.get(SHA256)?.as_str() == digest {
        return metadata.get(CHANGE_SEEN).map(String::as_str);
    }
    None
}

fn status_csv(refresh: &Refresh) -> Result<Vec<u8>> {
    let mut csv = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    csv.write_record(["Last Successful Check (UTC)", "Last Change Seen (UTC)"])?;
    csv.write_record([&refresh.checked_at_utc, &refresh.last_change_seen_utc])?;
    Ok(csv.into_inner()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_change_for_an_unchanged_feed() -> Result<()> {
        let seen = "2026-12-16T08:00:00Z";
        let checked = "2026-12-16T08:15:00Z";
        let head = HeadObjectOutput::builder()
            .metadata(SHA256, "existing-hash")
            .metadata(CHANGE_SEEN, seen)
            .build();
        assert_eq!(last_change(&head, "existing-hash"), Some(seen));
        assert_eq!(last_change(&head, "new-hash"), None);

        let data = status_csv(&Refresh {
            updated: false,
            count: Count::Characters { characters: 63 },
            checked_at_utc: checked.to_owned(),
            last_change_seen_utc: seen.to_owned(),
        })?;
        let mut reader = csv::Reader::from_reader(data.as_slice());
        assert!(
            reader
                .headers()?
                .iter()
                .eq(["Last Successful Check (UTC)", "Last Change Seen (UTC)"])
        );
        assert!(
            reader
                .records()
                .next()
                .context("missing status")??
                .iter()
                .eq([checked, seen])
        );
        Ok(())
    }
}
