//! Point-list values, and what evaluators see of the document settings.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use mf_doc::*;

fn holding(value: Value) -> (Document, NodeId) {
    let mut d = Document::new(DocKind::Part, "p");
    let root = d.root();
    let id = d
        .transact("add", |tx| {
            tx.add(root, NodeSpec::new("f", "n").with_param("p", value))
        })
        .unwrap();
    (d, id)
}

#[test]
fn point_lists_round_trip_bit_for_bit() {
    for value in [
        Value::Points2(vec![[0.1 + 0.2, -1.0 / 3.0], [1e-300, 1e300]]),
        Value::Points3(vec![[1.0, 2.0, 0.1 + 0.2]]),
        Value::Points2(Vec::new()),
    ] {
        let json = serde_json::to_string(&value).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&json).unwrap(), value);
        let (d, _) = holding(value);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.mfd");
        save_document(&path, &d, &[]).unwrap();
        assert_eq!(load_document(&path).unwrap().document, d);
    }
}

#[test]
fn hostile_point_lists_are_rejected() {
    for bad in [
        r#"{"type":"Points2","v":[[1]]}"#,
        r#"{"type":"Points2","v":[[1,2,3]]}"#,
        r#"{"type":"Points3","v":[[1,2]]}"#,
        r#"{"type":"Points2","v":[[1e999,0]]}"#,
        r#"{"type":"Points2","v":[[null,0]]}"#,
        r#"{"type":"Points2","v":"[[0,0]]"}"#,
        r#"{"type":"Points2","v":{"len":4000000000}}"#,
    ] {
        assert!(serde_json::from_str::<Value>(bad).is_err(), "{bad}");
    }
    let long = format!(
        "{{\"type\":\"Points2\",\"v\":[{}[0,0]]}}",
        "[0,0],".repeat(MAX_POINTS)
    );
    let error = serde_json::from_str::<Value>(&long).unwrap_err();
    assert!(error.to_string().contains("too long"), "{error}");

    let (mut d, id) = holding(Value::Points2(vec![[0.0, 0.0]]));
    let before = d.clone();
    for value in [
        Value::Points2(vec![[f64::NAN, 0.0]]),
        Value::Points3(vec![[0.0, 0.0, f64::INFINITY]]),
        Value::Points2(vec![[0.0, 0.0]; MAX_POINTS + 1]),
    ] {
        let r = d.transact("bad", |tx| tx.set_param(id, "p", value));
        assert!(matches!(r, Err(DocError::InvalidValue(_))));
        assert_eq!(d, before);
    }
}

#[test]
fn point_lists_are_lengths() {
    let inch = LengthUnit::In;
    let shown = Value::Points2(vec![[25.4, 50.8]]).map_lengths(|v| inch.from_mm(v));
    assert_eq!(shown, Value::Points2(vec![[1.0, 2.0]]));
    let stored = Value::Points3(vec![[1.0, 2.0, 3.0]]).map_lengths(|v| inch.to_mm(v));
    assert_eq!(stored, Value::Points3(vec![[25.4, 50.8, inch.to_mm(3.0)]]));
    let angle = Value::Angle(1.0);
    assert_eq!(angle.map_lengths(|v| v * 2.0), angle);
}

#[derive(Default)]
struct Settings(Mutex<Vec<(Tolerance, Units)>>);

impl Evaluator for Settings {
    fn evaluate(
        &self,
        _: &Node,
        inputs: &Inputs,
    ) -> std::result::Result<Output, mf_diag::msg::Msg> {
        self.0
            .lock()
            .unwrap()
            .push((inputs.tolerance(), inputs.units()));
        Ok(Arc::new(()))
    }
}

#[test]
fn evaluators_see_the_document_tolerance_and_units() {
    let seen = Arc::new(Settings::default());
    let mut registry = EvaluatorRegistry::new();
    registry.register("f", seen.clone());
    let (mut d, _) = holding(Value::Real(1.0));
    let tolerance = Tolerance {
        linear: 0.25,
        angular: 0.125,
    };
    let units = Units {
        length: LengthUnit::Ft,
        ..Units::default()
    };
    d.rebuild(&registry);
    d.transact("s", |tx| {
        tx.set_units(units)?;
        tx.set_tolerance(tolerance)
    })
    .unwrap();
    d.rebuild(&registry);
    let seen = seen.0.lock().unwrap();
    assert_eq!(seen[0], (Tolerance::default(), Units::default()));
    assert_eq!(seen[1], (tolerance, units));
}
