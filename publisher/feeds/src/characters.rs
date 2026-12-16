use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail, ensure};
use reqwest::Url;
use scraper::{ElementRef, Html, Selector};
use time::{Date, macros::format_description};

use crate::{
    Feed,
    wiki::{Wiki, selector, spreadsheet_text, text},
};

const PAGE: &str = "Character/List";
const SECTION: &str = "Event_Exclusive_Characters";
const WIKI_HEADERS: [&str; 9] = [
    "Icon",
    "Name",
    "Quality",
    "Element",
    "Weapon",
    "Region",
    "Model Type",
    "Release Date",
    "Version",
];
const CSV_HEADERS: [&str; 10] = [
    "Icon URL",
    "Name",
    "Quality",
    "Element",
    "Weapon",
    "Region",
    "Model Type",
    "Release Date",
    "Version",
    "Character URL",
];

static TABLE_SELECTOR: LazyLock<Selector> = LazyLock::new(|| selector("table"));
static SECTION_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| selector("#Event_Exclusive_Characters"));
static ROW_SELECTOR: LazyLock<Selector> = LazyLock::new(|| selector("tr"));
static IMG_SELECTOR: LazyLock<Selector> = LazyLock::new(|| selector("img"));
static LINK_SELECTOR: LazyLock<Selector> = LazyLock::new(|| selector("a[href]"));

impl Wiki {
    pub async fn characters(&self) -> Result<Feed> {
        let html = self.section(PAGE, SECTION).await?;
        parse_feed(self.base(), &html)
    }
}

fn release_date(cell: ElementRef<'_>) -> Result<String> {
    let Some(value) = cell
        .attr("data-release")
        .and_then(|value| value.split_ascii_whitespace().next())
    else {
        ensure!(
            text(cell).is_empty(),
            "missing a machine-readable release date"
        );
        return Ok(String::new());
    };
    Date::parse(value, format_description!("[year]-[month]-[day]"))
        .with_context(|| format!("invalid release date {value:?}"))?;
    Ok(value.to_owned())
}

fn icon_url(base: &Url, cell: ElementRef<'_>) -> Result<String> {
    let Some(image) = cell.select(&IMG_SELECTOR).next() else {
        return Ok(String::new());
    };
    let source = image
        .attr("data-src")
        .or_else(|| image.attr("src"))
        .filter(|value| !value.is_empty())
        .context("missing character icon URL")?;
    let url = base.join(source).context("invalid character icon URL")?;
    ensure!(
        url.scheme() == "https",
        "expected an HTTPS character icon URL"
    );
    Ok(url.into())
}

fn version_label(version: String) -> String {
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if version.contains('.') && version.split('.').all(is_number) {
        return format!("v{version}");
    }
    version
}

