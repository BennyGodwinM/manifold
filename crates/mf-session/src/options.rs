//! Everything configurable about a session.

use std::path::PathBuf;

use mf_cmd::settings::SettingDef;
use mf_cmd::{SettingError, Settings};
use mf_doc::{AngleUnit, LengthUnit, Units};
use mf_ops::BooleanOptions;
use mf_tess::{LodSet, TessOptions};

/// Configuration of a [`crate::Session`].
#[derive(Debug, Clone, PartialEq)]
pub struct SessionOptions {
    /// Display meshes, finest first.
    pub lods: LodSet,
    /// RGBA of shapes without a `color` parameter.
    pub default_color: [f32; 4],
    /// Undo steps kept per document.
    pub undo_depth: usize,
    /// Unused meshes kept for quick undo.
    pub spare_shapes: usize,
    /// Scene changes remembered for [`crate::Session::scene_delta`].
    pub delta_history: usize,
    /// Most occurrences a product may expand to.
    pub max_instances: usize,
    /// Deepest chain of referenced files.
    pub max_link_depth: usize,
    /// Relative accuracy of mass properties.
    pub mass_accuracy: f64,
    /// Where never-saved documents are journaled.
    pub recovery_dir: PathBuf,
    /// Set-aside recovery journals retained per document (at least 1).
    pub kept_recoveries: usize,
    /// Display units of new documents.
    pub units: Units,
    /// A lost reference is re-attached only to a candidate this many times
    /// nearer its hint than any other.
    pub reference_margin: f64,
    /// Dash length of construction curves in the view (mm).
    pub sketch_dash: f64,
    /// Most entities a sketch may hold after an edit.
    pub max_sketch_entities: usize,
    /// Most operations in one sketch edit.
    pub max_sketch_ops: usize,
    /// Limits and switches of the boolean operations of a rebuild.
    pub boolean: BooleanOptions,
    /// Most instances one pattern may have.
    pub max_pattern_instances: usize,
}

impl Default for SessionOptions {
    fn default() -> Self {
        Self {
            lods: LodSet::default(),
            default_color: [0.62, 0.66, 0.72, 1.0],
            undo_depth: mf_doc::DEFAULT_UNDO_DEPTH,
            spare_shapes: 256,
            delta_history: 64,
            max_instances: 1_000_000,
            max_link_depth: 16,
            mass_accuracy: 1e-9,
            recovery_dir: std::env::temp_dir().join("manifold-recovery"),
            kept_recoveries: mf_doc::DEFAULT_KEPT_RECOVERIES,
            units: Units::default(),
            reference_margin: mf_feat::refs::DEFAULT_REFERENCE_MARGIN,
            sketch_dash: mf_feat::DEFAULT_SKETCH_DASH,
            max_pattern_instances: mf_feat::pattern::DEFAULT_MAX_PATTERN_INSTANCES,
            max_sketch_entities: 20_000,
            max_sketch_ops: 10_000,
            boolean: BooleanOptions {
                merge_faces: true,
                ..BooleanOptions::default()
            },
        }
    }
}

const COLOR: &str = "display.shape_color";

