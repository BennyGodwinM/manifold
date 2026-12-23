//! A set of named parameters evaluated in dependency order, incrementally.

use crate::ast::Expr;
use crate::error::{EvalError, SetError};
use crate::eval::{Evaluator, Found};
use crate::graph;

mod order;
use crate::options::Options;
use crate::parser::parse;
use crate::value::{ParamType, Value};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

/// Where a parameter's value comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// Typed in directly.
    Literal(Value),
    /// Computed.
    Formula(Expr),
}

/// Names forming a circular definition; each uses the next, the last the first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cycle(pub Arc<Vec<String>>);

impl fmt::Display for Cycle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for name in self.0.iter() {
            write!(f, "{name} -> ")?;
        }
        f.write_str(self.0.first().map_or("", String::as_str))
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub name: String,
    pub ty: ParamType,
    pub source: Source,
    references: Vec<String>,
    unit_names: Vec<String>,
    result: Result<Value, EvalError>,
}

/// Named parameters. Changes are cheap; values are brought up to date by
/// [`ParameterSet::refresh`] or [`ParameterSet::evaluate_all`].
#[derive(Debug, Clone, Default)]
pub struct ParameterSet {
    options: Options,
    /// Insertion order; removed parameters leave a gap.
    slots: Vec<Option<Entry>>,
    ids: HashMap<String, usize>,
    /// For each referenced name (defined or not), who references it.
    users: HashMap<String, BTreeSet<usize>>,
    /// For each name a compound unit could be mistaken for, whose formulas do.
    shadows: HashMap<String, BTreeSet<usize>>,
    dirty: BTreeSet<usize>,
}

impl ParameterSet {
    /// An empty set.
    pub fn new(options: Options) -> Self {
        Self {
            options,
            ..Self::default()
        }
    }