fn parse_character(base: &Url, cells: &[ElementRef<'_>; 9]) -> Result<[String; 10]> {
    let [icon, name, _, element, weapon, region, model, date, version] = *cells;
    let link = name
        .select(&LINK_SELECTOR)
        .next()
        .and_then(|link| link.attr("href"))
        .context("missing character link")?;
    let url = base.join(link).context("invalid character link")?;
    ensure!(
        url.origin() == base.origin() && url.path().starts_with("/wiki/"),
        "unexpected character link {url}"
    );
    let name = text(name);
    ensure!(!name.is_empty(), "missing character name");
    Ok([
        icon_url(base, icon)?,
        name,
        "5".to_owned(),
        text(element),
        text(weapon),
        text(region),
        text(model),
        release_date(date)?,
        version_label(text(version)),
        url.into(),
    ])
}

fn table_and_count(document: &Html) -> Result<(ElementRef<'_>, usize)> {
    let mut tables = document.select(&TABLE_SELECTOR);
    let table = tables.next().context("missing the event-exclusive table")?;
    ensure!(
        document.select(&SECTION_SELECTOR).next().is_some() && tables.next().is_none(),
        "expected one event-exclusive table in the requested section"
    );
    let intro = table
        .prev_siblings()
        .filter_map(ElementRef::wrap)
        .find(|element| element.value().name() == "p")
        .context("missing the event-exclusive table description")?;
    let count = text(intro);
    let (count, _) = count
        .strip_prefix("There are ")
        .and_then(|value| value.split_once(" characters"))
        .context("missing the wiki's event-exclusive character count")?;
    Ok((
        table,
        count.parse().context("invalid wiki character count")?,
    ))
}

fn parse_feed(base: &Url, html: &str) -> Result<Feed> {
    let document = Html::parse_fragment(html);
    let (table, declared_count) = table_and_count(&document)?;
    let mut rows = table.select(&ROW_SELECTOR);
    let header = rows.next().context("missing table headers")?;
    ensure!(
        header.child_elements().map(text).eq(WIKI_HEADERS),
        "unexpected event-exclusive table columns"
    );

    let mut csv = crate::csv_writer();
    csv.write_record(CSV_HEADERS)?;
    let mut names = HashSet::new();
    let mut nr_rows = 0;
    for row in rows {
        nr_rows += 1;
        let cells = row.child_elements().collect::<Vec<_>>();
        let cells: [_; 9] = cells.try_into().map_err(|cells: Vec<_>| {
            anyhow::anyhow!(
                "unexpected number of cells in wiki row {nr_rows}: {}",
                cells.len()
            )
        })?;
        let quality = cells[2]
            .select(&IMG_SELECTOR)
            .next()
            .and_then(|image| image.attr("alt"))
            .map_or_else(|| Cow::Owned(text(cells[2])), Cow::Borrowed);
        match quality.as_ref() {
            "4 Stars" => continue,
            "5 Stars" => (),
            value => bail!("unexpected character quality {value:?} in wiki row {nr_rows}"),
        }

        let record = parse_character(base, &cells)
            .with_context(|| format!("reading character in wiki row {nr_rows}"))?;
        csv.write_record(record.iter().map(|value| spreadsheet_text(value)))?;
        let [_, name, ..] = record;
        ensure!(
            names.insert(name),
            "duplicate five-star character in wiki row {nr_rows}"
        );
    }
    ensure!(
        nr_rows == declared_count,
        "wiki declares {declared_count} characters, found {nr_rows}"
    );
    ensure!(
        !names.is_empty(),
        "the event-exclusive list contains no five-star characters"
    );
    Ok(Feed {
        body: csv.into_inner()?,
        nr_rows: names.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wiki::WIKI_URL;

    const FIVE_STAR: &str = r#"<tr>
        <td><img src="data:image/gif;base64,placeholder" data-src="https://example.com/icon.png"></td>
        <td><a href="/wiki/Yumemizuki_Mizuki">Yumemizuki Mizuki, 夢見月</a></td>
        <td><img alt="5 Stars"></td><td>Anemo</td><td>Catalyst</td><td>Inazuma</td><td></td>
        <td data-release="2025-02-12 11:00:00 GMT+8">February 12, 2025</td><td>5.0</td>
        </tr>"#;
    const FOUR_STAR: &str = r#"<tr>
        <td></td><td>Four-star character</td><td><img alt="4 Stars"></td>
        <td></td><td></td><td></td><td></td><td></td><td></td></tr>"#;

    fn table(count: usize, rows: &str) -> String {
        let headers = WIKI_HEADERS.map(|name| format!("<th>{name}</th>")).join("");
        format!(
            "<h3 id=\"{SECTION}\">Event Exclusive Characters</h3>
            <p>There are <b>{count}</b> characters that can only be obtained in Character Event Wishes.</p>
            <table><tr>{headers}</tr>{rows}</table>"
        )
    }

    #[test]
    fn formats_the_five_star_rows() -> Result<()> {
        let base = Url::parse(WIKI_URL)?;
        let feed = parse_feed(&base, &table(2, &format!("{FIVE_STAR}{FOUR_STAR}")))?;
        assert_eq!(feed.nr_rows, 1);
        let mut reader = csv::Reader::from_reader(feed.body.as_slice());
        assert!(reader.headers()?.iter().eq(CSV_HEADERS));
        let mut rows = reader.records();
        let row = rows.next().context("missing character")??;
        assert!(row.iter().eq([
            "https://example.com/icon.png",
            "Yumemizuki Mizuki, 夢見月",
            "5",
            "Anemo",
            "Catalyst",
            "Inazuma",
            "",
            "2025-02-12",
            "v5.0",
            "https://genshin-impact.fandom.com/wiki/Yumemizuki_Mizuki",
        ]));
        assert!(rows.next().is_none());
        Ok(())
    }

    #[test]
    fn rejects_incomplete_duplicate_and_empty_feeds() -> Result<()> {
        let base = Url::parse(WIKI_URL)?;
        assert!(parse_feed(&base, &table(2, FIVE_STAR)).is_err());
        assert!(parse_feed(&base, &table(2, &FIVE_STAR.repeat(2))).is_err());
        assert!(parse_feed(&base, &table(1, FOUR_STAR)).is_err());
        assert!(parse_feed(&base, "<p>Upstream error</p>").is_err());
        Ok(())
    }

    #[test]
    fn protects_spreadsheet_text_and_keeps_named_versions() {
        assert_eq!(spreadsheet_text("=1+1").as_ref(), b"'=1+1");
        assert_eq!(spreadsheet_text("Anemo").as_ref(), b"Anemo");
        assert_eq!(version_label("Luna VIII".to_owned()), "Luna VIII");
    }
}
