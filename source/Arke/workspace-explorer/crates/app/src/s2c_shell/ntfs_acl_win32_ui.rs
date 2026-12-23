//! Pure-Win32 1:1 Argus Dark/Light Standalone NTFS Permissions Management Window
//! (`C:\Windows\explorer.exe --s2c-ntfs-security "<path>"`).
//!
//! Zero DirectX / Zero GPUI dependency — works identically in Normal Mode, Safe Mode
//! (`SM_CLEANBOOT != 0`), and Zero-GPU machines, with live `GetDpiForWindow` + `WM_DPICHANGED`
//! scaling and 1:1 Argus `ThemeTokens` (`#202020` / `#282828` / `#4CC2FF`).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use s2c_ipc_contract::ThemeTokens;

use super::ffi::{
    BeginPaint, BitBlt, CS_DBLCLKS, CSIDL_DRIVES, CreateCompatibleBitmap, CreateCompatibleDC,
    CreatePen, CreateSolidBrush, CreateWindowExW, DI_NORMAL, DT_CENTER, DT_LEFT, DT_RIGHT,
    DefWindowProcW, DeleteDC, DeleteObject, DestroyIcon, DestroyWindow, DispatchMessageW,
    DrawIconEx, EndPaint, FW_BOLD, FW_MEDIUM, FW_NORMAL, FW_SEMIBOLD, FillRect, GetClientRect,
    GetMessageW, GetModuleHandleW, HICON, HWND, InvalidateRect, LPARAM, LRESULT, LineTo,
    LoadCursorW, MSG, MoveToEx, PAINTSTRUCT, PS_SOLID, PostQuitMessage, RECT, RegisterClassExW,
    SPI_GETWORKAREA, SRCCOPY, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOZORDER, SelectObject, SetBkMode,
    SetForegroundWindow, SetWindowPos, ShowWindow, SystemParametersInfoW, TRANSPARENT,
    TranslateMessage, UpdateWindow, VK_DOWN, VK_ESCAPE, VK_F5, VK_UP, WM_CLOSE, WM_DESTROY,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSELEAVE, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_PAINT, WM_SETTINGCHANGE, WNDCLASSEXW, WPARAM, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
    WS_EX_APPWINDOW, current_username, draw_text_line, fill_round_rect, get_csidl_icon,
    get_path_icon, is_light_apps_theme, make_argus_font, set_window_dark_and_round,
    track_mouse_leave, wide,
};
use super::l10n::{self, ShellLang};
use super::security_locale::text as security_text;
use super::ntfs_acl::{
    self, AccessKind, InheritanceMode, MASK_MODIFY, MASK_READ_EXECUTE, NtfsPrincipalRow,
    NtfsSecuritySnapshot, StdPerm, has_special_permissions, summarize_mask, summarize_scope,
    toggle_std_perm_mask,
};

const WS_OVERLAPPEDWINDOW_FIXED: u32 = 0x00CF_0000; // WS_OVERLAPPEDWINDOW
const WM_DPICHANGED: u32 = 0x02E0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HitId {
    TakeOwnership,
    SetOwnerAdmins,
    SetOwnerCurrentUser,
    SetInheritance(InheritanceMode),
    SelectPrincipal(usize),
    AddPresetPrincipal(u8),
    TogglePrincipalAccessKind,
    RemovePrincipal,
    ReloadSnapshot,
    TogglePermAllow(StdPerm),
    TogglePermDeny(StdPerm),
    ToggleRecursive,
    OpenNativeSecurityTab,
    OpenAdvancedAclui,
    ApplyNow,
    OkAndClose,
    CloseWindow,
}

struct UiState {
    hwnd: HWND,
    dpi: i32,
    is_dark: bool,
    tokens: ThemeTokens,
    target_path: PathBuf,
    target_icon: HICON,
    snapshot: Option<NtfsSecuritySnapshot>,
    /// What stands on the disk, as `snapshot` was before anybody changed it here.
    saved: Option<NtfsSecuritySnapshot>,
    owner_override: Option<String>,
    selected_idx: usize,
    scroll_idx: usize,
    recursive: bool,
    status_msg: Option<(bool, String)>,
    hits: Vec<(RECT, HitId)>,
    hover: Option<usize>,
}

impl Drop for UiState {
    fn drop(&mut self) {
        if !self.target_icon.is_null() {
            unsafe {
                let _ = DestroyIcon(self.target_icon);
            }
        }
    }
}

thread_local! {
    static NTFS_UI: RefCell<Option<UiState>> = const { RefCell::new(None) };
}

fn s(dpi: i32, dip: i32) -> i32 {
    (dip * dpi + 48) / 96
}

impl UiState {
    fn reload(&mut self) {
        match ntfs_acl::read_ntfs_security(&self.target_path) {
            Ok(snap) => {
                if self.selected_idx >= snap.principals.len() {
                    self.selected_idx = 0;
                }
                self.saved = Some(snap.clone());
                self.snapshot = Some(snap);
                self.owner_override = None;
                // Once is enough: the next change is not meant for everything below as well.
                self.recursive = false;
            }
            Err(e) => {
                self.status_msg = Some((false, e));
            }
        }
    }

    /// Whether there is anything to apply.
    fn has_changes(&self) -> bool {
        let (Some(now), Some(saved)) = (self.snapshot.as_ref(), self.saved.as_ref()) else {
            return false;
        };
        now.list_differs_from(saved)
            || self.owner_override.is_some()
            || (now.is_dir && self.recursive)
    }

    /// Asks for `account` as the owner; nothing is to be done when it is the owner already.
    fn set_owner(&mut self, account: String) {
        let sid = ntfs_acl::resolve_principal_sid(&account)
            .ok()
            .and_then(|sid| ntfs_acl::sid_bytes_to_string(&sid));
        let owns = |s: &NtfsSecuritySnapshot| sid.as_deref() == Some(s.owner_sid.as_str());
        self.owner_override = (!self.saved.as_ref().is_some_and(owns)).then_some(account);
    }

