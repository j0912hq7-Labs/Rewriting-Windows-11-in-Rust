//! CLI & cross-module entry contract for S2C NTFS ACL, Native Properties Keep-Alive Host,
//! `aclui.dll!EditSecurity` Advanced Security, Super-Admin Take Ownership, Run-as-Administrator,
//! Admin Terminals, and `SG-03` Live Dynamic DPI (`GetDpiForWindow` + `LogPixels`).

pub(crate) use super::{ffi, is_safe_mode, l10n};

#[path = "security_locale.rs"]
mod security_locale;
#[path = "native_props_host.rs"]
pub mod native_props_host;
#[path = "ntfs_acl.rs"]
pub mod ntfs_acl;
#[path = "ntfs_acl_win32_ui.rs"]
pub mod ntfs_acl_win32_ui;

use std::ffi::{OsString, c_void};
use std::io::{Read, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::ptr::{null, null_mut};

use ffi::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, FfiGuid, FreeLibrary, GetDpiForSystem,
    GetLastError, GetProcAddress, HKEY_CURRENT_USER, HWND, LOAD_LIBRARY_SEARCH_SYSTEM32,
    LoadLibraryExW, SHELLEXECUTEINFOW, SW_SHOWNORMAL, ShellExecuteExW, expand_env_strings,
    from_wide_nul, reg_read_dword, wide,
};

pub const WM_DPICHANGED: u32 = 0x02E0;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// ───────────────────────────── SG-03 Live Window / Monitor DPI ─────────────────────────────

