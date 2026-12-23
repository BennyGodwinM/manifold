//! Models of referenced files.

use super::*;

impl Loader<'_> {
    /// The model of a referenced file, loaded once.
    pub(crate) fn external(
        &mut self,
        folder: &Path,
        relative: &str,
    ) -> Result<Arc<ExternalModel>, String> {
        let path = resolve_source_path(folder, relative).map_err(|e| e.to_string())?;
        if let Some(known) = self.externals.get(&path) {
            let usable = !self.need_bodies || known.as_ref().is_ok_and(|m| m.units.is_some());
            if usable {
                return known.clone();
            }
        }
        if self.stack.contains(&path) {
            return Err(format!("'{relative}' references itself"));
        }
        if self.stack.len() >= self.options.max_link_depth {
            return Err(format!("'{relative}': references are nested too deeply"));
        }
        self.stack.push(path.clone());
        let result = self.load(&path, relative).map(Arc::new);
        self.stack.pop();
        self.externals.insert(path, result.clone());
        result
    }

    pub(super) fn load(&mut self, path: &Path, relative: &str) -> Result<ExternalModel, String> {
        if !path.is_file() {
            return Err(format!("referenced file '{relative}' is missing"));
        }
        let loaded = load_document(path).map_err(|e| format!("cannot open '{relative}': {e}"))?;
        let mut doc = loaded.document;
        let cached = loaded
            .extra_sections
            .iter()
            .find(|s| s.tag() == DISP_TAG)
            .and_then(|s| DisplayCache::from_section(s).ok())
            .filter(|c| !self.need_bodies && is_fresh(&doc, self.features, self.cache, c));
        let shown: BTreeMap<NodeId, NodeDisplay> = match cached {
            Some(cache) => {
                for (key, meshes) in cache.shapes {
                    self.cache.insert(key, meshes);
                }
                cache.nodes
            }
            None => {
                self.features
                    .prepare(&mut doc)
                    .map_err(|e| format!("cannot open '{relative}': {e}"))?;
                doc.rebuild(&self.features.evaluators());
                display::refresh(&doc, self.features, self.cache, BTreeMap::new())
                    .into_iter()
                    .map(|(id, s)| (id, s.entry))
                    .collect()
            }
        };
        let keys = |id| shown.get(&id).map(|s| s.keys.clone()).unwrap_or_default();
        let outer = std::mem::replace(&mut self.units, false);
        let flat = self.numbered(&doc, &keys, path.parent());
        let items = external_items(&doc, &flat.items);
        let mut bodies = BTreeMap::new();
        let mut units = None;
        if self.need_bodies {
            let (solids, own) = display::solids(&doc, self.features);
            let keys = |id| solids.get(&id).copied().into_iter().collect();
            self.units = true;
            let measured = self.numbered(&doc, &keys, path.parent());
            units = Some(external_items(&doc, &measured.items));
            bodies = own;
            // Bodies of files nested below this one.
            for nested in self.externals.values().flatten() {
                bodies.extend(nested.bodies.iter().map(|(k, b)| (*k, b.clone())));
            }
        }
        self.units = outer;
        Ok(ExternalModel {
            items,
            units,
            bodies,
            errors: flat.errors.into_values().collect(),
        })
    }

    /// [`Loader::flatten`] with occurrences numbered in order.
    pub(crate) fn numbered(
        &mut self,
        doc: &Document,
        keys: &dyn Fn(NodeId) -> Vec<ShapeKey>,
        folder: Option<&Path>,
    ) -> Flat {
        let mut next = 0;
        self.flatten(doc, keys, folder, &mut |_, _| {
            next += 1;
            next
        })
    }
}
