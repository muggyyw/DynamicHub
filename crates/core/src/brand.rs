//! The only place that knows what the product is called. The installer reads the
//! same values from `assets/brand.nsh`.
pub const PRODUCT: &str = "Dynamic Hub";
/// Used for folders, registry values, window classes and the single-instance lock.
pub const ID: &str = "DynamicHub";
pub const PUBLISHER: &str = "muggyyw";
pub const SUPPORT_URL: &str = "https://github.com/muggyyw/DynamicHub";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    #[test]
    fn installer_uses_the_same_names() {
        let nsh = include_str!("../../../assets/brand.nsh");
        for (k, v) in [("PRODUCT", super::PRODUCT), ("ID", super::ID), ("PUBLISHER", super::PUBLISHER), ("SUPPORT_URL", super::SUPPORT_URL)] {
            assert!(nsh.contains(&format!("!define {k} \"{v}\"")), "{k}");
        }
    }

    #[test]
    fn installer_script_is_marked_as_utf8() {
        // Without the mark, makensis on Windows reads it in the system code page
        // and every Turkish letter breaks.
        assert!(include_bytes!("../../../installer/hub.nsi").starts_with(b"\xEF\xBB\xBF"));
    }
}
