//! The English text of the libraries, one file per crate. Text of the program's
//! own interface is registered by `mf-app`.

mod cmd;
mod doc;
mod expr;
mod feat;
mod session;
mod sketch;
mod view;

/// Every table, registered by [`crate::i18n::StringTable::new`].
pub(crate) const ALL: &[&[(&str, &str)]] = &[
    expr::ENGLISH,
    feat::ENGLISH,
    sketch::ENGLISH,
    session::ENGLISH,
    doc::ENGLISH,
    cmd::ENGLISH,
    view::ENGLISH,
];
