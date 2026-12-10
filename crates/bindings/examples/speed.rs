//! Measures the core for `web/scripts/check-speed.mjs`.
//!
//! - `speed generate <folder>` writes a vault of 10,000 notes.
//! - `speed measure <folder>` prints how many milliseconds each thing took there, as JSON.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::io;
use std::path::Path;
use std::time::Instant;

use nomoji_turn::Session;
use nomoji_vault::VaultPath;

const NOTES: u32 = 10_000;
const FOLDERS: u32 = 100;
const WORDS: u32 = 4_000;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().collect();
    let args: Vec<_> = args.iter().skip(1).map(String::as_str).collect();
    match args[..] {
        ["generate", folder] => generate(Path::new(folder))?,
        ["measure", folder] => {
            println!("{}", serde_json::to_string_pretty(&measure(Path::new(folder))?)?);
        }
        _ => return Err("usage: speed generate|measure <folder>".into()),
    }
    Ok(())
}

fn measure(folder: &Path) -> Result<BTreeMap<&'static str, f64>, Box<dyn Error>> {
    match fs::remove_dir_all(folder.join(".nomoji")) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    let mut results = BTreeMap::new();

    let start = Instant::now();
    drop(Session::open(folder)?);
    results.insert("open a new vault", ms(start));

    let start = Instant::now();
    let mut session = Session::open(folder)?;
    results.insert("open it again", ms(start));

    let start = Instant::now();
    session.sync()?;
    results.insert("check for outside changes", ms(start));

    let path = VaultPath::new(&note(0))?;
    let mut open = session.open_note(&path)?;
    let mut saves = Vec::new();
    for count in 0..20 {
        open.content.push_str(&format!("Line {count}\n"));
        let start = Instant::now();
        open.hash = session.save_note(&path, &open.content, open.hash)?;
        saves.push(ms(start));
    }
    saves.sort_by(f64::total_cmp);
    results.insert("save a note", saves[saves.len() / 2]);
    Ok(results)
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

/// The path of a generated note.
fn note(number: u32) -> String {
    format!("Folder {:02}/Note {number:04}.md", number % FOLDERS)
}

/// Writes the same vault every time.
fn generate(folder: &Path) -> io::Result<()> {
    for number in 0..FOLDERS {
        fs::create_dir_all(folder.join(format!("Folder {number:02}")))?;
    }
    let mut random = Random(1);
    for number in 0..NOTES {
        let mut text = format!("---\ntags: [area{}]\n---\n# Note {number}\n\n", number % 20);
        for paragraph in 0..4 {
            for _ in 0..50 {
                text.push_str(&random.word());
                text.push(' ');
            }
            text.push_str(&format!("[[Note {:04}]] #topic{paragraph}\n\n", random.below(NOTES)));
        }
        text.push_str("- [ ] Something to do\n- **Bold**, *italic* and `code`\n");
        fs::write(folder.join(note(number)), text)?;
    }
    Ok(())
}

/// Repeatable random numbers.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        // The high bits are the most random. Their remainder is always less than `limit`.
        ((self.0 >> 33) % u64::from(limit)) as u32
    }

    /// Some words come up much more often than others, as in real text.
    fn word(&mut self) -> String {
        let limit = 1 + self.below(WORDS);
        let mut number = self.below(limit);
        let mut word = String::new();
        loop {
            word.push_str(["ka", "ro", "mi", "ten", "sul", "ver", "da", "lo"][number as usize % 8]);
            number /= 8;
            if number == 0 {
                return word;
            }
        }
    }
}
