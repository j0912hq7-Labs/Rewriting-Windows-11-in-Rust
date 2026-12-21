//! Exact Windows launcher identities used by the 29716 shell's own catalog.
//! There is no string matching against display titles, translations or queries.
use std::path::Path;

const SYSTEM_TOOLS: &[&str] = &[
    "sfc.exe",
    "rstrui.exe",
    "systempropertiesprotection.exe",
    "recoverydrive.exe",
    "recdisc.exe",
    "reagentc.exe",
    "sdclt.exe",
    "systemreset.exe",
    "resetengine.exe",
    "msdt.exe",
    "wuapp.exe",
    "wuauclt.exe",
    "usoclient.exe",
    "windowsupdateelevatedinstaller.exe",
];

const CONTROL_ITEMS: &[(&str, &str)] = &[
    (
        "Microsoft.Recovery",
        "{9FE63AFD-59CF-4419-9775-ABCC3849F861}",
    ),
    (
        "Microsoft.Troubleshooting",
        "{C58C4893-3BE0-4B45-ABB5-A63E4B8C8651}",
    ),
    (
        "Microsoft.BackupAndRestore",
        "{B98A2BEA-7D42-4558-8BD1-832F41BAC6FD}",
    ),
    (
        "Microsoft.ActionCenter",
        "{BB64F8A7-BEE7-4E1A-AB8D-7D8273F7FDB6}",
    ),
    (
        "Microsoft.WindowsUpdate",
        "{36EEF7DB-88AD-4E81-AD49-0E313F0C35F8}",
    ),
];

/// There can be an executable in each system directory and one stock Tools shortcut.
pub(super) const EXTRA_HITS: usize = 2 * SYSTEM_TOOLS.len() + 1;

pub(super) fn tool(name: &str) -> bool {
    name.as_bytes().get(name.len().saturating_sub(4)) == Some(&b'.')
        && SYSTEM_TOOLS
            .iter()
            .any(|leaf| name.eq_ignore_ascii_case(leaf))
}

/// The contact-support protocol also opens ordinary support. Only the
/// Windows network diagnostics activation from the settings catalog is scoped.
pub(super) fn network_diagnostics(text: &str) -> bool {
    let Some((protocol, args)) = super::unquote(text).split_once('?') else {
        return false;
    };
    if !protocol.eq_ignore_ascii_case("ms-contact-support://") {
        return false;
    }
    let mut found = false;
    for field in args.split('&') {
        if !found && field.eq_ignore_ascii_case("ActivationType=NetworkDiagnostics") {
            found = true;
        } else if !field.eq_ignore_ascii_case("Invoker=ControlPanelSearch") {
            return false;
        }
    }
    found
}

pub(super) fn system_file(path: &Path, system: &Path) -> bool {
    let Some(parent) = path.parent().and_then(Path::to_str) else {
        return false;
    };
    let dir = Path::new(parent.strip_prefix(r"\\?\").unwrap_or(parent));
    let named = |expected: &Path| dir.as_os_str().eq_ignore_ascii_case(expected.as_os_str());
    named(system)
        || system
            .parent()
            .is_some_and(|root| named(&root.join("SysWOW64")))
}

pub(super) fn namespace(text: &str) -> bool {
    let value = super::unquote(text);
    let Some((prefix, clsid)) = value.rsplit_once("::") else {
        return false;
    };
    if !CONTROL_ITEMS
        .iter()
        .any(|(_, id)| clsid.eq_ignore_ascii_case(id))
    {
        return false;
    }
    [
        "",
        "shell:",
        r"shell:ControlPanelFolder\",
        r"::{21EC2020-3AEA-1069-A2DD-08002B30309D}\",
        r"shell:::{21EC2020-3AEA-1069-A2DD-08002B30309D}\",
        r"::{26EE0668-A00A-44D7-9371-BEB064C98683}\0\",
        r"shell:::{26EE0668-A00A-44D7-9371-BEB064C98683}\0\",
    ]
    .iter()
    .any(|p| prefix.eq_ignore_ascii_case(p))
}

fn module(text: &str, leaf: &str, system: &Path) -> bool {
    let name = super::unquote(text);
    name.eq_ignore_ascii_case(leaf)
        || (Path::new(name)
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(leaf))
            && system_file(Path::new(name), system))
}

fn protection_tab(args: &str, system: &Path) -> bool {
    let value = args.trim();
    let Some((lib, suffix)) = value.split_once(',') else {
        return false;
    };
    module(lib, "sysdm.cpl", system)
        && suffix
            .trim()
            .strip_prefix(',')
            .is_some_and(|tab| tab.trim() == "4")
}

pub(super) fn control(args: &str, system: &Path) -> bool {
    let mut words = args.split_ascii_whitespace();
    if words
        .next()
        .is_some_and(|w| w.eq_ignore_ascii_case("/name"))
    {
        return words.next().is_some_and(|name| {
            let item = super::unquote(name);
            item.eq_ignore_ascii_case("Microsoft.BackupAndRestoreCenter")
                || CONTROL_ITEMS
                    .iter()
                    .any(|(key, _)| item.eq_ignore_ascii_case(key))
        });
    }
    protection_tab(args, system) || namespace(args)
}

fn dll_action(args: &str, system: &Path) -> bool {
    let Some((lib, rest)) = args.split_once(',') else {
        return false;
    };
    let mut action = rest.trim_start().splitn(2, char::is_whitespace);
    let verb = action.next().unwrap_or_default();
    if module(lib, "ndfapi.dll", system) {
        return verb.eq_ignore_ascii_case("NdfRunDllDiagnoseIncident");
    }
    module(lib, "shell32.dll", system)
        && ["Control_RunDLL", "Control_RunDLLW"]
            .iter()
            .any(|v| verb.eq_ignore_ascii_case(v))
        && action.next().is_some_and(|a| protection_tab(a, system))
}

fn servicing_repair(args: &str) -> bool {
    let mut online = false;
    let mut cleanup = false;
    let mut repair = false;
    for arg in args.split_ascii_whitespace().map(super::unquote) {
        if arg.eq_ignore_ascii_case("/Online") {
            online = true;
        } else if arg.eq_ignore_ascii_case("/Cleanup-Image") {
            cleanup = true;
        } else if ["/RestoreHealth", "/ScanHealth", "/CheckHealth"]
            .iter()
            .any(|operation| arg.eq_ignore_ascii_case(operation))
        {
            repair = true;
        }
    }
    online && cleanup && repair
}

pub(super) fn action(target: &Path, args: &str, system: &Path) -> bool {
    if !system_file(target, system) {
        return false;
    }
    let Some(name) = target.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    tool(name)
        || (name.eq_ignore_ascii_case("dism.exe") && servicing_repair(args))
        || (name.eq_ignore_ascii_case("control.exe") && control(args, system))
        || (name.eq_ignore_ascii_case("rundll32.exe") && dll_action(args, system))
}

pub(super) fn manager_flag(arg: &str) -> bool {
    [
        "--updated",
        "--argus-updater-check",
        "--argus-verify-update",
        "--argus-compare-version",
    ]
    .iter()
    .any(|flag| arg.eq_ignore_ascii_case(flag))
}
