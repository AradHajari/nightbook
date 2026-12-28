//! Whether the search model gives the same vectors with one thread as with four: `cargo run --release --example threads -- FOLDER INDEX.db…`.
//! Reads 100 groups of 32 passages, spread over each index, both ways, and counts the vectors that differ.

use nightbook::model::Models;
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().expect("a folder");
    let (mut one, mut four) =
        (Models::new(Path::new(&folder).join("models")), Models::new(Path::new(&folder).join("models")));
    (one.threads, four.threads) = (1, 4);
    for index in arguments {
        let db = rusqlite::Connection::open_with_flags(&index, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let count: i64 = db.query_row("SELECT max(n) FROM passage", [], |row| row.get(0))?;
        let mut query = db.prepare("SELECT CAST(substr(CAST(i.text AS BLOB), p.start+1, p.end-p.start) AS TEXT) FROM passage p JOIN item i ON i.n=p.item WHERE p.n%?=0")?;
        let mut texts =
            query.query_map([(count / 3200).max(1)], |row| row.get(0))?.collect::<Result<Vec<String>, _>>()?;
        texts.sort_by_key(|text| text.len());
        let mut differ = 0;
        for group in texts.chunks(32) {
            differ +=
                one.embed(group.to_vec())?.iter().zip(four.embed(group.to_vec())?).filter(|(a, b)| *a != b).count();
        }
        println!("{index}: {} passages, {differ} vectors differ", texts.len());
    }
    Ok(())
}
