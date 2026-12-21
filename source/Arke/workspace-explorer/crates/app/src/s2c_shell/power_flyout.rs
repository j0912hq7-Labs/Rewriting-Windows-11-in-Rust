//! Read and change the active scheme without invoking a console or querying
//! power policy from WM_PAINT. The power DLL is optional in reduced images.
use super::ffi::{self, HMODULE, HWND};
use super::l10n::ShellLang;
use parking_lot::Mutex;
use std::ffi::{CStr, c_void};
use std::io;
use std::ptr::{null, null_mut};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::core::GUID;

#[derive(Clone, Copy)]
pub(super) struct Labels {
    pub(super) ac: &'static str,
    pub(super) dc: &'static str,
    pub(super) battery_unknown: &'static str,
    pub(super) reading: &'static str,
    pub(super) switch: &'static str,
    pub(super) unavailable: &'static str,
    pub(super) settings: &'static str,
}

pub(super) const fn labels(lang: ShellLang) -> Labels {
    let [
        ac,
        dc,
        battery_unknown,
        reading,
        switch,
        unavailable,
        settings,
    ] = match lang {
        ShellLang::ZhHans => [
            "已接通电源",
            "使用电池",
            "无法获取电池状态",
            "正在读取电源计划…",
            "点击切换电源计划",
            "电源计划不可用",
            "电源和睡眠设置",
        ],
        ShellLang::ZhHant => [
            "已接上電源",
            "使用電池",
            "無法取得電池狀態",
            "正在讀取電源計劃…",
            "按一下切換電源計劃",
            "無法使用電源計劃",
            "電源與睡眠設定",
        ],
        ShellLang::Ja => [
            "電源に接続",
            "バッテリー使用中",
            "バッテリーの状態は不明です",
            "電源プランを読み込み中…",
            "クリックしてプランを切り替える",
            "電源プランを利用できません",
            "電源とスリープの設定",
        ],
        ShellLang::Ko => [
            "전원 연결됨",
            "배터리 사용 중",
            "배터리 상태를 알 수 없음",
            "전원 관리 옵션 읽는 중…",
            "클릭하여 전원 관리 옵션 전환",
            "전원 관리 옵션을 사용할 수 없음",
            "전원 및 절전 설정",
        ],
        ShellLang::En => [
            "Plugged in",
            "On battery",
            "Battery status unavailable",
            "Reading power plan…",
            "Click to switch plans",
            "Power plan unavailable",
            "Power and sleep settings",
        ],
    };
    Labels {
        ac,
        dc,
        battery_unknown,
        reading,
        switch,
        unavailable,
        settings,
    }
}

pub(super) fn battery(line: u8, flags: u8, percent: u8) -> Option<(u8, bool)> {
    // SYSTEM_POWER_STATUS uses 255 for unknown and bit 7 for no battery.
    if flags & 0x80 != 0 || percent > 100 {
        return None;
    }
    let plugged = match (line, flags & 8 != 0) {
        (1, _) | (_, true) => true,
        (0, false) => false,
        _ => return None,
    };
    Some((percent, plugged))
}

type GetActive = unsafe extern "system" fn(*mut c_void, *mut *mut GUID) -> u32;
type SetActive = unsafe extern "system" fn(*mut c_void, *const GUID) -> u32;
type Enum = unsafe extern "system" fn(
    *mut c_void,
    *const GUID,
    *const GUID,
    u32,
    u32,
    *mut u8,
    *mut u32,
) -> u32;
type ReadName = unsafe extern "system" fn(
    *mut c_void,
    *const GUID,
    *const GUID,
    *const GUID,
    *mut u8,
    *mut u32,
) -> u32;
struct Library(HMODULE);
impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: exactly one successful LoadLibraryExW per Library.
        unsafe {
            let _ = ffi::FreeLibrary(self.0);
        }
    }
}

impl Library {
    fn load() -> io::Result<Self> {
        // SAFETY: fixed DLL and system search directory, no user-specified path.
        let handle = unsafe {
            ffi::LoadLibraryExW(
                ffi::wide("powrprof.dll").as_ptr(),
                null_mut(),
                ffi::LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if handle.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(handle))
        }
    }

