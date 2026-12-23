//! Read-only smoke probe. Avoid collecting personal inventory.
fn main() -> std::io::Result<()> {
    let snapshot = s2c_app_catalog::catalog_snapshot()?;
    let valid = snapshot.apps.iter().all(|app| {
        s2c_app_catalog::aumid_from_target(&app.launch_target) == Some(app.aumid.as_str())
            && !app.display_name.trim().is_empty()
            && !app.package_full_name.is_empty()
    });
    let calculator = snapshot.apps.iter().find(|app| {
        app.family
            .eq_ignore_ascii_case("Microsoft.WindowsCalculator_8wekyb3d8bbwe")
    });
    println!(
        "apps={} issues={} ids_valid={valid} calculator={calculator:?}",
        snapshot.apps.len(),
        snapshot.issues.len()
    );
    if !valid {
        return Err(std::io::Error::other("invalid application identity"));
    }
    Ok(())
}
