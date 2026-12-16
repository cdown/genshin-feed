use std::collections::HashSet;
use std::sync::LazyLock;

use anyhow::{Context, Result, ensure};
use reqwest::Url;
use scraper::{ElementRef, Html, Selector};

use crate::{
    Feed,
    wiki::{Wiki, selector, spreadsheet_text, text},
};

const CHARACTER_HEADERS: [&str; 9] = [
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
const SET_HEADERS: [&str; 4] = ["Name", "Quality", "Pieces", "Bonuses"];
const SLOTS: [&str; 5] = [
    "Flower of Life",
    "Plume of Death",
    "Sands of Eon",
    "Goblet of Eonothem",
    "Circlet of Logos",
];

static TABLE_SELECTOR: LazyLock<Selector> = LazyLock::new(|| selector("table"));
static ROW_SELECTOR: LazyLock<Selector> = LazyLock::new(|| selector("tr"));
static IMAGE_SELECTOR: LazyLock<Selector> = LazyLock::new(|| selector("img"));

struct Icon {
    name: String,
    url: String,
}

impl Wiki {
    pub async fn artifacts(&self) -> Result<Feed> {
        let (characters, sets, slots) = tokio::try_join!(
            self.section("Character/List", "Playable_Characters"),
            self.section("Artifact/Sets", "List_of_Artifact_Sets"),
            self.rendered("Artifact", "0"),
        )?;
        let mut csv = crate::csv_writer();
        csv.write_record(["Key", "Name", "Image URL"])?;
        let nr_rows = write_icons(&mut csv, "character", character_icons(&characters)?)?
            + write_icons(&mut csv, "set", set_icons(&sets)?)?
            + write_icons(&mut csv, "slot", slot_icons(&slots)?)?;

        Ok(Feed {
            body: csv.into_inner()?,
            nr_rows,
        })
    }
}

fn table<'a>(doc: &'a Html, anchor: &str, headers: &[&str]) -> Result<ElementRef<'a>> {
    ensure!(
        doc.root_element()
            .descendants()
            .filter_map(ElementRef::wrap)
            .any(|element| element.attr("id") == Some(anchor)),
        "missing wiki section {anchor}"
    );
    let mut tables = doc.select(&TABLE_SELECTOR);
    let table = tables
        .next()
        .with_context(|| format!("missing table in {anchor}"))?;
    ensure!(tables.next().is_none(), "multiple tables in {anchor}");
    let header = table
        .select(&ROW_SELECTOR)
        .next()
        .context("missing table headers")?;
    ensure!(
        header
            .child_elements()
            .map(text)
            .eq(headers.iter().copied()),
        "unexpected table columns in {anchor}"
    );
    Ok(table)
}

fn image_url(image: ElementRef<'_>) -> Result<String> {
    let source = image
        .attr("data-src")
        .or_else(|| image.attr("src"))
        .context("missing image URL")?;
    let url = Url::parse(source).with_context(|| format!("invalid image URL {source:?}"))?;
    ensure!(url.scheme() == "https", "expected an HTTPS image URL");
    Ok(url.into())
}

fn character_icons(html: &str) -> Result<Vec<Icon>> {
    let doc = Html::parse_fragment(html);
    let table = table(&doc, "Playable_Characters", &CHARACTER_HEADERS)?;
    table
        .select(&ROW_SELECTOR)
        .skip(1)
        .map(|row| {
            let cells = row.child_elements().collect::<Vec<_>>();
            let [_, name, _, element, _, _, _, _, _] = cells.as_slice() else {
                anyhow::bail!("unexpected playable character columns");
            };
            let name = text(*name);
            let url = match element.select(&IMAGE_SELECTOR).next() {
                Some(icon) => image_url(icon)?,
                None if text(*element) == "Adaptive" => String::new(),
                None => anyhow::bail!("missing element icon for {name}"),
            };
            Ok(Icon { name, url })
        })
        .collect()
}

