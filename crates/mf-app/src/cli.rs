//! Command-line options.

use std::path::PathBuf;

pub const HELP: &str = "\
Usage: manifold [options]

  --open <file>       document to open (stored; not used yet)
  --run <cmd,cmd,..>  execute command ids at start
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
        if matches!(option.as_str(), "--help" | "-h") {
            out.help = true;
            continue;
        }
        if !matches!(
            option.as_str(),
            "--open" | "--run" | "--shot" | "--size" | "--theme" | "--config"
        ) {
            return Err(CliError::Unknown(option));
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
            _ => match value.as_str() {
                "oled" | "light" => out.theme = Some(value.clone()),
                _ => return Err(bad()),
            },
        }
    }
    Ok(out)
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
    }

    #[test]
    fn rejects_bad_input() {
        assert!(matches!(run("--size 0x5"), Err(CliError::Bad { .. })));
        assert!(matches!(run("--theme pink"), Err(CliError::Bad { .. })));
        assert!(matches!(run("--shot"), Err(CliError::Missing(_))));
        assert!(matches!(run("--nope"), Err(CliError::Unknown(_))));
    }
}
