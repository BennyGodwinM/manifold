//! OS-specific facts. All platform conditionals live here.

use std::path::PathBuf;

/// The system interface font, where the platform has a known one.
pub fn system_font() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let windir = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
        let path = PathBuf::from(windir).join("Fonts").join("segoeui.ttf");
        path.is_file().then_some(path)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Default folder for the user's settings.
pub fn config_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join(crate::branding::PRODUCT))
}