/// Returns the real-time effective DPI (`96` / `120` / `144` / ...) for `hwnd`, combining
/// `user32!GetDpiForWindow(hwnd)` with live `HKCU\Control Panel\Desktop\LogPixels` so BOTH
/// `WM_DPICHANGED` (live Display Settings scaling) and `LogPixels` + `WM_SETTINGCHANGE("WindowMetrics")`
/// re-scale all shell surfaces immediately without requiring logoff!
pub fn live_window_dpi(hwnd: HWND) -> i32 {
    let mut win_dpi = 0u32;
    if !hwnd.is_null() {
        let u32_w = wide("user32.dll");
        let hmod =
            unsafe { LoadLibraryExW(u32_w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if !hmod.is_null() {
            let p = unsafe { GetProcAddress(hmod, c"GetDpiForWindow".as_ptr()) };
            if !p.is_null() {
                type GetDpiForWindowFn = unsafe extern "system" fn(HWND) -> u32;
                let f: GetDpiForWindowFn = unsafe { std::mem::transmute(p) };
                win_dpi = unsafe { f(hwnd) };
            }
            unsafe {
                let _ = FreeLibrary(hmod);
            }
        }
    }
    if win_dpi > 0 && win_dpi != 96 {
        return (win_dpi as i32).clamp(96, 480);
    }
    if let Some(lp) = reg_read_dword(HKEY_CURRENT_USER, r"Control Panel\Desktop", "LogPixels")
        && (96..=480).contains(&lp)
    {
        return lp as i32;
    }
    let sys = if win_dpi >= 96 {
        win_dpi
    } else {
        unsafe { GetDpiForSystem() }
    };
    (sys as i32).clamp(96, 480)
}

// ───────────────────────────── Early CLI Dispatcher ─────────────────────────────

fn flag_arg(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a.eq_ignore_ascii_case(flag))
        .and_then(|i| args.get(i + 1))
        .map(|s| s.trim().trim_matches('"').to_owned())
        .filter(|s| !s.is_empty())
}

/// After `--s2c-native-props`: the items come through stdin. A command line is too short for a
/// large selection.
const LISTED: &str = "--listed";

/// Several items for the helper: UTF-16, each path ended by a zero.
fn listed(paths: &[PathBuf]) -> Vec<u8> {
    paths
        .iter()
        .flat_map(|path| path.as_os_str().encode_wide().chain([0]))
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// The items of [`listed`]. One that didn't arrive whole is none.
fn unlisted(bytes: &[u8]) -> Vec<PathBuf> {
    let (units, _) = bytes.as_chunks();
    let units: Vec<u16> = units.iter().map(|&unit| u16::from_le_bytes(unit)).collect();
    units
        .split_inclusive(|&unit| unit == 0)
        .filter_map(|path| path.strip_suffix(&[0]))
        .filter(|path| !path.is_empty())
        .map(|path| OsString::from_wide(path).into())
        .collect()
}

/// The items somebody asks for Windows' properties of.
fn native_props_targets(args: &[String]) -> Option<(Vec<PathBuf>, Option<String>)> {
    if !args.iter().any(|arg| arg == LISTED) {
        return parse_native_props_cli(args).map(|(target, page)| (vec![target.into()], page));
    }
    let mut bytes = Vec::new();
    std::io::stdin().lock().read_to_end(&mut bytes).ok()?;
    Some((unlisted(&bytes), None))
}

fn parse_native_props_cli(args: &[String]) -> Option<(String, Option<String>)> {
    let pos = args
        .iter()
        .position(|a| a.eq_ignore_ascii_case("--s2c-native-props"))?;
    let mut page: Option<String> = None;
    let mut target: Option<String> = None;
    let mut i = pos + 1;
    while i < args.len() {
        let cur = args[i].trim();
        if cur.eq_ignore_ascii_case("--page") {
            if let Some(val) = args.get(i + 1) {
                let clean = val.trim().trim_matches('"').to_owned();
                if !clean.is_empty() {
                    page = Some(clean);
                }
                i += 2;
                continue;
            }
        } else if let Some(rest) = cur.strip_prefix("--page=") {
            let clean = rest.trim().trim_matches('"').to_owned();
            if !clean.is_empty() {
                page = Some(clean);
            }
        } else if !cur.starts_with("--") && target.is_none() {
            let clean = cur.trim_matches('"').to_owned();
            if !clean.is_empty() {
                target = Some(clean);
            }
        }
        i += 1;
    }
    Some((target?, page))
}

/// Early CLI dispatcher invoked from `s2c_shell::try_handle_early_cli` BEFORE `SetExplorerServerMode`
/// and BEFORE GPUI/DirectX initializes.
///
/// Supported flags:
/// - `--s2c-acl-apply <json_path_or_payload>`
/// - `--s2c-ntfs-security "<path>"`
/// - `--s2c-native-props [--page Security] "<path_or_clsid>"`, or `--s2c-native-props --listed`
///   with the items on stdin
/// - `--s2c-advanced-acl "<path>"`
/// - `--s2c-take-ownership "<path>"`
/// - `--s2c-take-ownership-confirmed "<path>"`
/// - `--s2c-admin-cmd "<dir>"`
/// - `--s2c-admin-ps "<dir>"`
/// - `--s2c-runas "<path>"`
pub fn try_handle_cli(args: &[String]) -> Option<ExitCode> {
    // 1. `--s2c-acl-apply <json_file_or_inline>`
    if let Some(spec_arg) = flag_arg(args, "--s2c-acl-apply") {
        let res = ntfs_acl::AclApplyRequest::load_from_arg(&spec_arg)
            .and_then(|req| ntfs_acl::apply_acl_request_elevated_if_needed(&req));
        return Some(match res {
            Ok(touched) => {
                println!("S2C_ACL_APPLY ok=true touched={touched}");
                ExitCode::SUCCESS
            }
            Err(err) => {
                log::error!("s2c-acl-apply failed: {err}");
                println!("S2C_ACL_APPLY ok=false error={err}");
                ExitCode::FAILURE
            }
        });
    }

    // 2. `--s2c-ntfs-security "<path>"`
    if let Some(target) = flag_arg(args, "--s2c-ntfs-security") {
        let rc = ntfs_acl_win32_ui::run_ntfs_security_window(Path::new(&target));
        return Some(if rc == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }

    // 3. `--s2c-native-props [--page Security] "<target>"`
    if args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("--s2c-native-props"))
    {
        if let Some((targets, page)) = native_props_targets(args) {
            let rc = native_props_host::run_native_props_host(&targets, page.as_deref());
            return Some(if rc == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            });
        }
        return Some(ExitCode::FAILURE);
    }

    // 4. `--s2c-advanced-acl "<path>"`
    if let Some(target) = flag_arg(args, "--s2c-advanced-acl") {
        let rc = native_props_host::run_advanced_acl_host(Path::new(&target));
        return Some(if rc == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }

    // 5. `--s2c-take-ownership[-confirmed] "<path>"`
    if let Some(target) = flag_arg(args, "--s2c-take-ownership") {
        return Some(
            match ntfs_acl::execute_take_ownership_cli(Path::new(&target), false) {
                Ok(_) => ExitCode::SUCCESS,
                Err(err) => {
                    log::error!("s2c-take-ownership failed: {err}");
                    // Nobody watches this process: the menu that started it has long been closed.
                    ntfs_acl::tell_takeown_failure(&err);
                    ExitCode::FAILURE
                }
            },
        );
    }
    if let Some(target) = flag_arg(args, "--s2c-take-ownership-confirmed") {
        return Some(
            match ntfs_acl::execute_take_ownership_cli(Path::new(&target), true) {
                Ok(_) => ExitCode::SUCCESS,
                Err(err) => {
                    log::error!("s2c-take-ownership-confirmed failed: {err}");
                    ExitCode::FAILURE
                }
            },
        );
    }

    // 6. `--s2c-admin-cmd "<dir>"` & `--s2c-admin-ps "<dir>"`
    if let Some(dir) = flag_arg(args, "--s2c-admin-cmd") {
        return Some(if open_admin_cmd(Path::new(&dir)).is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    if let Some(dir) = flag_arg(args, "--s2c-admin-ps") {
        return Some(if open_admin_powershell(Path::new(&dir)).is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }

    // 7. `--s2c-runas "<path>"`
    if let Some(target) = flag_arg(args, "--s2c-runas") {
        return Some(if run_as_administrator(Path::new(&target)).is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }

    None
}

// ───────────────────────────── Clean Subprocess Spawners ─────────────────────────────

fn spawn_self_detached(cli_args: &[&str]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("resolve explorer.exe: {e}"))?;
    let mut cmd = Command::new(exe);
    for a in cli_args {
        cmd.arg(a);
    }
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("spawn security helper failed: {e}"))
}

/// Spawns `explorer.exe --s2c-native-props [--page <page>] "<path>"` in an isolated clean
/// (`g_esServerMode == 0`) STA + `SHSetInstanceExplorer` keep-alive host process.
pub fn spawn_native_properties(path: &Path, page: Option<&str>) -> Result<(), String> {
    let clean = ntfs_acl::strip_verbatim_prefix(&path.to_string_lossy());
    spawn_native_properties_target(&clean, page)
}

/// Spawns `explorer.exe --s2c-native-props [--page <page>] "<target>"` for either a filesystem path
/// or a Shell CLSID target (`::{645FF040-5081-101B-9F08-00AA002F954E}`).
pub fn spawn_native_properties_target(raw_target: &str, page: Option<&str>) -> Result<(), String> {
    let trimmed = raw_target.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err("empty properties target".to_owned());
    }
    match page {
        Some(p) if !p.trim().is_empty() => {
            spawn_self_detached(&["--s2c-native-props", "--page", p.trim(), trimmed])
        }
        _ => spawn_self_detached(&["--s2c-native-props", trimmed]),
    }
}

/// Spawns native properties for one or multiple selected paths: one sheet for all of them.
pub fn spawn_native_properties_many(paths: &[PathBuf]) -> Result<(), String> {
    match paths {
        [] => return Err("no path selected for properties".to_owned()),
        [one] => return spawn_native_properties(one, None),
        _ => {}
    }
    let failed = |e: std::io::Error| format!("spawn security helper failed: {e}");
    let mut child = Command::new(std::env::current_exe().map_err(failed)?)
        .args(["--s2c-native-props", LISTED])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    if let Some(mut stdin) = child.stdin.take() {
        let list = listed(paths);
        // A pipe holds a few kilobytes: with more, the caller would wait for the helper's start.
        super::launch::hand_over(move || {
            if let Err(e) = stdin.write_all(&list) {
                log::warn!("s2c-props: the helper did not take the items: {e}");
            }
        });
    }
    Ok(())
}

/// Spawns the standalone 1:1 Argus Win32 NTFS Permissions Management window (`--s2c-ntfs-security`).
pub fn spawn_ntfs_security(path: &Path) -> Result<(), String> {
    let clean = ntfs_acl::strip_verbatim_prefix(&path.to_string_lossy());
    spawn_self_detached(&["--s2c-ntfs-security", &clean])
}

/// Spawns the Windows native `aclui.dll!EditSecurity` Advanced Security dialog (`--s2c-advanced-acl`).
pub fn spawn_advanced_acl(path: &Path) -> Result<(), String> {
    let clean = ntfs_acl::strip_verbatim_prefix(&path.to_string_lossy());
    spawn_self_detached(&["--s2c-advanced-acl", &clean])
}

/// Spawns `--s2c-take-ownership "<path>"` asynchronously with zero console window.
pub fn spawn_take_ownership(path: &Path) -> Result<(), String> {
    let clean = ntfs_acl::strip_verbatim_prefix(&path.to_string_lossy());
    spawn_self_detached(&["--s2c-take-ownership", &clean])
}

// ───────────────────────────── Reliable Run-as-Admin & Admin Terminals ─────────────────────────────

/// Whether [`run_as_administrator`] failed because the user said no: nothing to tell.
pub(super) fn was_cancelled(err: &str) -> bool {
    err == cancelled_text()
}

fn cancelled_text() -> &'static str {
    security_locale::text(l10n::current_lang(), "Administrator launch canceled.")
}

/// Returns `true` when `path` is an executable, script, MSI package, or shortcut
/// (`.exe`, `.cmd`, `.bat`, `.ps1`, `.msi`, `.lnk`) eligible for `"以管理员身份运行"`.
pub fn is_runas_capable_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "exe" | "cmd" | "bat" | "ps1" | "msi" | "lnk"
            )
        })
}