    /// The options formulas are parsed and evaluated with.
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// Number of parameters.
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// True if there are no parameters.
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.slots.iter().flatten()
    }

    /// Parameter names in insertion order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries().map(|e| e.name.as_str())
    }

    fn entry(&self, name: &str) -> Option<&Entry> {
        self.slots.get(*self.ids.get(name)?)?.as_ref()
    }

    /// Type and source of a parameter.
    pub fn get(&self, name: &str) -> Option<(ParamType, &Source)> {
        self.entry(name).map(|e| (e.ty, &e.source))
    }

    /// Value or error as of the last evaluation.
    pub fn result(&self, name: &str) -> Option<Result<&Value, &EvalError>> {
        self.entry(name).map(|e| e.result.as_ref())
    }

    fn valid_name(&self, name: &str) -> Result<(), SetError> {
        let ok = !name.is_empty()
            && name.len() <= self.options.max_len
            && !name.chars().any(|c| c == '`' || c.is_control());
        ok.then_some(())
            .ok_or_else(|| SetError::InvalidName(name.to_owned()))
    }

    /// Adds a parameter holding a value.
    pub fn add_literal(&mut self, name: &str, ty: ParamType, value: Value) -> Result<(), SetError> {
        self.check_new(name)?;
        let value = ty.accept(name, value, &self.options)?;
        self.push(name, ty, Source::Literal(value));
        Ok(())
    }

    /// Adds a parameter computed by a formula.
    pub fn add_formula(&mut self, name: &str, ty: ParamType, text: &str) -> Result<(), SetError> {
        self.check_new(name)?;
        let expr = self.parse_for(name, text)?;
        self.push(name, ty, Source::Formula(expr));
        Ok(())
    }

    fn check_new(&self, name: &str) -> Result<(), SetError> {
        self.valid_name(name)?;
        if self.ids.contains_key(name) {
            return Err(SetError::Duplicate(name.to_owned()));
        }
        Ok(())
    }

    fn parse_for(&self, name: &str, text: &str) -> Result<Expr, SetError> {
        let expr = parse(text, &self.options).map_err(|error| SetError::Parse {
            name: name.to_owned(),
            error,
        })?;
        // It is saved in canonical form, which must load again.
        if expr.to_string().len() > self.options.max_len {
            return Err(SetError::TooLong(name.to_owned()));
        }
        Ok(expr)
    }

    fn push(&mut self, name: &str, ty: ParamType, source: Source) {
        let id = self.slots.len();
        self.slots.push(Some(Entry {
            name: name.to_owned(),
            ty,
            source: Source::Literal(Value::real(0.0)),
            references: Vec::new(),
            unit_names: Vec::new(),
            result: Err(EvalError::UnknownName(name.to_owned())),
        }));
        self.ids.insert(name.to_owned(), id);
        self.replace(id, source);
        // Formulas that were waiting for this name, or now clash with it.
        self.name_changed(name);
    }

    fn id(&self, name: &str) -> Result<usize, SetError> {
        self.ids
            .get(name)
            .copied()
            .ok_or_else(|| SetError::Unknown(name.to_owned()))
    }

    /// A parameter of this name appeared or went away.
    fn name_changed(&mut self, name: &str) {
        for map in [&self.users, &self.shadows] {
            self.dirty
                .extend(map.get(name).into_iter().flatten().copied());
        }
    }

    fn unlink(map: &mut HashMap<String, BTreeSet<usize>>, id: usize, names: &[String]) {
        for name in names {
            if let Some(users) = map.get_mut(name) {
                users.remove(&id);
                if users.is_empty() {
                    map.remove(name);
                }
            }
        }
    }

    fn replace(&mut self, id: usize, source: Source) {
        let references = match &source {
            Source::Literal(_) => Vec::new(),
            Source::Formula(expr) => expr.references(),
        };
        let unit_names = match &source {
            Source::Literal(_) => Vec::new(),
            Source::Formula(expr) => expr.unit_names(),
        };
        for name in &references {
            self.users.entry(name.clone()).or_default().insert(id);
        }
        let Some(Some(entry)) = self.slots.get_mut(id) else {
            return;
        };
        entry.source = source;
        let new: HashSet<&String> = references.iter().collect();
        entry.references.retain(|n| !new.contains(n));
        Self::unlink(&mut self.users, id, &entry.references);
        entry.references = references;
        Self::unlink(&mut self.shadows, id, &entry.unit_names);
        for name in &unit_names {
            self.shadows.entry(name.clone()).or_default().insert(id);
        }
        entry.unit_names = unit_names;
        self.dirty.insert(id);
    }

    /// Gives an existing parameter a typed-in value.
    pub fn set_literal(&mut self, name: &str, value: Value) -> Result<(), SetError> {
        let id = self.id(name)?;
        let Some((ty, _)) = self.get(name) else {
            return Err(SetError::Unknown(name.to_owned()));
        };
        let value = ty.accept(name, value, &self.options)?;
        self.replace(id, Source::Literal(value));
        Ok(())
    }

    /// Gives an existing parameter a formula; on error nothing changes.
    pub fn set_formula(&mut self, name: &str, text: &str) -> Result<(), SetError> {
        let id = self.id(name)?;
        let expr = self.parse_for(name, text)?;
        self.replace(id, Source::Formula(expr));
        Ok(())
    }

    /// Removes a parameter; formulas using it then report an unknown name.
    pub fn remove(&mut self, name: &str) -> Result<(), SetError> {
        let id = self.id(name)?;
        self.name_changed(name);
        self.ids.remove(name);
        if let Some(entry) = self.slots.get_mut(id).and_then(Option::take) {
            Self::unlink(&mut self.users, id, &entry.references);
            Self::unlink(&mut self.shadows, id, &entry.unit_names);
        }
        self.dirty.remove(&id);
        Ok(())
    }

    /// Renames a parameter and rewrites the formulas that use it.
    pub fn rename(&mut self, old: &str, new: &str) -> Result<(), SetError> {
        let id = self.id(old)?;
        if old == new {
            return Ok(());
        }
        self.check_new(new)?;
        let users: Vec<usize> = self
            .users
            .get(old)
            .map(|u| u.iter().copied().collect())
            .unwrap_or_default();
        let mut rewritten = Vec::with_capacity(users.len());
        for &user in &users {
            let Some(Some(entry)) = self.slots.get(user) else {
                continue;
            };
            if let Source::Formula(expr) = &entry.source {
                let mut expr = expr.clone();
                expr.rename(old, new);
                if expr.to_string().len() > self.options.max_len {
                    return Err(SetError::TooLong(entry.name.clone()));
                }
                rewritten.push((user, expr));
            }
        }
        self.ids.remove(old);
        self.ids.insert(new.to_owned(), id);
        if let Some(Some(entry)) = self.slots.get_mut(id) {
            new.clone_into(&mut entry.name);
        }
        for (user, expr) in rewritten {
            self.replace(user, Source::Formula(expr));
        }
        self.dirty.insert(id);
        self.name_changed(old);
        self.name_changed(new);
        Ok(())
    }

    /// Recomputes what changed since the last evaluation and everything that
    /// depends on it, returning those names in the order computed.
    pub fn refresh(&mut self) -> Vec<String> {
        let mut affected = std::mem::take(&mut self.dirty);
        let mut stack: Vec<usize> = affected.iter().copied().collect();
        while let Some(id) = stack.pop() {
            let Some(Some(entry)) = self.slots.get(id) else {
                continue;
            };
            for &user in self.users.get(&entry.name).into_iter().flatten() {
                if affected.insert(user) {
                    stack.push(user);
                }
            }
        }
        let ids: Vec<usize> = affected.into_iter().collect();
        let deps = self.graph(&ids);
        let mut done = Vec::with_capacity(ids.len());
        for component in graph::components(&deps) {
            let cycle = self.cycle_of(&ids, &deps, &component);
            for &at in &component {
                let Some(&id) = ids.get(at) else { continue };
                let result = match &cycle {
                    Some(cycle) => Err(EvalError::Cycle(cycle.clone())),
                    None => self.compute(id),
                };
                if let Some(Some(entry)) = self.slots.get_mut(id) {
                    entry.result = result;
                    done.push(entry.name.clone());
                }
            }
        }
        done
    }

    /// Recomputes every parameter and returns each value or error, in insertion
    /// order.
    pub fn evaluate_all(&mut self) -> Vec<(&str, Result<&Value, &EvalError>)> {
        self.dirty = self.ids.values().copied().collect();
        self.refresh();
        self.entries()
            .map(|e| (e.name.as_str(), e.result.as_ref()))
            .collect()
    }

    fn compute(&self, id: usize) -> Result<Value, EvalError> {
        let Some(Some(entry)) = self.slots.get(id) else {
            return Err(EvalError::UnknownName(String::new()));
        };
        let expr = match &entry.source {
            Source::Literal(value) => return Ok(value.clone()),
            Source::Formula(expr) => expr,
        };
        // A name that does not exist is wrong whichever branch it is in.
        if let Some(name) = entry.references.iter().find(|n| !self.ids.contains_key(*n)) {
            return Err(EvalError::UnknownName(name.clone()));
        }
        let lookup = |name: &str| match self.entry(name).map(|e| &e.result) {
            Some(Ok(value)) => Found::Value(value.clone()),
            Some(Err(_)) => Found::Failed,
            None => Found::Unknown,
        };
        let evaluator = Evaluator {
            lookup: &lookup,
            options: &self.options,
        };
        let value = evaluator.eval(expr, self.options.depth())?;
        entry.ty.accept(&entry.name, value, &self.options)
    }
}
