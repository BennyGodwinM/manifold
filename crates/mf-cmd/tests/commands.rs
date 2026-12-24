//! Command registry and macro recorder.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mf_cmd::{Args, CommandError, CommandMeta, CommandRegistry, Recorder, ReplayError};
use serde_json::json;

#[derive(Default, Debug, PartialEq)]
struct Ctx {
    total: i64,
    locked: bool,
}

fn registry() -> CommandRegistry<Ctx> {
    let mut r = CommandRegistry::new();
    let add = CommandMeta::new("math.add", "Add", "Add to the total", "plus").shortcut("Ctrl+A");
    r.register(add, |c: &mut Ctx, args: &Args| {
        let n = args.get("n").and_then(|v| v.as_i64());
        c.total += n.ok_or_else(|| CommandError::BadArgument {
            name: "n".into(),
            reason: mf_diag::msg::Msg::verbatim("integer required"),
        })?;
        Ok(())
    })
    .unwrap();
    let double = CommandMeta::new("math.double", "Double total", "Multiply by two", "x2");
    r.register_when(
        double,
        |c: &Ctx| !c.locked,
        |c, _| {
            c.total *= 2;
            Ok(())
        },
    )
    .unwrap();
    r
}

fn n(value: i64) -> Args {
    Args::from([("n".to_owned(), json!(value))])
}

#[test]
fn execute_runs_the_handler() {
    let mut c = Ctx::default();
    registry().execute("math.add", &mut c, &n(5)).unwrap();
    assert_eq!(c.total, 5);
}

#[test]
fn execute_reports_unknown_and_bad_arguments() {
    let r = registry();
    let mut c = Ctx::default();
    let unknown = r.execute("math.nope", &mut c, &Args::new());
    assert_eq!(unknown, Err(CommandError::Unknown("math.nope".into())));
    let bad = r.execute("math.add", &mut c, &Args::new());
    assert!(matches!(bad, Err(CommandError::BadArgument { .. })));
}

#[test]
fn disabled_command_does_not_run() {
    let r = registry();
    let mut c = Ctx {
        total: 3,
        locked: true,
    };
    assert!(!r.enabled("math.double", &c));
    assert!(r.enabled("math.add", &c));
    assert!(!r.enabled("math.nope", &c));
    let result = r.execute("math.double", &mut c, &Args::new());
    assert_eq!(result, Err(CommandError::Disabled("math.double".into())));
    assert_eq!(c.total, 3);
}

#[test]
fn duplicate_registration_is_rejected() {
    let mut r = registry();
    let again = CommandMeta::new("math.add", "A", "", "");
    let result = r.register(again, |_: &mut Ctx, _| Ok(()));
    assert_eq!(result, Err(CommandError::Duplicate("math.add".into())));
}

#[test]
fn listing_keeps_order_and_meta() {
    let r = registry();
    let ids: Vec<_> = r.list().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["math.add", "math.double"]);
    let meta = r.meta("math.add").unwrap();
    assert_eq!(meta.default_shortcut.as_deref(), Some("Ctrl+A"));
    assert!(r.meta("zzz").is_none());
}

#[test]
fn search_matches_label_id_and_tooltip() {
    let r = registry();
    assert_eq!(r.search("doub")[0].id, "math.double");
    assert_eq!(r.search("MATH").len(), 2);
    assert_eq!(r.search("by two")[0].id, "math.double");
    assert!(r.search("").is_empty());
    assert!(r.search("add zebra").is_empty());
}

#[test]
fn search_ranks_label_prefix_first() {
    let r = registry();
    // "to" is in the tooltip of Add and inside the label of Double total.
    assert_eq!(r.search("to")[0].id, "math.double");
    assert_eq!(r.search("ad")[0].id, "math.add");
}

#[test]
fn recorder_is_off_by_default() {
    let r = registry();
    r.execute("math.add", &mut Ctx::default(), &n(1)).unwrap();
    assert!(r.recorder().is_empty());
}

#[test]
fn record_then_replay_reproduces_state() {
    let r = registry();
    let mut c = Ctx::default();
    r.recorder().start();
    r.execute("math.add", &mut c, &n(5)).unwrap();
    r.execute("math.double", &mut c, &Args::new()).unwrap();
    r.execute("math.add", &mut c, &n(-3)).unwrap();
    r.recorder().stop();
    r.execute("math.add", &mut c, &n(100)).unwrap();
    let script = r.recorder().script();
    assert_eq!(script.lines().count(), 3);

    let mut fresh = Ctx::default();
    assert_eq!(r.replay(&script, &mut fresh).unwrap(), 3);
    assert_eq!(fresh.total, 7);
}

#[test]
fn failed_commands_are_not_recorded() {
    let r = registry();
    r.recorder().start();
    let _ = r.execute("math.add", &mut Ctx::default(), &Args::new());
    assert_eq!(r.recorder().len(), 0);
}

#[test]
fn replay_does_not_record_again() {
    let r = registry();
    r.recorder().start();
    r.replay(
        "{\"command\":\"math.add\",\"args\":{\"n\":1}}",
        &mut Ctx::default(),
    )
    .unwrap();
    assert!(r.recorder().is_empty());
}

#[test]
fn replay_reports_the_failing_line() {
    let r = registry();
    let mut c = Ctx::default();
    let script = "{\"command\":\"math.add\",\"args\":{\"n\":2}}\n\n{\"command\":\"nope\"}\n";
    let error = r.replay(script, &mut c).unwrap_err();
    assert!(matches!(
        error,
        ReplayError::Command {
            line: 3,
            done: 1,
            ..
        }
    ));
    assert_eq!(c.total, 2);
}

#[test]
fn unparsable_script_runs_nothing() {
    let r = registry();
    let mut c = Ctx::default();
    let script = "{\"command\":\"math.add\",\"args\":{\"n\":2}}\nnonsense";
    assert!(matches!(
        r.replay(script, &mut c),
        Err(ReplayError::Parse { line: 2, .. })
    ));
    assert_eq!(c.total, 0);
    assert_eq!(Recorder::parse("\n\n").unwrap().len(), 0);
}