fn shell_execute_runas(file: &str, params: Option<&str>, cwd: Option<&Path>) -> Result<(), String> {
    let verb_w = wide("runas");
    let file_w = wide(file);
    let params_w = params.filter(|s| !s.is_empty()).map(wide);
    let dir_s = cwd.map(|d| ntfs_acl::strip_verbatim_prefix(&d.to_string_lossy()));
    let dir_w = dir_s.as_deref().filter(|s| !s.is_empty()).map(wide);

    let mut sei = SHELLEXECUTEINFOW {
        cb_size: size_of::<SHELLEXECUTEINFOW>() as u32,
        f_mask: 0x0000_0400, // SEE_MASK_FLAG_NO_UI prevents raw "Class not registered" popups
        hwnd: null_mut(),
        lp_verb: verb_w.as_ptr(),
        lp_file: file_w.as_ptr(),
        lp_parameters: params_w.as_ref().map_or(null(), |v| v.as_ptr()),
        lp_directory: dir_w.as_ref().map_or(null(), |v| v.as_ptr()),
        n_show: SW_SHOWNORMAL,
        h_inst_app: null_mut(),
        lp_id_list: null_mut(),
        lp_class: null(),
        hkey_class: null_mut(),
        dw_hot_key: 0,
        h_icon_or_monitor: null_mut(),
        h_process: null_mut(),
    };
    let ok = unsafe { ShellExecuteExW(&mut sei) };
    if ok != 0 {
        Ok(())
    } else {
        // Preserve cancellation as an unsuccessful launch. Avoid presenting
        // a raw API failure, and never retry a denied request.
        // SAFETY: read this thread's last error before making other API calls.
        let code = unsafe { GetLastError() };
        if code == windows::Win32::Foundation::ERROR_CANCELLED.0 {
            Err(cancelled_text().to_owned())
        } else {
            Err(std::io::Error::from_raw_os_error(code as i32).to_string())
        }
    }
}

