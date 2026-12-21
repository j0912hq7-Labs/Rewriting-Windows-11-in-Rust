use super::{Path, shell_command, system, update_uri, virtual_entry};

fn decisions<const OMIT: bool>(args: &[(&str, &str)]) {
    let system = Path::new(r"D:\Windows\System32");
    for &(command, arguments) in args {
        for dir in [r"D:\Windows\System32", r"d:\WINDOWS\syswow64"] {
            let target = Path::new(dir).join(command);
            assert_eq!(
                shell_command(&target, arguments, system),
                OMIT,
                "{target:?} {arguments}"
            );
        }
        for other in [
            r"C:\Windows\System32",
            r"D:\Users\me\Documents",
            r"D:\Windows\System32\Sub",
            r"D:\Windows\SysWOW64.app",
            r"\\fileserver\tools\System32",
        ] {
            assert!(!shell_command(
                &Path::new(other).join(command),
                arguments,
                system
            ));
        }
    }
}

#[test]
fn settings_targets_are_exact_and_independent_of_the_display_language() {
    for uri in [
        "ms-settings:recovery",
        r#""MS-Settings:Recovery#page""#,
        "ms-settings:troubleshoot?source=Start",
        "ms-settings:windowsupdate-history",
        "ms-settings:update",
    ] {
        assert!(update_uri(uri), "{uri}");
        assert!(virtual_entry(uri), "{uri}");
        assert!(shell_command(
            Path::new(r"D:\Windows\explorer.exe"),
            uri,
            Path::new(r"D:\Windows\System32")
        ));
    }
    for value in [
        "ms-settings:appsfeatures-app?Product",
        "ms-settings:optionalfeatures",
        "ms-settings:typing",
        "ms-settings:keyboard",
        "ms-settings:regionlanguage",
        "ms-settings:regionlanguage-adddisplaylanguage",
        "ms-settings:regionlanguage-languageoptions",
        "ms-settings:regionlanguage-setdisplaylanguage",
        "ms-settings:language",
        "ms-settings:backup",
        "ms-settings:signinoptions",
        "ms-settings:deviceencryption",
        "ms-settings:network-status",
        "ms-settings:recovery-example",
        "ms-settings:troubleshooter",
        "ms-settings:update-profile",
        "ms-contact-support://",
        "ms-contact-support://?ActivationType=NetworkDiagnosticsPortal",
        "ms-contact-support://?ActivationType=NetworkDiagnostics&ActivationType=Other",
        "ms-contact-support://?note=ActivationType=NetworkDiagnostics",
        "ms-settings:recovery extra",
        "ms-settings:display?help=ms-settings:recovery",
        "ms-windows-store://downloadsandupdates",
        "https://example.invalid/#ms-settings:troubleshoot",
        r"/select,D:\Users\QA\系统还原.txt",
        r"--search ms-settings:recovery",
        "恢复 疑难解答 reset repair restore",
        r"D:\Windows\System32\sfc.exe",
    ] {
        assert!(!virtual_entry(value), "{value}");
        assert!(!shell_command(
            Path::new(r"D:\Windows\explorer.exe"),
            value,
            Path::new(r"D:\Windows\System32")
        ));
    }
}