    fn add_preset_principal(&mut self, preset: u8) {
        let Some(snap) = self.snapshot.as_mut() else {
            return;
        };
        let (sid, label, default_mask) = match preset {
            0 => ("S-1-5-32-545", r"BUILTIN\Users", MASK_MODIFY),
            1 => ("S-1-1-0", "Everyone", MASK_READ_EXECUTE),
            2 => (
                "S-1-5-11",
                r"NT AUTHORITY\Authenticated Users",
                MASK_MODIFY,
            ),
            _ => (
                "S-1-5-32-544",
                r"BUILTIN\Administrators",
                ntfs_acl::MASK_FULL_CONTROL,
            ),
        };
        if let Some(pos) = snap
            .principals
            .iter()
            .position(|p| p.sid.eq_ignore_ascii_case(sid) && !p.is_inherited)
        {
            self.selected_idx = pos;
            return;
        }
        let friendly = ntfs_acl::resolve_principal_sid(sid)
            .ok()
            .map(|mut b| ntfs_acl::psid_to_friendly_name(b.as_mut_ptr().cast()))
            .unwrap_or_else(|| label.to_owned());
        snap.principals.push(NtfsPrincipalRow {
            sid: sid.to_owned(),
            display_name: friendly,
            access_kind: AccessKind::Allow,
            mask: default_mask,
            inherit_flags: if snap.is_dir {
                ntfs_acl::DEFAULT_DIR_INHERIT_FLAGS
            } else {
                0
            },
            is_inherited: false,
            stored: None,
        });
        self.selected_idx = snap.principals.len() - 1;
    }

    /// The selected entry, ready to be changed. `None` for one that can only stay or go.
    fn ensure_editable_selected(&mut self) -> Option<(&mut NtfsPrincipalRow, bool)> {
        let snap = self.snapshot.as_mut()?;
        let is_dir = snap.is_dir;
        let idx = self.selected_idx;
        if !snap
            .principals
            .get(idx)
            .is_some_and(NtfsPrincipalRow::is_editable)
        {
            return None;
        }
        snap.own_entry(idx);
        Some((&mut snap.principals[idx], is_dir))
    }

    /// Selects the next entry that is shown, `down` or up.
    fn step_selection(&mut self, down: bool) {
        let Some(snap) = self.snapshot.as_ref() else {
            return;
        };
        let shown = |i: &usize| snap.principals.get(*i).is_some_and(|row| snap.keeps(row));
        let next = if down {
            (self.selected_idx + 1..snap.principals.len()).find(shown)
        } else {
            (0..self.selected_idx).rev().find(shown)
        };
        self.selected_idx = next.unwrap_or(self.selected_idx);
    }

    fn apply_changes(&mut self) -> bool {
        let (Some(snap), Some(saved)) = (self.snapshot.as_ref(), self.saved.as_ref()) else {
            return false;
        };
        let req = snap.to_apply_request(saved, self.owner_override.clone(), self.recursive);
        match ntfs_acl::apply_acl_request_elevated_if_needed(&req) {
            Ok(_) => {
                let lang = l10n::current_lang();
                self.reload();
                self.status_msg = Some((
                    true,
                    security_text(lang, "NTFS permissions applied successfully.").to_owned(),
                ));
                true
            }
            Err(err) => {
                self.status_msg = Some((false, err));
                false
            }
        }
    }

    fn invalidate(&self) {
        if !self.hwnd.is_null() {
            unsafe {
                let _ = InvalidateRect(self.hwnd, null(), 0);
            }
        }
    }
}

fn perm_label(perm: StdPerm, lang: ShellLang) -> &'static str {
    let key = match perm {
        StdPerm::FullControl => "Full control",
        StdPerm::Modify => "Modify",
        StdPerm::ReadAndExecute => "Read & execute",
        StdPerm::ListFolderContents => "List folder contents",
        StdPerm::Read => "Read",
        StdPerm::Write => "Write",
    };
    security_text(lang, key)
}

