//! Typed access to command arguments. Unknown names are refused, so a typing
//! mistake in a script cannot go unnoticed.

use mf_cmd::Args;
use mf_diag::msg::Msg;
use mf_doc::NodeId;
use serde_json::{Map, Value};

use crate::error::SessionError;

pub(crate) struct Reader<'a> {
    command: &'static str,
    args: &'a Args,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(
        command: &'static str,
        args: &'a Args,
        allowed: &[&str],
    ) -> Result<Self, SessionError> {
        let reader = Self { command, args };
        match args.keys().find(|k| !allowed.contains(&k.as_str())) {
            Some(k) => Err(reader.bad(k, Msg::new("session.arg.unknown"))),
            None => Ok(reader),
        }
    }

    pub(crate) fn bad(&self, name: &str, reason: Msg) -> SessionError {
        SessionError::BadArgument {
            command: self.command.to_owned(),
            name: name.to_owned(),
            reason,
        }
    }

    fn optional<T>(
        &self,
        name: &str,
        what: &'static str,
        read: impl FnOnce(&'a Value) -> Option<T>,
    ) -> Result<Option<T>, SessionError> {
        match self.args.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => read(v)
                .map(Some)
                .ok_or_else(|| self.bad(name, Msg::new(what))),
        }
    }

    pub(crate) fn required<T>(&self, name: &str, value: Option<T>) -> Result<T, SessionError> {
        value.ok_or_else(|| self.bad(name, Msg::new("session.arg.required")))
    }

    pub(crate) fn text(&self, name: &str) -> Result<Option<&'a str>, SessionError> {
        self.optional(name, "session.arg.text", Value::as_str)
    }

    pub(crate) fn flag(&self, name: &str) -> Result<Option<bool>, SessionError> {
        self.optional(name, "session.arg.flag", Value::as_bool)
    }

    pub(crate) fn count(&self, name: &str) -> Result<Option<u64>, SessionError> {
        self.optional(name, "session.arg.whole", Value::as_u64)
    }

    pub(crate) fn node(&self, name: &str) -> Result<Option<NodeId>, SessionError> {
        Ok(self.count(name)?.map(NodeId))
    }

    pub(crate) fn need_node(&self, name: &str) -> Result<NodeId, SessionError> {
        let node = self.node(name)?;
        self.required(name, node)
    }

    pub(crate) fn need_text(&self, name: &str) -> Result<&'a str, SessionError> {
        let text = self.text(name)?;
        self.required(name, text)
    }

    pub(crate) fn value(&self, name: &str) -> Result<&'a Value, SessionError> {
        self.required(name, self.args.get(name))
    }

    pub(crate) fn object(
        &self,
        name: &str,
    ) -> Result<Option<&'a Map<String, Value>>, SessionError> {
        self.optional(name, "session.arg.object", Value::as_object)
    }

    pub(crate) fn list(&self, name: &str) -> Result<&'a [Value], SessionError> {
        let list = self.optional(name, "session.arg.list", |v| {
            v.as_array().map(Vec::as_slice)
        })?;
        self.required(name, list)
    }

    pub(crate) fn nodes(&self, name: &str) -> Result<Vec<NodeId>, SessionError> {
        let ids = self.optional(name, "session.arg.nodes", |v| {
            v.as_array()?
                .iter()
                .map(|v| v.as_u64().map(NodeId))
                .collect::<Option<Vec<_>>>()
        })?;
        self.required(name, ids)
    }

    pub(crate) fn transform(&self, name: &str) -> Result<Option<[f64; 16]>, SessionError> {
        self.optional(name, "session.arg.transform", |v| {
            let numbers = v
                .as_array()?
                .iter()
                .map(Value::as_f64)
                .collect::<Option<Vec<_>>>()?;
            <[f64; 16]>::try_from(numbers)
                .ok()
                .filter(|m| m.iter().all(|x| x.is_finite()))
        })
    }
}
