//! The English text of the libraries, one file per crate. Text of the program's
//! own interface is registered by `mf-app`.

mod cmd;
mod doc;
mod expr;
mod feat;
mod kernel_geom;
mod kernel_ops;
mod kernel_topo;
mod session;
mod sketch;
mod view;

/// Every table, registered by [`crate::i18n::StringTable::new`].
pub(crate) const ALL: &[&[(&str, &str)]] = &[
    expr::ENGLISH,
    feat::ENGLISH,
    kernel_geom::ENGLISH,
    kernel_topo::ENGLISH,
    kernel_ops::ENGLISH,
    sketch::ENGLISH,
    session::ENGLISH,
    doc::ENGLISH,
    cmd::ENGLISH,
    view::ENGLISH,
];
