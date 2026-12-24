//! `--batch`: run a script against a session with no window and print a JSON
//! report. The first failing command stops the run.

use std::path::Path;
use std::process::ExitCode;

use mf_cmd::Args;
use mf_session::Session;
use serde_json::{Value, json};

use crate::cli::Options;
use crate::script::{self, Step};
use crate::state::session_options;

/// Where a step came from, for the report.
struct Source {
    file: Option<String>,
    line: usize,
    step: Step,
}

fn steps(options: &Options) -> Result<Vec<Source>, Value> {
    let mut out = Vec::new();
    if let Some(path) = &options.open {
        let args = Args::from([("path".to_owned(), json!(path.display().to_string()))]);
        out.push(Source {
            file: None,
            line: 0,
            step: Step {
                id: "doc.open".to_owned(),
                args,
            },
        });
    }
    if let Some(path) = &options.script {
        out.extend(read(path)?);
    }
    out.extend(options.run.iter().enumerate().map(|(n, step)| Source {
        file: None,
        line: n + 1,
        step: step.clone(),
    }));
    Ok(out)
}

fn read(path: &Path) -> Result<Vec<Source>, Value> {
    let file = path.display().to_string();
    let text = std::fs::read_to_string(path).map_err(|e| {
        let code = "batch.script_unreadable";
        json!({"ok": false, "file": file, "line": 0, "code": code, "error": e.to_string()})
    })?;
    let parsed = script::parse(&text).map_err(|e| {
        let code = "batch.script_invalid";
        json!({"ok": false, "file": file, "line": e.line, "code": code, "error": e.reason})
    })?;
    Ok(parsed
        .into_iter()
        .map(|(line, step)| Source {
            file: Some(file.clone()),
            line,
            step,
        })
        .collect())
}

/// Runs the steps and returns the report; `ok` is false if one failed.
pub fn execute(session: &mut Session, options: &Options) -> Value {
    let steps = match steps(options) {
        Ok(steps) => steps,
        Err(report) => return report,
    };
    let mut results = Vec::with_capacity(steps.len());
    for Source { file, line, step } in steps {
        match session.execute(&step.id, &step.args) {
            Ok(report) => results.push(json!({"id": step.id, "report": report})),
            Err(e) => {
                let message = e.msg();
                let error = message.render(&session.number_format());
                log::error!("line {line}: {}: {error}", step.id);
                return json!({
                    "ok": false,
                    "file": file,
                    "line": line,
                    "id": step.id,
                    "code": message.code(),
                    "error": error,
                    "done": results.len(),
                });
            }
        }
    }
    json!({"ok": true, "steps": results.len(), "results": results})
}

pub fn run(options: &Options) -> ExitCode {
    let dir = options.config.clone().or_else(crate::platform::config_dir);
    let config = match crate::app::load_config(dir.as_deref()) {
        Ok((config, _)) => config,
        Err(e) => {
            let code = "batch.config";
            println!(
                "{}",
                json!({"ok": false, "code": code, "error": e.to_string()})
            );
            return ExitCode::FAILURE;
        }
    };
    let _log = dir
        .as_deref()
        .and_then(|d| crate::diag::start_logging(d, &config.settings));
    let mut session = Session::new(session_options(&config, dir.as_deref()));
    let report = execute(&mut session, options);
    log::logger().flush();
    println!("{report}");
    if report["ok"] == json!(true) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