#[allow(clippy::too_many_lines)]
fn paint_window(hwnd: HWND) {
    NTFS_UI.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(st) = borrow.as_mut() else {
            return;
        };

        let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        if hdc.is_null() {
            return;
        }
        let mut crc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut crc);
        }
        let w = crc.right.max(320);
        let h = crc.bottom.max(240);

        let mem_dc = unsafe { CreateCompatibleDC(hdc) };
        let bmp = unsafe { CreateCompatibleBitmap(hdc, w, h) };
        let old_bmp = unsafe { SelectObject(mem_dc, bmp) };
        unsafe {
            let _ = SetBkMode(mem_dc, TRANSPARENT);
        }

        let dpi = st.dpi;
        let t = st.tokens;
        let lang = l10n::current_lang();

        let cr_bg = ThemeTokens::to_colorref(t.paper);
        let cr_card = ThemeTokens::to_colorref(t.card);
        let cr_wash = ThemeTokens::to_colorref(t.wash);
        let cr_wash_strong = ThemeTokens::to_colorref(t.wash_strong);
        let cr_line = ThemeTokens::to_colorref(t.line);
        let cr_line_strong = ThemeTokens::to_colorref(t.line_strong);
        let cr_ink = ThemeTokens::to_colorref(t.ink);
        let cr_ink2 = ThemeTokens::to_colorref(t.ink2);
        let cr_accent = ThemeTokens::to_colorref(t.accent);
        let cr_ok = ThemeTokens::to_colorref(0x3CCB7F);
        let cr_danger = ThemeTokens::to_colorref(0xFF6B6B);
        let cr_on_accent = if st.is_dark {
            0x0014_1414
        } else {
            0x00FF_FFFF
        };

        let f_title = make_argus_font(s(dpi, 15), FW_BOLD);
        let f_sec = make_argus_font(s(dpi, 12), FW_SEMIBOLD);
        let f_ui = make_argus_font(s(dpi, 13), FW_NORMAL);
        let f_med = make_argus_font(s(dpi, 12), FW_MEDIUM);
        let f_sub = make_argus_font(s(dpi, 11), FW_NORMAL);

        unsafe {
            let br = CreateSolidBrush(cr_bg);
            let _ = FillRect(mem_dc, &crc, br);
            let _ = DeleteObject(br);
        }
        st.hits.clear();

        let pad = s(dpi, 14);
        let rad = s(dpi, 8);
        let btn_rad = s(dpi, 6);
        let cur_hover = st.hover;

        let push_btn = |hits: &mut Vec<(RECT, HitId)>,
                        rc: RECT,
                        label: &str,
                        hit: HitId,
                        primary: bool,
                        active: bool| {
            let id = hits.len();
            hits.push((rc, hit));
            let hovered = cur_hover == Some(id);
            let (fill, border, fg) = if primary {
                (cr_accent, cr_accent, cr_on_accent)
            } else if active {
                (cr_wash_strong, cr_accent, cr_accent)
            } else if hovered {
                (cr_wash_strong, cr_line_strong, cr_ink)
            } else {
                (cr_card, cr_line, cr_ink)
            };
            fill_round_rect(mem_dc, rc, btn_rad, fill, Some(border));
            draw_text_line(mem_dc, label, rc, fg, f_med, DT_CENTER);
        };

        // ─── 1. Hero Header Card ───
        let hero_rc = RECT {
            left: pad,
            top: s(dpi, 12),
            right: w - pad,
            bottom: s(dpi, 74),
        };
        fill_round_rect(mem_dc, hero_rc, rad, cr_card, Some(cr_line));
        let ico_sz = s(dpi, 36);
        if !st.target_icon.is_null() {
            unsafe {
                let _ = DrawIconEx(
                    mem_dc,
                    hero_rc.left + s(dpi, 14),
                    hero_rc.top + (hero_rc.height() - ico_sz) / 2,
                    st.target_icon,
                    ico_sz,
                    ico_sz,
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
            }
        }
        let leaf = st
            .target_path
            .file_name()
            .map_or_else(
                || st.target_path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
        let take_w = s(dpi, 168);
        let take_rc = RECT {
            left: (hero_rc.right - take_w - s(dpi, 12)).max(hero_rc.left + s(dpi, 200)),
            top: hero_rc.top + s(dpi, 15),
            right: hero_rc.right - s(dpi, 12),
            bottom: hero_rc.bottom - s(dpi, 15),
        };
        push_btn(
            &mut st.hits,
            take_rc,
            l10n::tr("sec.take_ownership"),
            HitId::TakeOwnership,
            false,
            false,
        );

        draw_text_line(
            mem_dc,
            &leaf,
            RECT {
                left: hero_rc.left + ico_sz + s(dpi, 26),
                top: hero_rc.top + s(dpi, 10),
                right: take_rc.left - s(dpi, 10),
                bottom: hero_rc.top + s(dpi, 34),
            },
            cr_ink,
            f_title,
            DT_LEFT,
        );
        draw_text_line(
            mem_dc,
            &st.target_path.display().to_string(),
            RECT {
                left: hero_rc.left + ico_sz + s(dpi, 26),
                top: hero_rc.top + s(dpi, 34),
                right: take_rc.left - s(dpi, 10),
                bottom: hero_rc.bottom - s(dpi, 8),
            },
            cr_ink2,
            f_sub,
            DT_LEFT,
        );

        // ─── 2. Owner & Inheritance Card ───
        let own_rc = RECT {
            left: pad,
            top: hero_rc.bottom + s(dpi, 10),
            right: w - pad,
            bottom: hero_rc.bottom + s(dpi, 92),
        };
        fill_round_rect(mem_dc, own_rc, rad, cr_card, Some(cr_line));

        let owner_shown = st
            .owner_override
            .clone()
            .or_else(|| st.snapshot.as_ref().map(|s| s.owner_display.clone()))
            .unwrap_or_else(|| "-".to_owned());
        let owner_lbl = format!("{}  {owner_shown}", security_text(lang, "Owner"));
        let b_own_usr = RECT {
            left: own_rc.right - s(dpi, 122),
            top: own_rc.top + s(dpi, 8),
            right: own_rc.right - s(dpi, 12),
            bottom: own_rc.top + s(dpi, 34),
        };
        let b_own_adm = RECT {
            left: b_own_usr.left - s(dpi, 150),
            top: own_rc.top + s(dpi, 8),
            right: b_own_usr.left - s(dpi, 8),
            bottom: own_rc.top + s(dpi, 34),
        };
        push_btn(
            &mut st.hits,
            b_own_adm,
            security_text(lang, "Set Administrators"),
            HitId::SetOwnerAdmins,
            false,
            st.owner_override.as_deref() == Some("S-1-5-32-544"),
        );
        push_btn(
            &mut st.hits,
            b_own_usr,
            security_text(lang, "Set Current User"),
            HitId::SetOwnerCurrentUser,
            false,
            false,
        );
        draw_text_line(
            mem_dc,
            &owner_lbl,
            RECT {
                left: own_rc.left + s(dpi, 14),
                top: own_rc.top + s(dpi, 8),
                right: b_own_adm.left - s(dpi, 10),
                bottom: own_rc.top + s(dpi, 34),
            },
            cr_ink,
            f_ui,
            DT_LEFT,
        );

        unsafe {
            let pen = CreatePen(PS_SOLID, 1, cr_line);
            let old_p = SelectObject(mem_dc, pen);
            let _ = MoveToEx(mem_dc, own_rc.left + s(dpi, 12), own_rc.top + s(dpi, 41), null_mut());
            let _ = LineTo(mem_dc, own_rc.right - s(dpi, 12), own_rc.top + s(dpi, 41));
            let _ = SelectObject(mem_dc, old_p);
            let _ = DeleteObject(pen);
        }

        let cur_inh = st
            .snapshot
            .as_ref()
            .map_or(InheritanceMode::Enable, |s| s.inheritance_mode);
        draw_text_line(
            mem_dc,
            security_text(lang, "Inheritance:"),
            RECT {
                left: own_rc.left + s(dpi, 14),
                top: own_rc.top + s(dpi, 48),
                right: own_rc.left + s(dpi, 110),
                bottom: own_rc.bottom - s(dpi, 8),
            },
            cr_ink2,
            f_med,
            DT_LEFT,
        );

        let inh_specs = [
            (
                InheritanceMode::Enable,
                security_text(lang, "Enable"),
                118,
            ),
            (
                InheritanceMode::DisableKeep,
                security_text(lang, "Disable & Convert"),
                156,
            ),
            (
                InheritanceMode::DisableRemove,
                security_text(lang, "Disable & Remove"),
                142,
            ),
        ];
        let mut ix = own_rc.left + s(dpi, 110);
        for (mode, txt, w_dip) in inh_specs {
            let bw = s(dpi, w_dip);
            let rc = RECT {
                left: ix,
                top: own_rc.top + s(dpi, 48),
                right: ix + bw,
                bottom: own_rc.bottom - s(dpi, 8),
            };
            push_btn(
            &mut st.hits,
                rc,
                txt,
                HitId::SetInheritance(mode),
                false,
                cur_inh == mode,
            );
            ix += bw + s(dpi, 8);
        }

        // ─── 3. Two-Column Main Body: Left = Principals List, Right = 6-Permission Matrix ───
        let footer_h = s(dpi, 86);
        let body_top = own_rc.bottom + s(dpi, 10);
        let body_bot = (h - footer_h - s(dpi, 8)).max(body_top + s(dpi, 180));
        let split_x = pad + ((w - pad * 2) * 46) / 100;

        let left_rc = RECT {
            left: pad,
            top: body_top,
            right: split_x - s(dpi, 5),
            bottom: body_bot,
        };
        let right_rc = RECT {
            left: split_x + s(dpi, 5),
            top: body_top,
            right: w - pad,
            bottom: body_bot,
        };
        fill_round_rect(mem_dc, left_rc, rad, cr_card, Some(cr_line));
        fill_round_rect(mem_dc, right_rc, rad, cr_card, Some(cr_line));

        // Left Header
        draw_text_line(
            mem_dc,
            security_text(lang, "Groups or user names"),
            RECT {
                left: left_rc.left + s(dpi, 12),
                top: left_rc.top + s(dpi, 8),
                right: left_rc.right - s(dpi, 76),
                bottom: left_rc.top + s(dpi, 30),
            },
            cr_ink2,
            f_sec,
            DT_LEFT,
        );
        push_btn(
            &mut st.hits,
            RECT {
                left: left_rc.right - s(dpi, 68),
                top: left_rc.top + s(dpi, 6),
                right: left_rc.right - s(dpi, 10),
                bottom: left_rc.top + s(dpi, 30),
            },
            security_text(lang, "Reload"),
            HitId::ReloadSnapshot,
            false,
            false,
        );

        let list_top = left_rc.top + s(dpi, 34);
        let list_bot = (left_rc.bottom - s(dpi, 68)).max(list_top + s(dpi, 40));
        let row_h = s(dpi, 38);
        let max_vis = ((list_bot - list_top) / row_h.max(1)).max(1) as usize;

        let is_dir = st.snapshot.as_ref().is_some_and(|s| s.is_dir);
        let inherits = cur_inh == InheritanceMode::Enable;
        // The rows with their places in the list; those that go with "remove" are not shown any more.
        let principals_clone: Vec<(usize, NtfsPrincipalRow)> =
            st.snapshot.as_ref().map_or_else(Vec::new, |s| {
                s.principals
                    .iter()
                    .cloned()
                    .enumerate()
                    .filter(|(_, row)| s.keeps(row))
                    .collect()
            });
        let max_scroll = principals_clone.len().saturating_sub(max_vis);
        if st.scroll_idx > max_scroll {
            st.scroll_idx = max_scroll;
        }
        let scroll = st.scroll_idx;
        let sel_idx = st.selected_idx;

        for (slot, (idx, row)) in principals_clone
            .iter()
            .enumerate()
            .skip(scroll)
            .take(max_vis)
        {
            let idx = *idx;
            let ry = list_top + ((slot - scroll) as i32) * row_h;
            let rrc = RECT {
                left: left_rc.left + s(dpi, 8),
                top: ry,
                right: left_rc.right - s(dpi, 8),
                bottom: ry + row_h - s(dpi, 3),
            };
            let hit_i = st.hits.len();
            st.hits.push((rrc, HitId::SelectPrincipal(idx)));
            let selected = idx == sel_idx;
            let hovered = st.hover == Some(hit_i);
            if selected {
                fill_round_rect(mem_dc, rrc, btn_rad, cr_wash_strong, Some(cr_accent));
                let pill = RECT {
                    left: rrc.left + s(dpi, 2),
                    top: rrc.top + s(dpi, 7),
                    right: rrc.left + s(dpi, 5),
                    bottom: rrc.bottom - s(dpi, 7),
                };
                fill_round_rect(mem_dc, pill, s(dpi, 2), cr_accent, None);
            } else if hovered {
                fill_round_rect(mem_dc, rrc, btn_rad, cr_wash, None);
            }

            draw_text_line(
                mem_dc,
                &row.display_name,
                RECT {
                    left: rrc.left + s(dpi, 10),
                    top: rrc.top + s(dpi, 2),
                    right: rrc.right - s(dpi, 8),
                    bottom: rrc.top + s(dpi, 20),
                },
                cr_ink,
                f_med,
                DT_LEFT,
            );
            let kind_tag = match row.access_kind {
                AccessKind::Allow => security_text(lang, "Allow"),
                AccessKind::Deny => security_text(lang, "Deny"),
            };
            let src_tag = if row.is_inherited && inherits {
                security_text(lang, "Inherited")
            } else {
                security_text(lang, "Explicit")
            };
            let mut sub_line = format!(
                "{src_tag} · {kind_tag} · {}",
                summarize_mask(row.mask, is_dir, lang)
            );
            // One account often has two entries that differ in nothing but this.
            if is_dir {
                sub_line.push_str(" · ");
                sub_line.push_str(summarize_scope(row.inherit_flags, lang));
            }
            draw_text_line(
                mem_dc,
                &sub_line,
                RECT {
                    left: rrc.left + s(dpi, 10),
                    top: rrc.top + s(dpi, 18),
                    right: rrc.right - s(dpi, 8),
                    bottom: rrc.bottom - s(dpi, 2),
                },
                if row.access_kind == AccessKind::Deny {
                    cr_danger
                } else {
                    cr_ink2
                },
                f_sub,
                DT_LEFT,
            );
        }

        // Left bottom toolbar (2 compact rows of buttons)
        let lb_w = (left_rc.width() - s(dpi, 28)) / 3;
        let row1_y = left_rc.bottom - s(dpi, 60);
        let row2_y = left_rc.bottom - s(dpi, 30);
        for (col, (lbl, hit)) in [
            ("+ Users", HitId::AddPresetPrincipal(0)),
            ("+ Everyone", HitId::AddPresetPrincipal(1)),
            ("+ Admins", HitId::AddPresetPrincipal(3)),
        ]
        .into_iter()
        .enumerate()
        {
            let bx = left_rc.left + s(dpi, 8) + (col as i32) * (lb_w + s(dpi, 6));
            push_btn(
            &mut st.hits,
                RECT {
                    left: bx,
                    top: row1_y,
                    right: bx + lb_w,
                    bottom: row1_y + s(dpi, 24),
                },
                lbl,
                hit,
                false,
                false,
            );
        }
        let half_lb = (left_rc.width() - s(dpi, 22)) / 2;
        push_btn(
            &mut st.hits,
            RECT {
                left: left_rc.left + s(dpi, 8),
                top: row2_y,
                right: left_rc.left + s(dpi, 8) + half_lb,
                bottom: row2_y + s(dpi, 24),
            },
            security_text(lang, "Allow / Deny"),
            HitId::TogglePrincipalAccessKind,
            false,
            false,
        );
        push_btn(
            &mut st.hits,
            RECT {
                left: left_rc.left + s(dpi, 14) + half_lb,
                top: row2_y,
                right: left_rc.right - s(dpi, 8),
                bottom: row2_y + s(dpi, 24),
            },
            security_text(lang, "- Remove"),
            HitId::RemovePrincipal,
            false,
            false,
        );

        // Right Column: 6 Standard Permissions Matrix
        let sel_row = principals_clone
            .iter()
            .find(|(idx, _)| *idx == sel_idx)
            .map(|(_, row)| row.clone());
        // An entry with a condition can be kept or removed; its boxes are only shown.
        let editable = sel_row.as_ref().is_some_and(NtfsPrincipalRow::is_editable);
        let hdr_right = if let Some(ref r) = sel_row {
            security_text(lang, "Permissions for {}").replace("{}", &r.display_name)
        } else {
            security_text(lang, "Standard NTFS Permissions").to_owned()
        };
        let col_allow_x = right_rc.right - s(dpi, 108);
        let col_deny_x = right_rc.right - s(dpi, 54);
        draw_text_line(
            mem_dc,
            &hdr_right,
            RECT {
                left: right_rc.left + s(dpi, 14),
                top: right_rc.top + s(dpi, 8),
                right: col_allow_x - s(dpi, 6),
                bottom: right_rc.top + s(dpi, 30),
            },
            cr_ink2,
            f_sec,
            DT_LEFT,
        );
        draw_text_line(
            mem_dc,
            security_text(lang, "Allow"),
            RECT {
                left: col_allow_x - s(dpi, 14),
                top: right_rc.top + s(dpi, 8),
                right: col_allow_x + s(dpi, 32),
                bottom: right_rc.top + s(dpi, 30),
            },
            cr_ink2,
            f_sec,
            DT_CENTER,
        );
        draw_text_line(
            mem_dc,
            security_text(lang, "Deny"),
            RECT {
                left: col_deny_x - s(dpi, 14),
                top: right_rc.top + s(dpi, 8),
                right: col_deny_x + s(dpi, 32),
                bottom: right_rc.top + s(dpi, 30),
            },
            cr_ink2,
            f_sec,
            DT_CENTER,
        );

        let mut py = right_rc.top + s(dpi, 36);
        let prow_h = s(dpi, 32);
        let box_sz = s(dpi, 18);
        for perm in StdPerm::ALL {
            if perm == StdPerm::ListFolderContents && !is_dir {
                continue;
            }
            draw_text_line(
                mem_dc,
                perm_label(perm, lang),
                RECT {
                    left: right_rc.left + s(dpi, 14),
                    top: py,
                    right: col_allow_x - s(dpi, 10),
                    bottom: py + prow_h,
                },
                cr_ink,
                f_ui,
                DT_LEFT,
            );

            let allow_checked = sel_row.as_ref().is_some_and(|r| {
                r.access_kind == AccessKind::Allow && perm.is_checked(r.mask, is_dir)
            });
            let deny_checked = sel_row.as_ref().is_some_and(|r| {
                r.access_kind == AccessKind::Deny && perm.is_checked(r.mask, is_dir)
            });

            for (cx_center, checked, is_deny, hit) in [
                (
                    col_allow_x + s(dpi, 9),
                    allow_checked,
                    false,
                    HitId::TogglePermAllow(perm),
                ),
                (
                    col_deny_x + s(dpi, 9),
                    deny_checked,
                    true,
                    HitId::TogglePermDeny(perm),
                ),
            ] {
                let brc = RECT {
                    left: cx_center - box_sz / 2,
                    top: py + (prow_h - box_sz) / 2,
                    right: cx_center + box_sz / 2,
                    bottom: py + (prow_h + box_sz) / 2,
                };
                let hid = st.hits.len();
                if editable {
                    st.hits.push((brc, hit));
                }
                let hov = editable && st.hover == Some(hid);
                let fill = if checked && !editable {
                    cr_line_strong
                } else if checked {
                    if is_deny { cr_danger } else { cr_accent }
                } else if hov {
                    cr_wash_strong
                } else {
                    cr_bg
                };
                let bdr = if checked {
                    fill
                } else if hov {
                    cr_line_strong
                } else {
                    cr_line
                };
                fill_round_rect(mem_dc, brc, s(dpi, 4), fill, Some(bdr));
                if checked {
                    draw_text_line(mem_dc, "✓", brc, cr_on_accent, f_sec, DT_CENTER);
                }
            }
            py += prow_h;
        }

        // Special permissions row
        let special = sel_row
            .as_ref()
            .is_some_and(|r| has_special_permissions(r.mask, is_dir));
        draw_text_line(
            mem_dc,
            security_text(lang, "Special permissions"),
            RECT {
                left: right_rc.left + s(dpi, 14),
                top: py + s(dpi, 2),
                right: col_allow_x - s(dpi, 10),
                bottom: py + prow_h,
            },
            cr_ink2,
            f_sub,
            DT_LEFT,
        );
        draw_text_line(
            mem_dc,
            if special { "●" } else { "—" },
            RECT {
                left: col_allow_x - s(dpi, 10),
                top: py + s(dpi, 2),
                right: col_deny_x + s(dpi, 28),
                bottom: py + prow_h,
            },
            if special { cr_accent } else { cr_ink2 },
            f_sub,
            DT_CENTER,
        );

        // ─── 4. Footer Card: Recursive Toggle + Native Bridges + Apply / OK / Close ───
        let foot_rc = RECT {
            left: pad,
            top: body_bot + s(dpi, 8),
            right: w - pad,
            bottom: h - s(dpi, 10),
        };
        fill_round_rect(mem_dc, foot_rc, rad, cr_card, Some(cr_line));

        if is_dir {
            let chk_rc = RECT {
                left: foot_rc.left + s(dpi, 12),
                top: foot_rc.top + s(dpi, 10),
                right: foot_rc.left + s(dpi, 12) + box_sz,
                bottom: foot_rc.top + s(dpi, 10) + box_sz,
            };
            let hit_rec = RECT {
                left: chk_rc.left,
                top: foot_rc.top + s(dpi, 6),
                right: foot_rc.left + s(dpi, 390),
                bottom: foot_rc.top + s(dpi, 32),
            };
            st.hits.push((hit_rec, HitId::ToggleRecursive));
            let rec_on = st.recursive;
            fill_round_rect(
                mem_dc,
                chk_rc,
                s(dpi, 4),
                if rec_on { cr_accent } else { cr_bg },
                Some(if rec_on { cr_accent } else { cr_line }),
            );
            if rec_on {
                draw_text_line(mem_dc, "✓", chk_rc, cr_on_accent, f_sec, DT_CENTER);
            }
            draw_text_line(
                mem_dc,
                security_text(lang, "Apply recursively to subfolders & files (skips reparse junctions)"),
                RECT {
                    left: chk_rc.right + s(dpi, 8),
                    top: foot_rc.top + s(dpi, 6),
                    right: foot_rc.right - s(dpi, 160),
                    bottom: foot_rc.top + s(dpi, 32),
                },
                cr_ink,
                f_sub,
                DT_LEFT,
            );
        }

        if let Some((ok, ref msg)) = st.status_msg {
            draw_text_line(
                mem_dc,
                msg,
                RECT {
                    left: if is_dir {
                        foot_rc.left + s(dpi, 396)
                    } else {
                        foot_rc.left + s(dpi, 14)
                    },
                    top: foot_rc.top + s(dpi, 6),
                    right: foot_rc.right - s(dpi, 14),
                    bottom: foot_rc.top + s(dpi, 32),
                },
                if ok { cr_ok } else { cr_danger },
                f_sub,
                DT_RIGHT,
            );
        }

        let btn_y1 = foot_rc.bottom - s(dpi, 36);
        let btn_y2 = foot_rc.bottom - s(dpi, 8);
        push_btn(
            &mut st.hits,
            RECT {
                left: foot_rc.left + s(dpi, 12),
                top: btn_y1,
                right: foot_rc.left + s(dpi, 152),
                bottom: btn_y2,
            },
            security_text(lang, "Windows Security Tab"),
            HitId::OpenNativeSecurityTab,
            false,
            false,
        );
        push_btn(
            &mut st.hits,
            RECT {
                left: foot_rc.left + s(dpi, 160),
                top: btn_y1,
                right: foot_rc.left + s(dpi, 314),
                bottom: btn_y2,
            },
            security_text(lang, "Advanced Security (aclui)"),
            HitId::OpenAdvancedAclui,
            false,
            false,
        );

        let b_close = RECT {
            left: foot_rc.right - s(dpi, 90),
            top: btn_y1,
            right: foot_rc.right - s(dpi, 12),
            bottom: btn_y2,
        };
        let b_ok = RECT {
            left: b_close.left - s(dpi, 86),
            top: btn_y1,
            right: b_close.left - s(dpi, 8),
            bottom: btn_y2,
        };
        let b_apply = RECT {
            left: b_ok.left - s(dpi, 96),
            top: btn_y1,
            right: b_ok.left - s(dpi, 8),
            bottom: btn_y2,
        };
        if st.has_changes() {
            push_btn(
                &mut st.hits,
                b_apply,
                security_text(lang, "Apply"),
                HitId::ApplyNow,
                true,
                false,
            );
        } else {
            // Greyed out: nothing was changed, and what nobody changed is never written.
            fill_round_rect(mem_dc, b_apply, btn_rad, cr_card, Some(cr_line));
            draw_text_line(
                mem_dc,
                security_text(lang, "Apply"),
                b_apply,
                cr_line_strong,
                f_med,
                DT_CENTER,
            );
        }
        push_btn(
            &mut st.hits,
            b_ok,
            security_text(lang, "OK"),
            HitId::OkAndClose,
            false,
            false,
        );
        push_btn(
            &mut st.hits,
            b_close,
            security_text(lang, "Close"),
            HitId::CloseWindow,
            false,
            false,
        );

        unsafe {
            let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
            let _ = SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(bmp);
            let _ = DeleteDC(mem_dc);
            for f in [f_title, f_sec, f_ui, f_med, f_sub] {
                let _ = DeleteObject(f);
            }
            let _ = EndPaint(hwnd, &ps);
        }
    });
}