    fn export(&self, name: &CStr) -> io::Result<*const c_void> {
        // SAFETY: the Library is retained throughout every use of the export.
        let address = unsafe { ffi::GetProcAddress(self.0, name.as_ptr()) };
        if address.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(address)
        }
    }

    fn active(&self) -> io::Result<GUID> {
        // SAFETY: documented PowerGetActiveScheme ABI. A successful result is
        // owned by the caller and released with LocalFree.
        unsafe {
            let get: GetActive = std::mem::transmute(self.export(c"PowerGetActiveScheme")?);
            let mut ptr = null_mut();
            check(get(null_mut(), &raw mut ptr))?;
            if ptr.is_null() {
                return Err(io::Error::from_raw_os_error(13));
            }
            let id = *ptr;
            let _ = LocalFree(Some(HLOCAL(ptr.cast())));
            Ok(id)
        }
    }

    fn set(&self, id: GUID) -> io::Result<()> {
        // SAFETY: PowerSetActiveScheme receives a GUID enumerated for this user.
        unsafe {
            let set: SetActive = std::mem::transmute(self.export(c"PowerSetActiveScheme")?);
            check(set(null_mut(), &raw const id))
        }
    }

    fn name(&self, id: GUID) -> io::Result<String> {
        let mut buffer = [0_u16; 512];
        let mut bytes = size_of_val(&buffer) as u32;
        // SAFETY: PowerReadFriendlyName takes the buffer capacity in bytes.
        unsafe {
            let name: ReadName = std::mem::transmute(self.export(c"PowerReadFriendlyName")?);
            check(name(
                null_mut(),
                &raw const id,
                null(),
                null(),
                buffer.as_mut_ptr().cast(),
                &raw mut bytes,
            ))?;
        }
        let size = buffer.iter().position(|n| *n == 0).unwrap_or(buffer.len());
        if size == 0 {
            return Err(io::Error::from_raw_os_error(13));
        }
        String::from_utf16(&buffer[..size]).map_err(io::Error::other)
    }

    fn plans(&self) -> io::Result<Vec<GUID>> {
        const ACCESS_SCHEME: u32 = 16;
        const ERROR_NO_MORE_ITEMS: u32 = 259;
        // SAFETY: documented PowerEnumerate ABI, and the handle stays live.
        let enumerate: Enum = unsafe { std::mem::transmute(self.export(c"PowerEnumerate")?) };
        let mut items = Vec::new();
        for index in 0..256 {
            let mut id = GUID::zeroed();
            let mut bytes = size_of::<GUID>() as u32;
            // SAFETY: the scheme output is exactly one GUID.
            let code = unsafe {
                enumerate(
                    null_mut(),
                    null(),
                    null(),
                    ACCESS_SCHEME,
                    index,
                    (&raw mut id).cast(),
                    &raw mut bytes,
                )
            };
            if code == ERROR_NO_MORE_ITEMS {
                return Ok(items);
            }
            check(code)?;
            if bytes != size_of::<GUID>() as u32 {
                return Err(io::Error::from_raw_os_error(13));
            }
            items.push(id);
        }
        Err(io::Error::from_raw_os_error(234))
    }
}

fn check(code: u32) -> io::Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32))
    }
}

fn next(plans: &[GUID], selected: GUID) -> Option<GUID> {
    let current = plans.iter().position(|id| *id == selected)?;
    let next = plans[(current + 1) % plans.len()];
    (next != selected).then_some(next)
}

#[derive(Clone, Debug)]
enum State {
    Busy,
    Ready {
        name: String,
        change: Option<(GUID, GUID)>,
    },
    Failed(i32),
}

static PLAN: Mutex<State> = Mutex::new(State::Failed(1168));

fn read(change: Option<(GUID, GUID)>) -> io::Result<State> {
    let lib = Library::load()?;
    let mut current = lib.active()?;
    let plans = lib.plans()?;
    if let Some((from, target)) = change {
        if from != current || next(&plans, current) != Some(target) {
            return Err(io::Error::from_raw_os_error(1237));
        }
        lib.set(target)?;
        current = lib.active()?;
        if current != target {
            return Err(io::Error::from_raw_os_error(29));
        }
        log::info!("s2c-shell: power scheme changed and verified {from:?} -> {current:?}");
    }
    let name = lib.name(current).unwrap_or_else(|_| format!("{current:?}"));
    Ok(State::Ready {
        name,
        change: next(&plans, current).map(|id| (current, id)),
    })
}

pub(super) fn row(words: Labels) -> (String, &'static str, bool) {
    match &*PLAN.lock() {
        State::Ready { name, change } => (
            name.clone(),
            if change.is_some() { words.switch } else { "" },
            change.is_some(),
        ),
        State::Busy => (words.reading.into(), "", false),
        State::Failed(code) => (format!("{} ({code})", words.unavailable), "", false),
    }
}

pub(super) fn refresh(hwnd: HWND, cycle: bool) {
    let change = {
        let mut plan = PLAN.lock();
        let desired = match &*plan {
            State::Busy => return,
            State::Ready {
                change: Some(pair), ..
            } if cycle => Some(*pair),
            _ if cycle => return,
            _ => None,
        };
        *plan = State::Busy;
        desired
    };
    let target = hwnd as usize;
    // SAFETY: no borrowed data is passed to this invalidation.
    unsafe {
        let _ = ffi::InvalidateRect(hwnd, null(), 0);
    }
    let worker = std::thread::Builder::new()
        .name("s2c-power-plan".into())
        .spawn(move || {
            let result = read(change).unwrap_or_else(|e| {
                log::warn!("s2c-shell: power scheme read/change failed: {e}");
                State::Failed(e.raw_os_error().unwrap_or(13))
            });
            *PLAN.lock() = result;
            // SAFETY: simply schedule repaint, and pass no pointers to the HWND.
            unsafe {
                let _ = ffi::InvalidateRect(target as HWND, null(), 0);
            }
        });
    if let Err(e) = worker {
        *PLAN.lock() = State::Failed(e.raw_os_error().unwrap_or(8));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_battery_or_unknown_percent_never_reports_full_charge() {
        assert_eq!(battery(1, 128, 100), None);
        assert_eq!(battery(1, 255, 255), None);
        assert_eq!(battery(1, 0, 255), None);
        assert_eq!(battery(255, 0, 52), None);
        assert_eq!(battery(0, 0, 0), Some((0, false)));
        assert_eq!(battery(1, 0, 100), Some((100, true)));
        assert_eq!(battery(255, 8, 73), Some((73, true)));
    }
    #[test]
    fn no_switch_without_a_distinct_successor_and_valid_active_scheme() {
        let a = GUID::from_u128(1);
        let b = GUID::from_u128(2);
        assert_eq!(next(&[], a), None);
        assert_eq!(next(&[a], a), None);
        assert_eq!(next(&[a, b], GUID::zeroed()), None);
        assert_eq!(next(&[a, b], a), Some(b));
        assert_eq!(next(&[a, b], b), Some(a));
        assert_eq!(labels(ShellLang::Ko).settings, "전원 및 절전 설정");
    }
}
