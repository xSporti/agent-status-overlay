use agent_status_core::shortcut::{create, remove};

#[test]
fn shortcut_is_created_replaced_and_removed() {
    let folder = tempfile::tempdir().unwrap();
    // Characters that a shell would treat specially.
    let base = folder.path().join("Jörg's $HOME & Co");
    std::fs::create_dir(&base).unwrap();
    let (link, icon) = (base.join("agent-status.lnk"), base.join("icon.ico"));
    let exe = base.join("agent-status-overlay.exe");
    std::fs::write(&exe, "").unwrap();

    create(&link, &exe, &icon).unwrap();
    create(&link, &exe, &icon).unwrap();
    assert!(std::fs::metadata(&link).unwrap().len() > 0 && icon.exists());

    assert!(remove(&link, &icon).unwrap());
    assert!(!link.exists() && !icon.exists() && exe.exists());
    assert!(!remove(&link, &icon).unwrap());
}