fn set_icons(html: &str) -> Result<Vec<Icon>> {
    let doc = Html::parse_fragment(html);
    let table = table(&doc, "List_of_Artifact_Sets", &SET_HEADERS)?;
    let intro = table
        .prev_siblings()
        .filter_map(ElementRef::wrap)
        .find(|element| element.value().name() == "p")
        .context("missing artifact set count")?;
    let count = text(intro);
    let nr_sets: usize = count
        .strip_prefix("There are ")
        .and_then(|value| value.split_once(" Artifact Sets"))
        .context("missing declared artifact set count")?
        .0
        .parse()
        .context("invalid artifact set count")?;

    let icons: Vec<_> = table
        .select(&ROW_SELECTOR)
        .skip(1)
        .map(|row| {
            let cells = row.child_elements().collect::<Vec<_>>();
            let [name, _, pieces, _] = cells.as_slice() else {
                anyhow::bail!("unexpected artifact set columns");
            };
            let name = text(*name);
            let icon = pieces
                .select(&IMAGE_SELECTOR)
                .next()
                .with_context(|| format!("missing icon for {name}"))?;
            Ok(Icon {
                name,
                url: image_url(icon)?,
            })
        })
        .collect::<Result<_>>()?;
    ensure!(
        icons.len() == nr_sets,
        "wiki declares {nr_sets} artifact sets, found {}",
        icons.len()
    );
    Ok(icons)
}

fn slot_icons(html: &str) -> Result<Vec<Icon>> {
    let doc = Html::parse_fragment(html);
    SLOTS
        .iter()
        .map(|name| {
            let icon = doc
                .select(&IMAGE_SELECTOR)
                .find(|img| img.attr("alt") == Some(*name))
                .with_context(|| format!("missing icon for {name}"))?;
            Ok(Icon {
                name: (*name).to_owned(),
                url: image_url(icon)?,
            })
        })
        .collect()
}

fn write_icons(csv: &mut csv::Writer<Vec<u8>>, kind: &str, icons: Vec<Icon>) -> Result<usize> {
    ensure!(!icons.is_empty(), "no {kind} icons found");
    let mut names = HashSet::with_capacity(icons.len());
    for Icon { name, url } in &icons {
        ensure!(
            !name.is_empty() && names.insert(name),
            "empty or duplicate {kind} name {name:?}"
        );
        let key = format!("{kind}:{name}");
        csv.write_record([key.as_str(), name, url].map(spreadsheet_text))?;
    }
    Ok(icons.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_first_artifact_piece_as_the_set_icon() -> Result<()> {
        let html = r#"<h2 id="List_of_Artifact_Sets"></h2>
            <p>There are <b>1</b> Artifact Sets:</p><table>
            <tr><th>Name</th><th>Quality</th><th>Pieces</th><th>Bonuses</th></tr>
            <tr><td>Viridescent Venerer</td><td>4-5</td><td>
            <img data-src="https://example.com/flower.png" src="data:image/gif;base64,placeholder">
            <img src="https://example.com/plume.png"></td><td></td></tr></table>"#;
        let mut csv = crate::csv_writer();
        assert_eq!(write_icons(&mut csv, "set", set_icons(html)?)?, 1);
        assert_eq!(
            csv.into_inner()?,
            b"set:Viridescent Venerer,Viridescent Venerer,https://example.com/flower.png\r\n",
        );
        assert!(set_icons(&html.replace("<b>1</b>", "<b>2</b>")).is_err());
        Ok(())
    }

    #[test]
    fn accepts_adaptive_characters_without_an_element_icon() -> Result<()> {
        let headers = CHARACTER_HEADERS
            .map(|name| format!("<th>{name}</th>"))
            .join("");
        let html = format!(
            "<h2 id=\"Playable_Characters\"></h2><table><tr>{headers}</tr><tr>\
            <td></td><td>Traveler</td><td></td><td>Adaptive</td>\
            <td></td><td></td><td></td><td></td><td></td></tr></table>"
        );
        let icons = character_icons(&html)?;
        assert_eq!(icons.len(), 1);
        assert_eq!(icons[0].name, "Traveler");
        assert!(icons[0].url.is_empty());
        assert!(character_icons(&html.replace("Adaptive", "Anemo")).is_err());
        Ok(())
    }
}
