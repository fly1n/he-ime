use he_ime::{Dictionary, Rules, Session};
use std::{
    io::{self, BufRead},
    path::Path,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).unwrap_or("data/demo.tsv".into());
    let d = Dictionary::load(Path::new(&path), Rules::default())?;
    eprintln!("{} entries; enter code, :shift, :clear or :quit", d.count());
    let mut s = Session::default();
    for line in io::stdin().lock().lines() {
        let line = line?;
        match line.as_str() {
            ":quit" => break,
            ":shift" => s.toggle(),
            ":clear" => s.clear(),
            _ => {
                for c in line.chars() {
                    s.key(&d, c);
                }
            }
        }
        println!(
            "{} | {} | {}",
            if s.english { "EN" } else { "中" },
            s.output,
            s.code
        );
        let row: Vec<String> = s
            .candidates(&d)
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let h = c
                    .hint
                    .as_ref()
                    .map(|h| {
                        if h.red {
                            format!(" \x1b[31m({})\x1b[0m", h.text)
                        } else {
                            format!(" ({})", h.text)
                        }
                    })
                    .unwrap_or_default();
                let shape = c
                    .shape_hint
                    .map(|hint| format!(" [{hint}]"))
                    .unwrap_or_default();
                format!("{} {}{}{}", i + 1, c.text, h, shape)
            })
            .collect();
        if !row.is_empty() {
            println!("{}", row.join("  "));
        }
    }
    Ok(())
}
