use super::*;

#[test]
fn ansi_enabled_only_on_a_terminal_without_no_color() {
    assert!(ansi_enabled(true, None));
    assert!(ansi_enabled(true, Some(OsStr::new(""))));
    assert!(!ansi_enabled(true, Some(OsStr::new("1"))));
    assert!(!ansi_enabled(false, None));
}