fn handle_hit(hwnd: HWND, hit: HitId) {
    let mut close_after = false;
    let mut spawn_native_sec: Option<PathBuf> = None;
    let mut spawn_adv_acl: Option<PathBuf> = None;
    let mut run_takeown: Option<PathBuf> = None;

    NTFS_UI.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(st) = borrow.as_mut() else {
            return;
        };
        match hit {
            HitId::TakeOwnership => {
                run_takeown = Some(st.target_path.clone());
            }
            HitId::SetOwnerAdmins => {
                st.set_owner("S-1-5-32-544".to_owned());
            }
            HitId::SetOwnerCurrentUser => {
                st.set_owner(current_username());
            }
            HitId::SetInheritance(mode) => {
                if let Some(snap) = st.snapshot.as_mut() {
                    snap.inheritance_mode = mode;
                    snap.dacl_protected = mode != InheritanceMode::Enable;
                    let shown = |row: &NtfsPrincipalRow| snap.keeps(row);
                    if !snap.principals.get(st.selected_idx).is_some_and(shown) {
                        st.selected_idx = snap.principals.iter().position(shown).unwrap_or(0);
                    }
                }
            }
            HitId::SelectPrincipal(idx) => {
                st.selected_idx = idx;
            }
            HitId::AddPresetPrincipal(p) => {
                st.add_preset_principal(p);
            }
            HitId::TogglePrincipalAccessKind => {
                if let Some((row, _)) = st.ensure_editable_selected() {
                    row.access_kind = match row.access_kind {
                        AccessKind::Allow => AccessKind::Deny,
                        AccessKind::Deny => AccessKind::Allow,
                    };
                }
            }
            HitId::RemovePrincipal => {
                let idx = st.selected_idx;
                if let Some(snap) = st.snapshot.as_mut()
                    && snap.principals.get(idx).is_some_and(|row| snap.keeps(row))
                {
                    snap.own_entry(idx);
                    snap.principals.remove(idx);
                    st.selected_idx = idx.min(snap.principals.len().saturating_sub(1));
                }
            }
            HitId::ReloadSnapshot => {
                st.status_msg = None;
                st.reload();
            }
            HitId::TogglePermAllow(perm) => {
                if let Some((row, is_dir)) = st.ensure_editable_selected() {
                    if row.access_kind != AccessKind::Allow {
                        row.access_kind = AccessKind::Allow;
                        row.mask = toggle_std_perm_mask(0, perm, true);
                    } else {
                        let on = !perm.is_checked(row.mask, is_dir);
                        row.mask = toggle_std_perm_mask(row.mask, perm, on);
                    }
                }
            }
            HitId::TogglePermDeny(perm) => {
                if let Some((row, is_dir)) = st.ensure_editable_selected() {
                    if row.access_kind != AccessKind::Deny {
                        row.access_kind = AccessKind::Deny;
                        row.mask = toggle_std_perm_mask(0, perm, true);
                    } else {
                        let on = !perm.is_checked(row.mask, is_dir);
                        row.mask = toggle_std_perm_mask(row.mask, perm, on);
                    }
                }
            }
            HitId::ToggleRecursive => {
                st.recursive = !st.recursive;
            }
            HitId::OpenNativeSecurityTab => {
                spawn_native_sec = Some(st.target_path.clone());
            }
            HitId::OpenAdvancedAclui => {
                spawn_adv_acl = Some(st.target_path.clone());
            }
            HitId::ApplyNow => {
                let _ = st.apply_changes();
            }
            HitId::OkAndClose => {
                if !st.has_changes() || st.apply_changes() {
                    close_after = true;
                }
            }
            HitId::CloseWindow => {
                close_after = true;
            }
        }
        st.invalidate();
    });

    if let Some(p) = run_takeown {
        let res = ntfs_acl::execute_take_ownership_cli(&p, false);
        NTFS_UI.with(|cell| {
            if let Ok(mut b) = cell.try_borrow_mut()
                && let Some(st) = b.as_mut()
            {
                match res {
                    Ok(_) => {
                        st.reload();
                        st.status_msg = Some((
                            true,
                            security_text(l10n::current_lang(), "Super-Admin ownership acquired.").to_owned(),
                        ));
                    }
                    Err(e) => st.status_msg = Some((false, e)),
                }
                st.invalidate();
            }
        });
    }
    if let Some(p) = spawn_native_sec {
        let _ = super::spawn_native_properties(&p, Some("Security"));
    }
    if let Some(p) = spawn_adv_acl {
        let _ = super::spawn_advanced_acl(&p);
    }
    if close_after {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

unsafe extern "system" fn ntfs_ui_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_window(hwnd);
            0
        }
        WM_DPICHANGED => {
            let new_dpi = ((w & 0xFFFF) as i32).clamp(96, 480);
            NTFS_UI.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                {
                    st.dpi = new_dpi;
                }
            });
            if l != 0 {
                let rc = unsafe { &*(l as *const RECT) };
                unsafe {
                    let _ = SetWindowPos(
                        hwnd,
                        null_mut(),
                        rc.left,
                        rc.top,
                        rc.width(),
                        rc.height(),
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            unsafe {
                let _ = InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_SETTINGCHANGE => {
            let is_dark = !is_light_apps_theme();
            let live_dpi = super::live_window_dpi(hwnd);
            NTFS_UI.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                {
                    st.is_dark = is_dark;
                    st.tokens = ThemeTokens::for_mode(is_dark, false);
                    st.dpi = live_dpi;
                }
            });
            set_window_dark_and_round(hwnd, is_dark, true);
            unsafe {
                let _ = InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_MOUSEMOVE => {
            track_mouse_leave(hwnd);
            let x = (l as u32 & 0xFFFF) as i16 as i32;
            let y = ((l as u32 >> 16) & 0xFFFF) as i16 as i32;
            let changed = NTFS_UI.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else {
                    return false;
                };
                let Some(st) = b.as_mut() else {
                    return false;
                };
                let hit = st.hits.iter().position(|(r, _)| r.contains(x, y));
                if hit != st.hover {
                    st.hover = hit;
                    true
                } else {
                    false
                }
            });
            if changed {
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            let changed = NTFS_UI.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else {
                    return false;
                };
                let Some(st) = b.as_mut() else {
                    return false;
                };
                if st.hover.is_some() {
                    st.hover = None;
                    true
                } else {
                    false
                }
            });
            if changed {
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((w >> 16) as i16) as i32;
            NTFS_UI.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                {
                    if delta < 0 {
                        st.scroll_idx = st.scroll_idx.saturating_add(1);
                    } else {
                        st.scroll_idx = st.scroll_idx.saturating_sub(1);
                    }
                    st.invalidate();
                }
            });
            0
        }
        WM_LBUTTONDOWN => {
            let x = (l as u32 & 0xFFFF) as i16 as i32;
            let y = ((l as u32 >> 16) & 0xFFFF) as i16 as i32;
            let hit = NTFS_UI.with(|c| {
                c.try_borrow().ok().and_then(|b| {
                    b.as_ref()
                        .and_then(|st| st.hits.iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h))
                })
            });
            if let Some(h) = hit {
                handle_hit(hwnd, h);
            }
            0
        }
        WM_KEYDOWN => {
            match w {
                VK_ESCAPE => unsafe {
                    let _ = DestroyWindow(hwnd);
                },
                VK_F5 => handle_hit(hwnd, HitId::ReloadSnapshot),
                VK_UP => {
                    NTFS_UI.with(|c| {
                        if let Ok(mut b) = c.try_borrow_mut()
                            && let Some(st) = b.as_mut()
                        {
                            st.step_selection(false);
                            st.invalidate();
                        }
                    });
                }
                VK_DOWN => {
                    NTFS_UI.with(|c| {
                        if let Ok(mut b) = c.try_borrow_mut()
                            && let Some(st) = b.as_mut()
                        {
                            st.step_selection(true);
                            st.invalidate();
                        }
                    });
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            NTFS_UI.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut() {
                    let _ = b.take();
                }
            });
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

/// Runs the standalone pure-Win32 1:1 Argus NTFS Permissions modal process loop.
pub fn run_ntfs_security_window(target: &Path) -> i32 {
    let clean_path = ntfs_acl::lexical_clean_path(target);
    let hinst = unsafe { GetModuleHandleW(null()) };
    let cls = wide("S2CNtfsSecurityWnd");
    let wc = WNDCLASSEXW {
        cb_size: size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS,
        lpfn_wnd_proc: Some(ntfs_ui_wnd_proc),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: hinst,
        h_icon: get_csidl_icon(CSIDL_DRIVES, true),
        h_cursor: unsafe { LoadCursorW(null_mut(), 32512usize as *const u16) },
        hbr_background: null_mut(),
        lpsz_menu_name: null(),
        lpsz_class_name: cls.as_ptr(),
        h_icon_sm: get_csidl_icon(CSIDL_DRIVES, false),
    };
    unsafe {
        let _ = RegisterClassExW(&wc);
    }

    let dpi = super::live_window_dpi(null_mut());
    let mut wa = RECT {
        left: 0,
        top: 0,
        right: 1280,
        bottom: 760,
    };
    let _ = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut wa).cast(), 0) };
    let win_w = s(dpi, 760).min((wa.width() - s(dpi, 24)).max(560));
    let win_h = s(dpi, 590).min((wa.height() - s(dpi, 24)).max(460));
    let win_x = wa.left + (wa.width() - win_w).max(0) / 2;
    let win_y = wa.top + (wa.height() - win_h).max(0) / 2;

    let leaf = clean_path.file_name().map_or_else(
        || clean_path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let title = format!("{leaf} — {}", l10n::tr("sec.window_title"));
    let wtitle = wide(&title);
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_APPWINDOW,
            cls.as_ptr(),
            wtitle.as_ptr(),
            WS_OVERLAPPEDWINDOW_FIXED | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            win_x,
            win_y,
            win_w,
            win_h,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        )
    };
    if hwnd.is_null() {
        return 1;
    }

    let real_dpi = super::live_window_dpi(hwnd);
    let is_dark = !is_light_apps_theme();
    set_window_dark_and_round(hwnd, is_dark, true);

    let is_dir = ntfs_acl::query_raw_attributes(&clean_path)
        .is_some_and(|a| (a & ntfs_acl::FILE_ATTRIBUTE_DIRECTORY) != 0);
    let ico = {
        let h = get_path_icon(&clean_path.to_string_lossy(), is_dir, true);
        if h.is_null() {
            get_csidl_icon(CSIDL_DRIVES, true)
        } else {
            h
        }
    };

    let mut ui = UiState {
        hwnd,
        dpi: real_dpi,
        is_dark,
        tokens: ThemeTokens::for_mode(is_dark, false),
        target_path: clean_path,
        target_icon: ico,
        snapshot: None,
        saved: None,
        owner_override: None,
        selected_idx: 0,
        scroll_idx: 0,
        // Only when it is asked for: everything below then loses its own entries.
        recursive: false,
        status_msg: None,
        hits: Vec::new(),
        hover: None,
    };
    ui.reload();

    NTFS_UI.with(|c| {
        *c.borrow_mut() = Some(ui);
    });

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = UpdateWindow(hwnd);
        let _ = SetForegroundWindow(hwnd);
    }

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
        unsafe {
            let _ = TranslateMessage(&msg);
            let _ = DispatchMessageW(&msg);
        }
    }
    0
}