#[test]
fn only_dedicated_local_tools_and_exact_actions_are_omitted() {
    decisions::<true>(&[
        ("sfc.exe", "/scannow"),
        ("SFC.EXE", "/verifyonly"),
        ("Dism.exe", "/Online /Cleanup-Image /RestoreHealth"),
        ("dism.exe", "/ScanHealth /online /cleanup-image"),
        ("DISM.exe", "/Online /Cleanup-Image /CheckHealth"),
        ("ReAgentc.exe", "/info"),
        ("ResetEngine.exe", ""),
        ("systemreset.exe", "-factoryreset"),
        ("rstrui.exe", ""),
        ("SystemPropertiesProtection.exe", ""),
        ("recoverydrive.exe", ""),
        ("recdisc.exe", ""),
        ("sdclt.exe", ""),
        ("msdt.exe", "/id NetworkDiagnosticsWeb"),
        ("rundll32.exe", "ndfapi.dll,NdfRunDllDiagnoseIncident"),
        ("rundll32.exe", "shell32.dll,Control_RunDLL sysdm.cpl,,4"),
        ("control.exe", "sysdm.cpl,,4"),
        ("control.exe", r#""sysdm.cpl",,4"#),
        ("control.exe", r"D:\Windows\System32\sysdm.cpl,,4"),
        ("control.exe", "/name Microsoft.Recovery"),
        ("control.exe", r#"/NAME "Microsoft.Troubleshooting""#),
        ("control.exe", "/name Microsoft.BackupAndRestore"),
        ("control.exe", "/name Microsoft.WindowsUpdate"),
        ("control.exe", "/name Microsoft.ActionCenter"),
        ("UsoClient.exe", "StartScan"),
        ("taskmgr.exe", "--argus-updater-check"),
        ("taskmgr.exe", "--argus-verify-update local"),
        ("taskmgr.exe", "--updated"),
    ]);
}

#[test]
fn ordinary_tools_features_languages_and_key_recovery_remain_visible() {
    decisions::<false>(&[
        ("OptionalFeatures.exe", ""),
        ("control.exe", "appwiz.cpl"),
        ("control.exe", "/name Microsoft.ActionCenterOther"),
        ("psr.exe", ""),
        ("control.exe", "intl.cpl"),
        ("control.exe", "ncpa.cpl"),
        ("control.exe", "sysdm.cpl"),
        ("control.exe", "sysdm.cpl,,3"),
        ("control.exe", "sysdm.cpl,,40"),
        ("control.exe", r"D:\Tools\sysdm.cpl,,4"),
        ("control.exe", "/name Microsoft.FileHistory"),
        ("control.exe", "/name Microsoft.RecoveryMock"),
        ("control.exe", "/name Microsoft.BitLockerDriveEncryption"),
        ("Dism.exe", "/Online /Enable-Feature /FeatureName:NetFx3"),
        ("Dism.exe", "/Online /Get-Features"),
        (
            "Dism.exe",
            "/Online /Add-Capability /CapabilityName:Language.Basic",
        ),
        ("Dism.exe", "/Online /Get-Intl"),
        ("Dism.exe", "/Image:Example /Cleanup-Image /RestoreHealth"),
        ("rundll32.exe", "shell32.dll,Control_RunDLL ncpa.cpl"),
        (
            "rundll32.exe",
            r"D:\App\ndfapi.dll,NdfRunDllDiagnoseIncident",
        ),
        ("repair-bde.exe", ""),
        ("reset.exe", "session"),
        ("wsreset.exe", ""),
        ("SystemPropertiesAdvanced.exe", ""),
        ("taskmgr.exe", "/2"),
        ("taskmgr.exe", "--search --updated"),
        ("taskmgr.exe", "--updated-doc"),
        ("notepad.exe", r"C:\Docs\troubleshoot.txt"),
    ]);
}

#[test]
fn shell_namespaces_require_both_the_complete_route_and_specific_leaf() {
    let id = "{9FE63AFD-59CF-4419-9775-ABCC3849F861}";
    for head in [
        "::",
        "shell:::",
        r"shell:ControlPanelFolder\::",
        r"::{26EE0668-A00A-44D7-9371-BEB064C98683}\0\::",
    ] {
        assert!(virtual_entry(&format!("{head}{id}")));
    }
    for head in ["file::", "https://example.invalid/::", r"D:\Anything\::"] {
        assert!(!virtual_entry(&format!("{head}{id}")));
    }
    assert!(!virtual_entry(&format!("shell:::{id}x")));
    assert!(!virtual_entry(
        "shell:::{21EC2020-3AEA-1069-A2DD-08002B30309D}"
    ));
    assert!(!system::tool("DISM.exe"));
    assert!(system::tool("rstrui.exe"));
    assert!(!system::tool("rstrui.exe.txt"));
}

#[test]
fn network_help_only_matches_the_recorded_diagnostic_activation() {
    let target =
        "ms-contact-support://?ActivationType=NetworkDiagnostics&Invoker=ControlPanelSearch";
    assert!(virtual_entry(target));
    assert!(virtual_entry(
        "MS-CONTACT-SUPPORT://?Invoker=ControlPanelSearch&ActivationType=NetworkDiagnostics"
    ));
    assert!(shell_command(
        Path::new(r"D:\Windows\explorer.exe"),
        target,
        Path::new(r"D:\Windows\System32")
    ));
    assert!(!virtual_entry(
        "ms-contact-support://?ActivationType=AppHelp"
    ));
    assert!(!virtual_entry("ms-settings:network-advancedsettings"));
    assert!(!virtual_entry("ms-settings:activation"));
}
