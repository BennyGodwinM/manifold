//! Command-line options.

use std::path::PathBuf;

use mf_render::StandardView;

pub const HELP: &str = "\
Usage: manifold [options]

  --open <file>       document to open (stored; not used yet)
  --run <cmd,cmd,..>  execute command ids at start
  --demo              show the demonstration solids
  --demo-stress <n>   show n instances of them in a grid
  --view <name>       front, back, left, right, top, bottom or iso
  --shot <file.png>   draw the window, save a picture of it and exit
  --size <W>x<H>      window size
  --theme oled|light  theme for this run only
  --config <dir>      settings folder
  --help              show this text";

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum CliError {
    #[error("unknown option '{0}'")]
    Unknown(String),
    #[error("option '{0}' needs a value")]
    Missing(String),
    #[error("bad value '{value}' for {option}")]
    Bad { option: String, value: String },
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Options {
    pub help: bool,
    /// The demonstration scene; also shown until documents can be loaded.
    pub demo: bool,
    pub demo_stress: Option<usize>,
    pub view: Option<StandardView>,
    pub open: Option<PathBuf>,
    pub run: Vec<String>,
    pub shot: Option<PathBuf>,
    pub size: Option<(f32, f32)>,
    pub theme: Option<String>,
    pub config: Option<PathBuf>,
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
            "--open" | "--run" | "--shot" | "--size" | "--theme" | "--config" | "--demo-stress"
            | "--view" => {}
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
            "--shot" => out.shot = Some(value.clone().into()),
            "--config" => out.config = Some(value.clone().into()),
            "--run" => out.run.extend(
                value
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
            ),
            "--size" => out.size = Some(parse_size(&value).ok_or_else(bad)?),
            "--demo-stress" => {
                let count = value.parse().ok().filter(|n| *n > 0);
                out.demo_stress = Some(count.ok_or_else(bad)?);
                out.demo = true;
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
        assert_eq!(o.run, ["a", "b"]);
        assert_eq!(o.shot, Some("s.png".into()));
        let o = run("--demo-stress 10000 --view top").unwrap();
        assert_eq!(o.demo_stress, Some(10000));
        assert_eq!(o.view, Some(StandardView::Top));
        assert!(run("--demo").unwrap().demo);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(matches!(run("--size 0x5"), Err(CliError::Bad { .. })));
        assert!(matches!(run("--theme pink"), Err(CliError::Bad { .. })));
        assert!(matches!(run("--view up"), Err(CliError::Bad { .. })));
        assert!(matches!(run("--demo-stress 0"), Err(CliError::Bad { .. })));
        assert!(matches!(run("--shot"), Err(CliError::Missing(_))));
        assert!(matches!(run("--nope"), Err(CliError::Unknown(_))));
    }
}
