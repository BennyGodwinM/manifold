//! Timings: `cargo run -p mf-expr --release --example expr_bench`.

use mf_expr::{Options, ParamType, ParameterSet, SetError, Value, evaluate, parse};
use std::hint::black_box;
use std::time::{Duration, Instant};

const RUNS: u32 = 100_000;
const SIZE: usize = 10_000;

fn best(mut run: impl FnMut() -> Duration) -> Duration {
    (0..7).map(|_| run()).min().unwrap_or_default()
}

fn timed(mut work: impl FnMut()) -> Duration {
    let start = Instant::now();
    work();
    start.elapsed()
}

fn main() -> Result<(), SetError> {
    let options = Options::default();
    let text = r"2 * Wall + max(Pad.1\Length / 2, 5mm) * cos(30deg)";
    let lookup = |name: &str| Some(Value::length(if name == "Wall" { 3.0 } else { 40.0 }));

    let parsing = best(|| {
        timed(|| {
            for _ in 0..RUNS {
                let _ = black_box(parse(black_box(text), &options));
            }
        })
    });
    println!("formula: {text}");
    println!("parse:            {:?} each", parsing / RUNS);
    if let Ok(expr) = parse(text, &options) {
        let evaluating = best(|| {
            timed(|| {
                for _ in 0..RUNS {
                    let _ = black_box(evaluate(black_box(&expr), &lookup));
                }
            })
        });
        println!("evaluate:         {:?} each", evaluating / RUNS);
    }

    let mut set = ParameterSet::new(options);
    let building = Instant::now();
    set.add_formula("p0", ParamType::Length, "1mm")?;
    for i in 1..SIZE {
        let formula = format!("p{} + 1mm", i - 1);
        set.add_formula(&format!("p{i}"), ParamType::Length, &formula)?;
    }
    println!("build {SIZE} chain:  {:?}", building.elapsed());

    let full = best(|| {
        timed(|| {
            black_box(set.evaluate_all().len());
        })
    });
    println!("evaluate all:     {full:?}");

    for (label, name) in [
        ("change first", 0),
        ("change middle", SIZE / 2),
        ("change last", SIZE - 1),
    ] {
        let name = format!("p{name}");
        let formula = if name == "p0" {
            "2mm".to_owned()
        } else {
            format!("p{} + 2mm", name[1..].parse::<usize>().unwrap_or(1) - 1)
        };
        let mut count = 0;
        let mut times = Vec::new();
        for _ in 0..7 {
            set.set_formula(&name, &formula)?;
            times.push(timed(|| count = set.refresh().len()));
        }
        let time = times.into_iter().min().unwrap_or_default();
        println!("{label:<16}  {time:?} ({count} recomputed)");
    }
    Ok(())
}