#[derive(Debug)]
struct ResolvedLnk {
    target: PathBuf,
    arguments: String,
    working_dir: Option<PathBuf>,
}

/// Resolves a `.lnk` shortcut's target path, arguments, and working directory on a dedicated
/// short-lived STA thread so it succeeds reliably even when called from an MTA worker thread.
fn resolve_lnk_target_sta(lnk_path: &Path) -> Option<ResolvedLnk> {
    const CLSID_SHELL_LINK: FfiGuid = FfiGuid {
        data1: 0x0002_1401,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_ISHELL_LINK_W: FfiGuid = FfiGuid {
        data1: 0x0002_14F9,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_IPERSIST_FILE: FfiGuid = FfiGuid {
        data1: 0x0000_010B,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    let p_owned = lnk_path.to_path_buf();
    std::thread::Builder::new()
        .name("s2c-lnk-sta".to_owned())
        .spawn(move || -> Option<ResolvedLnk> {
            let co = unsafe { CoInitializeEx(null_mut(), 0x2 | 0x4) };
            let mut out: Option<ResolvedLnk> = None;
            let mut sl: *mut c_void = null_mut();
            if unsafe { CoCreateInstance(&CLSID_SHELL_LINK, null_mut(), 1, &IID_ISHELL_LINK_W, &mut sl) }
                >= 0
                && !sl.is_null()
            {
                type QiFn =
                    unsafe extern "system" fn(*mut c_void, *const FfiGuid, *mut *mut c_void) -> i32;
                type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
                type PersistLoadFn = unsafe extern "system" fn(*mut c_void, *const u16, u32) -> i32;
                type GetPathFn = unsafe extern "system" fn(
                    *mut c_void,
                    *mut u16,
                    i32,
                    *mut c_void,
                    u32,
                ) -> i32;
                type GetStrFn = unsafe extern "system" fn(*mut c_void, *mut u16, i32) -> i32;

                unsafe {
                    let sl_vtbl = *(sl as *const *const *const c_void);
                    let qi: QiFn = std::mem::transmute(*sl_vtbl.add(0));
                    let sl_rel: ReleaseFn = std::mem::transmute(*sl_vtbl.add(2));
                    let get_path: GetPathFn = std::mem::transmute(*sl_vtbl.add(3));
                    let get_dir: GetStrFn = std::mem::transmute(*sl_vtbl.add(8));
                    let get_args: GetStrFn = std::mem::transmute(*sl_vtbl.add(10));

                    let mut pf: *mut c_void = null_mut();
                    if qi(sl, &IID_IPERSIST_FILE, &mut pf) >= 0 && !pf.is_null() {
                        let pf_vtbl = *(pf as *const *const *const c_void);
                        let pf_rel: ReleaseFn = std::mem::transmute(*pf_vtbl.add(2));
                        let pf_load: PersistLoadFn = std::mem::transmute(*pf_vtbl.add(5));
                        let wp = wide(&ntfs_acl::strip_verbatim_prefix(&p_owned.to_string_lossy()));
                        let loaded = pf_load(pf, wp.as_ptr(), 0) >= 0;
                        let _ = pf_rel(pf);

                        if loaded {
                            let mut tbuf = [0u16; 520];
                            if get_path(sl, tbuf.as_mut_ptr(), tbuf.len() as i32, null_mut(), 0) >= 0
                            {
                                let raw_t = expand_env_strings(
                                    from_wide_nul(&tbuf).trim().trim_matches('"'),
                                );
                                if !raw_t.is_empty() {
                                    let mut abuf = [0u16; 1024];
                                    let args = if get_args(sl, abuf.as_mut_ptr(), abuf.len() as i32)
                                        >= 0
                                    {
                                        from_wide_nul(&abuf).trim().to_owned()
                                    } else {
                                        String::new()
                                    };
                                    let mut dbuf = [0u16; 520];
                                    let wdir = if get_dir(sl, dbuf.as_mut_ptr(), dbuf.len() as i32)
                                        >= 0
                                    {
                                        let d = expand_env_strings(from_wide_nul(&dbuf).trim());
                                        (!d.is_empty()).then(|| PathBuf::from(d))
                                    } else {
                                        None
                                    };
                                    out = Some(ResolvedLnk {
                                        target: PathBuf::from(raw_t),
                                        arguments: args,
                                        working_dir: wdir,
                                    });
                                }
                            }
                        }
                    }
                    let _ = sl_rel(sl);
                }
            }
            if co == 0 || co == 1 {
                unsafe {
                    CoUninitialize();
                }
            }
            out
        })
        .ok()
        .and_then(|j| j.join().ok())
        .flatten()
}

/// Elevates `.exe`, `.cmd`, `.bat`, `.ps1`, `.msi`, and `.lnk` targets reliably with ZERO
/// `"没有注册类"` (`Class not registered`) errors.
pub fn run_as_administrator(path: &Path) -> Result<(), String> {
    let clean_str = ntfs_acl::strip_verbatim_prefix(&path.to_string_lossy());
    let clean_path = Path::new(&clean_str);
    let ext = clean_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let parent_dir = clean_path.parent();

    match ext.as_str() {
        "msi" => {
            let params = format!("/i \"{clean_str}\"");
            shell_execute_runas(r"C:\Windows\System32\msiexec.exe", Some(&params), parent_dir)
        }
        "ps1" => {
            let ps_exe = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
            if Path::new(ps_exe).exists() {
                let params = format!("-NoExit -ExecutionPolicy Bypass -File \"{clean_str}\"");
                shell_execute_runas(ps_exe, Some(&params), parent_dir)
            } else {
                let params = format!("/k echo PowerShell not installed & dir \"{clean_str}\"");
                shell_execute_runas(r"C:\Windows\System32\cmd.exe", Some(&params), parent_dir)
            }
        }
        "cmd" | "bat" => {
            let params = format!("/c \"\"{clean_str}\"\"");
            shell_execute_runas(r"C:\Windows\System32\cmd.exe", Some(&params), parent_dir)
        }
        "lnk" => {
            if let Some(resolved) = resolve_lnk_target_sta(clean_path) {
                let t_ext = resolved
                    .target
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let cwd = resolved
                    .working_dir
                    .as_deref()
                    .or_else(|| resolved.target.parent())
                    .or(parent_dir);
                let t_str = resolved.target.to_string_lossy();
                match t_ext.as_str() {
                    "msi" => {
                        let params = if resolved.arguments.is_empty() {
                            format!("/i \"{t_str}\"")
                        } else {
                            format!("/i \"{t_str}\" {}", resolved.arguments)
                        };
                        return shell_execute_runas(
                            r"C:\Windows\System32\msiexec.exe",
                            Some(&params),
                            cwd,
                        );
                    }
                    "ps1" => {
                        let ps_exe = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
                        if Path::new(ps_exe).exists() {
                            let params = if resolved.arguments.is_empty() {
                                format!("-NoExit -ExecutionPolicy Bypass -File \"{t_str}\"")
                            } else {
                                format!(
                                    "-NoExit -ExecutionPolicy Bypass -File \"{t_str}\" {}",
                                    resolved.arguments
                                )
                            };
                            return shell_execute_runas(ps_exe, Some(&params), cwd);
                        }
                    }
                    "cmd" | "bat" => {
                        let params = if resolved.arguments.is_empty() {
                            format!("/c \"\"{t_str}\"\"")
                        } else {
                            format!("/c \"\"{t_str}\" {}\"", resolved.arguments)
                        };
                        return shell_execute_runas(
                            r"C:\Windows\System32\cmd.exe",
                            Some(&params),
                            cwd,
                        );
                    }
                    "exe" => {
                        return shell_execute_runas(
                            &t_str,
                            (!resolved.arguments.is_empty()).then_some(resolved.arguments.as_str()),
                            cwd,
                        );
                    }
                    _ => {}
                }
            }
            shell_execute_runas(&clean_str, None, parent_dir)
        }
        _ => shell_execute_runas(&clean_str, None, parent_dir),
    }
}

/// Opens an elevated Administrator `cmd.exe` rooted at `dir`.
pub fn open_admin_cmd(dir: &Path) -> Result<(), String> {
    let clean = ntfs_acl::strip_verbatim_prefix(&dir.to_string_lossy());
    let params = format!("/k cd /d \"{clean}\"");
    shell_execute_runas(
        r"C:\Windows\System32\cmd.exe",
        Some(&params),
        Some(Path::new(&clean)),
    )
}

/// Opens an elevated Administrator `powershell.exe` rooted at `dir` (falling back to elevated
/// `cmd.exe` if PowerShell was trimmed and not re-added).
pub fn open_admin_powershell(dir: &Path) -> Result<(), String> {
    let clean = ntfs_acl::strip_verbatim_prefix(&dir.to_string_lossy());
    let ps_exe = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
    if Path::new(ps_exe).exists() {
        let escaped = clean.replace('\'', "''");
        let params = format!("-NoExit -Command \"Set-Location -LiteralPath '{escaped}'\"");
        shell_execute_runas(ps_exe, Some(&params), Some(Path::new(&clean)))
    } else {
        open_admin_cmd(dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parser_extracts_native_props_target_and_optional_page_in_any_order() {
        let a1: Vec<String> = vec![
            "explorer.exe".into(),
            "--s2c-native-props".into(),
            "--page".into(),
            "Security".into(),
            r"C:\Users\Public\ntfs_acl_lab".into(),
        ];
        assert_eq!(
            parse_native_props_cli(&a1),
            Some((
                r"C:\Users\Public\ntfs_acl_lab".into(),
                Some("Security".into())
            ))
        );

        let a2: Vec<String> = vec![
            "explorer.exe".into(),
            "--s2c-native-props".into(),
            r"C:\Users\Administrator".into(),
        ];
        assert_eq!(
            parse_native_props_cli(&a2),
            Some((r"C:\Users\Administrator".into(), None))
        );

        let a3: Vec<String> = vec![
            "explorer.exe".into(),
            "--s2c-native-props".into(),
            "::{645FF040-5081-101B-9F08-00AA002F954E}".into(),
        ];
        assert_eq!(
            parse_native_props_cli(&a3),
            Some(("::{645FF040-5081-101B-9F08-00AA002F954E}".into(), None))
        );
    }

    #[test]
    fn runas_capability_recognizes_all_six_executable_and_package_extensions() {
        for ok in [
            "a.exe", "b.EXE", "c.cmd", "d.bat", "e.ps1", "f.msi", "g.lnk",
        ] {
            assert!(is_runas_capable_path(Path::new(ok)), "{ok}");
        }
        for nope in ["readme.txt", "photo.png", "archive.zip", "library.dll"] {
            assert!(!is_runas_capable_path(Path::new(nope)), "{nope}");
        }
    }

    #[test]
    fn live_dpi_and_sg05_long_path_fallback_listing_work_end_to_end() {
        let dpi = live_window_dpi(null_mut());
        assert!((96..=480).contains(&dpi), "invalid live dpi: {dpi}");

        let tmp = tempfile::tempdir().expect("tempdir");
        let seg = "中文超长路径权限与浏览器测试目录_SG05_Segment_0123456789";
        let mut deep = tmp.path().to_path_buf();
        while deep.to_string_lossy().encode_utf16().count() < 262 {
            deep.push(seg);
        }
        let deep_long = PathBuf::from(ntfs_acl::to_win32_long_path(&deep));
        std::fs::create_dir_all(&deep_long).expect("create >=260-char directory");
        let leaf_file = deep.join("payload_深层文件.cmd");
        let leaf_long = PathBuf::from(ntfs_acl::to_win32_long_path(&leaf_file));
        std::fs::write(&leaf_long, b"@echo off\r\necho ok\r\n").expect("write >=260-char file");

        // Fallback Win32 Explorer lists >=260-char Chinese folder cleanly
        let rows = super::super::fallback_explorer::list_directory_rows(&deep)
            .expect("list >=260-char directory");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "payload_深层文件.cmd");

        // NTFS ACL reader reads >=260-char Chinese file security descriptor cleanly
        let snap = ntfs_acl::read_ntfs_security(&leaf_file).expect("read_ntfs_security >=260-char");
        assert!(!snap.owner_sid.is_empty());
        assert!(!snap.principals.is_empty());
    }

    /// A selection of any size, with names no text can hold.
    #[test]
    fn every_selected_item_reaches_the_properties_helper() {
        let odd = OsString::from_wide(&[0x44, 0x3a, 0x5c, 0xd800, 0x61]);
        let mut paths: Vec<PathBuf> = (0..5000)
            .map(|i| format!(r"C:\Users\用户\Desktop\文件 {i}.txt").into())
            .collect();
        paths.push(odd.into());
        let list = listed(&paths);
        assert_eq!(unlisted(&list), paths);
        // The shell ended while it wrote: the item cut in two is left out.
        paths.pop();
        assert_eq!(unlisted(&list[..list.len() - 3]), paths);
        assert!(unlisted(&[]).is_empty());
    }
}