impl SessionOptions {
    /// Declares the settings this crate reads.
    ///
    /// # Errors
    /// A setting id is already defined.
    pub fn define_settings(settings: &mut Settings) -> Result<(), SettingError> {
        let d = Self::default();
        for (i, level) in d.lods.levels().iter().enumerate() {
            let id = |what: &str| format!("tess.lod{i}.{what}");
            let label = |what: &str| format!("Detail level {i}: {what}");
            settings.define(SettingDef::float(
                &id("chord"),
                "Display",
                &label("chord tolerance (mm)"),
                level.chord_tol,
                1e-4,
                100.0,
            ))?;
            settings.define(SettingDef::float(
                &id("angle"),
                "Display",
                &label("angle tolerance (deg)"),
                level.angle_tol.to_degrees(),
                1.0,
                90.0,
            ))?;
            settings.define(SettingDef::int(
                &id("segments"),
                "Display",
                &label("segments per circle"),
                i64::from(level.min_segments_per_circle),
                3,
                4096,
            ))?;
        }
        let [r, g, b, a] = d.default_color.map(|c| (c * 255.0).round() as u8);
        settings.define(SettingDef::color(
            COLOR,
            "Display",
            "Shape colour",
            [r, g, b, a],
        ))?;
        let int = |id: &str, category: &str, label: &str, v: usize, max: i64| {
            SettingDef::int(id, category, label, i64::try_from(v).unwrap_or(max), 0, max)
        };
        settings.define(int(
            "edit.undo_depth",
            "Editing",
            "Undo steps",
            d.undo_depth,
            10_000,
        ))?;
        settings.define(int(
            "display.spare_shapes",
            "Display",
            "Cached unused shapes",
            d.spare_shapes,
            100_000,
        ))?;
        settings.define(int(
            "product.max_instances",
            "Products",
            "Most instances",
            d.max_instances,
            10_000_000,
        ))?;
        settings.define(SettingDef::text(
            "files.recovery_dir",
            "Files",
            "Recovery folder for unsaved documents (empty = default)",
            "",
        ))?;
        settings.define(SettingDef::int(
            "files.kept_recoveries",
            "Files",
            "Set-aside recovery journals kept per document",
            i64::try_from(d.kept_recoveries).unwrap_or(1),
            1,
            1000,
        ))?;
        settings.define(SettingDef::float(
            "model.reference_margin",
            "Modelling",
            "Re-attach a lost reference when this much nearer",
            d.reference_margin,
            1.0,
            1000.0,
        ))?;
        settings.define(SettingDef::float(
            "display.sketch_dash",
            "Display",
            "Dash length of construction curves (mm)",
            d.sketch_dash,
            0.0,
            1000.0,
        ))?;
        settings.define(int(
            "model.boolean_max_faces",
            "Modelling",
            "Most faces in one boolean operation",
            d.boolean.max_faces,
            1_000_000,
        ))?;
        settings.define(int(
            "model.boolean_max_face_pairs",
            "Modelling",
            "Most touching face pairs in one boolean operation",
            d.boolean.max_face_pairs,
            100_000_000,
        ))?;
        settings.define(SettingDef::bool(
            "model.boolean_merge_faces",
            "Modelling",
            "Join the pieces of a face that a feature's boolean operation split",
            d.boolean.merge_faces,
        ))?;
        settings.define(int(
            "model.max_pattern_instances",
            "Modelling",
            "Most instances in one pattern",
            d.max_pattern_instances,
            1_000_000,
        ))?;
        settings.define(int(
            "sketch.max_entities",
            "Modelling",
            "Most entities in a sketch",
            d.max_sketch_entities,
            1_000_000,
        ))?;
        settings.define(int(
            "sketch.max_ops",
            "Modelling",
            "Most operations in one sketch edit",
            d.max_sketch_ops,
            1_000_000,
        ))?;
        Ok(())
    }

    /// Options from the current settings; anything missing keeps its default.
    pub fn from_settings(settings: &Settings) -> Self {
        let mut out = Self::default();
        let levels: Vec<TessOptions> = out
            .lods
            .levels()
            .iter()
            .enumerate()
            .map(|(i, level)| {
                let mut level = *level;
                let id = |what: &str| format!("tess.lod{i}.{what}");
                if let Some(v) = settings.get_float(&id("chord")) {
                    level.chord_tol = v;
                }
                if let Some(v) = settings.get_float(&id("angle")) {
                    level.angle_tol = v.to_radians();
                }
                if let Some(v) = settings.get_int(&id("segments")) {
                    level.min_segments_per_circle = u32::try_from(v).unwrap_or(3);
                }
                level
            })
            .collect();
        match LodSet::new(levels) {
            Ok(lods) => out.lods = lods,
            Err(e) => log::warn!("detail level settings ignored: {e}"),
        }
        if let Some(c) = settings.get_color(COLOR) {
            out.default_color = c.map(|c| f32::from(c) / 255.0);
        }
        let count = |id: &str| settings.get_int(id).and_then(|v| usize::try_from(v).ok());
        out.undo_depth = count("edit.undo_depth").unwrap_or(out.undo_depth);
        out.spare_shapes = count("display.spare_shapes").unwrap_or(out.spare_shapes);
        out.max_instances = count("product.max_instances").unwrap_or(out.max_instances);
        out.kept_recoveries = count("files.kept_recoveries").unwrap_or(out.kept_recoveries);
        out.boolean.max_faces = count("model.boolean_max_faces").unwrap_or(out.boolean.max_faces);
        out.boolean.max_face_pairs =
            count("model.boolean_max_face_pairs").unwrap_or(out.boolean.max_face_pairs);
        if let Some(v) = settings.get_bool("model.boolean_merge_faces") {
            out.boolean.merge_faces = v;
        }
        out.max_pattern_instances =
            count("model.max_pattern_instances").unwrap_or(out.max_pattern_instances);
        out.max_sketch_entities = count("sketch.max_entities").unwrap_or(out.max_sketch_entities);
        out.max_sketch_ops = count("sketch.max_ops").unwrap_or(out.max_sketch_ops);
        if let Some(v) = settings.get_float("model.reference_margin") {
            out.reference_margin = v;
        }
        if let Some(v) = settings.get_float("display.sketch_dash") {
            out.sketch_dash = v;
        }
        let symbol = |id: &str| settings.get_str(id);
        if let Some(unit) = symbol("units.length").and_then(LengthUnit::from_symbol) {
            out.units.length = unit;
        }
        if let Some(unit) = symbol("units.angle").and_then(AngleUnit::from_symbol) {
            out.units.angle = unit;
        }
        if let Some(dir) = settings
            .get_str("files.recovery_dir")
            .filter(|d| !d.is_empty())
        {
            out.recovery_dir = PathBuf::from(dir);
        }
        out
    }
}
