//! cargo run -p flickdash-core --release --example home_bench
use flickdash_core::{
    fuzzy::Sensitivity,
    index::{CommandIndex, UsageMap},
    model::Command,
};
use std::{hint::black_box, time::Instant};
fn fixture(n: usize) -> CommandIndex {
    CommandIndex::new(
        (0..n)
            .map(|i| {
                let k = (i * 7919 + 42) % n;
                let prefix = if k.is_multiple_of(10) { "设计" } else { "" };
                Command::app(format!("fixture.{k}"), None, format!("{prefix}Tool {k:05}"))
                    .with_aliases(vec![format!("alias{k:05}")])
            })
            .collect(),
    )
}
// Optional bridge for the browser benchmark. Accept only fixture selectors.
fn pipe() {
    use std::io::{self, BufRead, Write};
    let mut out = io::stdout().lock();
    let indexes = [50, 1000, 10000].map(fixture);
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let (index, query) = match line.split_once(' ') {
            Some((n, q)) => (
                match n {
                    "50" => 0,
                    "1000" => 1,
                    "10000" => 2,
                    _ => break,
                },
                match q {
                    "empty" => "",
                    "wide" => "tool",
                    _ => break,
                },
            ),
            None => break,
        };
        let rows = indexes[index].home(
            query,
            Sensitivity::Medium,
            &UsageMap::new(),
            100,
            Default::default(),
        );
        serde_json::to_writer(&mut out, &rows).unwrap();
        writeln!(&mut out).unwrap();
        out.flush().unwrap();
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--pipe") {
        pipe();
        return;
    }
    for n in [50, 1000, 10000] {
        let index = fixture(n);
        let mut usage = UsageMap::new();
        for (name, q) in [
            ("empty", ""),
            ("wide", "tool"),
            ("zh", "设计"),
            ("alias", "alias"),
            ("miss", "zzzz"),
            ("reorder", ""),
        ] {
            let mut times = Vec::new();
            let mut encode = Vec::new();
            for j in 0..110 {
                if name == "reorder" {
                    usage.insert(format!("app:fixture.{}", j * 7919 % n), (j as u32 + 1, 100));
                }
                let start = Instant::now();
                let rows =
                    black_box(index.home(q, Sensitivity::Medium, &usage, 100, Default::default()));
                let elapsed = start.elapsed().as_secs_f64() * 1000.;
                let start = Instant::now();
                let data = serde_json::to_vec(&rows).unwrap();
                if j >= 10 {
                    encode.push(start.elapsed().as_secs_f64() * 1000.);
                    times.push(elapsed);
                }
                if j == 109 {
                    times.sort_by(f64::total_cmp);
                    encode.sort_by(f64::total_cmp);
                    println!(
                        "{n} {name} {:.3}/{:.3} ms {} rows {} B encode {:.3}/{:.3}",
                        times[49],
                        times[94],
                        rows.len(),
                        data.len(),
                        encode[49],
                        encode[94]
                    );
                }
            }
        }
    }
}
