mod artifacts;
mod characters;
mod wiki;

pub use wiki::Wiki;

pub struct Feed {
    pub body: Vec<u8>,
    pub nr_rows: usize,
}

fn csv_writer() -> csv::Writer<Vec<u8>> {
    csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new())
}
