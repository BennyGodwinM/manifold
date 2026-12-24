//! Command-line options.

use std::path::PathBuf;

use mf_cmd::Args;
use mf_render::StandardView;

use crate::script::Step;
use crate::strings::tr_args;

pub const HELP: &str = "\
Usage: manifold [options]

  --open <file>         open a document
  --script <file.jsonl> run one {\"id\":..,\"args\":..} command per line
  --run <id:{json}>     run a command at start (repeatable); also <id,id,..>
  --batch               run --open/--script/--run with no window; print a JSON
                        report and exit non-zero on the first failing command
  --demo                build the demonstration part
  --demo-stress <n>     build a product of n instances
  --view <name>         front, back, left, right, top, bottom or iso
  --shot <file.png>     draw the window, save a picture of it and exit
  --bench <file.json>   time full frames with the view turning, save and exit
  --stress-detail <n>   finer shapes in --demo-stress (1 to 64)
  --size <W>x<H>        window size
  --theme oled|light    theme for this run only
  --config <dir>        settings folder
  --help                show this text";

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum CliError {
    #[error("{}", tr_args("cli.error.unknown", &[("option", .0)]))]
    Unknown(String),
    #[error("{}", tr_args("cli.error.missing", &[("option", .0)]))]
    Missing(String),
    #[error("{}", tr_args("cli.error.bad", &[("value", .value), ("option", .option)]))]
    Bad { option: String, value: String },
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Options {
    pub help: bool,
    pub batch: bool,
    pub demo: bool,
    pub demo_stress: Option<usize>,
    pub view: Option<StandardView>,
    pub open: Option<PathBuf>,
    pub script: Option<PathBuf>,
    pub run: Vec<Step>,
    pub shot: Option<PathBuf>,
    pub bench: Option<PathBuf>,
    pub stress_detail: Option<u32>,
    pub size: Option<(f32, f32)>,
    pub theme: Option<String>,
    pub config: Option<PathBuf>,
}

/// `id:{json}` is one command with arguments; otherwise a comma-separated list.
fn parse_run(value: &str) -> Option<Vec<Step>> {
    let plain = |id: &str| Step {
        id: id.to_owned(),
        args: Args::new(),
    };
    match value.split_once(':') {
        Some((id, args)) if args.trim_start().starts_with('{') => Some(vec![Step {
            id: id.trim().to_owned(),
            args: serde_json::from_str(args).ok()?,
        }]),
        _ => Some(
            value
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(plain)
                .collect(),
        ),
    }
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Options, CliError> {
    let mut args = args.into_iter();
    let mut out = Options::default();
    while let Some(option) = args.next() {
        match option.as_str() {
            "--help" | "-h" => {
                out.help = true;
                continue;
            }
            "--demo" => {
                out.demo = true;
                continue;
            }
            "--batch" => {
                out.batch = true;
                continue;
            }
            "--open" | "--script" | "--run" | "--shot" | "--size" | "--theme" | "--config"
            | "--demo-stress" | "--view" | "--bench" | "--stress-detail" => {}
            _ => return Err(CliError::Unknown(option)),
        }
        let value = args
            .next()
            .ok_or_else(|| CliError::Missing(option.clone()))?;
        let bad = || CliError::Bad {
            option: option.clone(),
            value: value.clone(),
        };
        match option.as_str() {
            "--open" => out.open = Some(value.clone().into()),
            "--script" => out.script = Some(value.clone().into()),
            "--shot" => out.shot = Some(value.clone().into()),
            "--config" => out.config = Some(value.clone().into()),
            "--run" => out.run.extend(parse_run(&value).ok_or_else(bad)?),
            "--size" => out.size = Some(parse_size(&value).ok_or_else(bad)?),
            "--demo-stress" => {
                let count = value.parse().ok().filter(|n| *n > 0);
                out.demo_stress = Some(count.ok_or_else(bad)?);
            }
            "--bench" => out.bench = Some(value.clone().into()),
            "--stress-detail" => {
                let detail = value.parse().ok().filter(|n| (1..=64).contains(n));
                out.stress_detail = Some(detail.ok_or_else(bad)?);
            }
            "--view" => out.view = Some(parse_view(&value).ok_or_else(bad)?),
            _ => match value.as_str() {
                "oled" | "light" => out.theme = Some(value.clone()),
                _ => return Err(bad()),
            },
        }
    }
    Ok(out)
}

fn parse_view(name: &str) -> Option<StandardView> {
    Some(match name {
        "front" => StandardView::Front,
        "back" => StandardView::Back,
        "left" => StandardView::Left,
        "right" => StandardView::Right,
        "top" => StandardView::Top,
        "bottom" => StandardView::Bottom,
        "iso" => StandardView::Isometric,
        _ => return None,
    })
}

fn parse_size(text: &str) -> Option<(f32, f32)> {
    let (w, h) = text.split_once(['x', 'X'])?;
    let side = |s: &str| {
        s.trim()
            .parse::<u16>()
            .ok()
            .filter(|v| *v > 0)
            .map(f32::from)
    };
    Some((side(w)?, side(h)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> Result<Options, CliError> {
        parse(text.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn parses_all_options() {
        let o = run("--size 1600x900 --theme light --run a,b --shot s.png").unwrap();
        assert_eq!(o.size, Some((1600.0, 900.0)));
        assert_eq!(o.theme.as_deref(), Some("light"));
        let ids: Vec<&str> = o.run.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
        assert_eq!(o.shot, Some("s.png".into()));
        let o = run("--demo-stress 10000 --view top --batch --script m.jsonl").unwrap();
        assert_eq!(o.demo_stress, Some(10000));
        assert_eq!(o.view, Some(StandardView::Top));
        assert!(o.batch && o.script == Some("m.jsonl".into()));
        assert!(run("--demo").unwrap().demo);
        let o = run("--stress-detail 8 --bench b.json").unwrap();
        assert_eq!((o.stress_detail, o.bench), (Some(8), Some("b.json".into())));
        let o = run(r#"--run feature.insert:{"kind":"prim.block","params":{"dx":2}}"#).unwrap();
        assert_eq!(o.run[0].id, "feature.insert");
        assert_eq!(o.run[0].args["params"]["dx"], 2);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(matches!(run("--size 0x5"), Err(CliError::Bad { .. })));
        assert!(matches!(run("--theme pink"), Err(CliError::Bad { .. })));
        assert!(matches!(run("--view up"), Err(CliError::Bad { .. })));
        assert!(matches!(run("--demo-stress 0"), Err(CliError::Bad { .. })));
        assert!(matches!(
            run("--stress-detail 0"),
            Err(CliError::Bad { .. })
        ));
        assert!(matches!(run("--run a:{"), Err(CliError::Bad { .. })));
        assert!(matches!(run("--shot"), Err(CliError::Missing(_))));
        assert!(matches!(run("--nope"), Err(CliError::Unknown(_))));
    }
}
