//! Product identity: name and logo.

/// PNG bytes of the application icon (window and task bar).
pub const ICON_PNG: &[u8] = include_bytes!("../../../assets/logo/manifold-256.png");

/// Product name shown in the window and top bar.
pub const PRODUCT: &str = "Manifold";
