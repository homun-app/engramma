// Standalone lab replay of diretto.structure. Input is already grouped by line.
use std::io::{self, BufRead};
type Word = (String, f64, f64, f64, f64);
type Row = Vec<(f64, String)>;

fn cells(words: &[Word]) -> Row {
    let mut row = Row::new();
    for (i, w) in words.iter().enumerate() {
        if i == 0 || w.1 - words[i - 1].3 > 0.04 {
            row.push((w.1, w.0.clone()));
        } else {
            let text = &mut row.last_mut().unwrap().1;
            text.push(' ');
            text.push_str(&w.0);
        }
    }
    row
}

fn bounds(lines: &[Vec<Word>], rotation: u16) -> [f64; 4] {
    let mut b = [1_f64, 1., 0., 0.];
    for w in lines.iter().flatten() {
        b = [b[0].min(w.1), b[1].min(w.2), b[2].max(w.3), b[3].max(w.4)];
    }
    for _ in 0..rotation / 90 {
        b = [b[1], 1. - b[2], b[3], 1. - b[0]];
    }
    b.map(|x| format!("{x:.4}").parse().unwrap())
}

fn layout(lines: &[Vec<Word>], rotation: u16) -> Vec<(String, [f64; 4])> {
    let rows: Vec<_> = lines.iter().map(|line| cells(line)).collect();
    let mut result = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        let header = &rows[i];
        let n = header.len();
        let mut end = i + 1;
        while n >= 3
            && end < rows.len()
            && rows[end].len() == n
            && header
                .iter()
                .zip(&rows[end])
                .all(|(a, b)| (a.0 - b.0).abs() < 0.05)
        {
            end += 1;
        }
        let join =
            |r: &Row, sep: &str| r.iter().map(|c| c.1.as_str()).collect::<Vec<_>>().join(sep);
        let text = if end - i >= 3 {
            let mut table: Vec<_> = rows[i..end]
                .iter()
                .map(|r| format!("| {} |", join(r, " | ")))
                .collect();
            table.insert(1, format!("| {} |", vec!["---"; n].join(" | ")));
            table.join("\n")
        } else {
            end = i + 1;
            join(header, if n == 2 { ": " } else { " " })
        };
        result.push((text, bounds(&lines[i..end], rotation)));
        i = end;
    }
    result
}

fn main() {
    for line in io::stdin().lock().lines() {
        let (words, rotation): (Vec<Vec<Word>>, u16) =
            serde_json::from_str(&line.unwrap()).unwrap();
        println!(
            "{}",
            serde_json::to_string(&layout(&words, rotation)).unwrap()
        );
    }
}
