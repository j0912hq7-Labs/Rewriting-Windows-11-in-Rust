//! Token classification is deliberately independent of IPC, registry and UI state.
use std::path::Path;

#[derive(Clone,Copy,PartialEq,Eq)]
pub(super) struct Facts {
    pub elevated:u32,
    pub elevation_type:i32,
    pub high:bool,
    pub primary:bool,
    pub ui_access:u32,
    pub app_container:u32,
    pub restricted:u32,
    pub session:u32,
    pub auth:u64,
}

impl Facts {
    pub(super) fn complete(self) -> bool {
        // TokenElevationTypeDefault is possible for an unsplit administrator.
        // TokenElevationTypeFull is the already-approved full split token.
        // Neither classification alone makes a process eligible.
        self.elevated == 1 && matches!(self.elevation_type,1|2)
            && self.high && self.primary && self.ui_access == 0
            && self.app_container == 0 && self.restricted == 0
            && self.session != 0 && self.auth != 0
    }
}

#[derive(PartialEq,Eq)]
pub(super) struct Principal {
    user:String,
    default_owner:String,
    session:u32,
    auth:u64,
}

fn account(sid:&str) -> bool {
    let Some(parts) = sid.strip_prefix("S-1-5-21-") else { return false };
    let mut rids = parts.split('-');
    (0..4).all(|_|rids.next().is_some_and(|s|
        s.parse::<u32>().is_ok_and(|n| n > 0 && n.to_string()==s))) && rids.next().is_none()
}

impl Principal {
    pub(super) fn new(facts: Facts, user:String, default_owner:String) -> Option<Self> {
        if !facts.complete() || !account(&user)
            || (default_owner != user && default_owner != "S-1-5-32-544")
        { return None; }
        Some(Self {user, default_owner, session:facts.session, auth:facts.auth})
    }
    pub(super) fn owns(&self,sid:&str)->bool {
        sid == self.user || sid == self.default_owner
    }
}

pub(super) fn profile_root(profile:&Path) -> bool {
    let Some(name)=profile.file_name().and_then(|n|n.to_str()) else {return false};
    let users=Path::new(r"C:\Users");
    !name.is_empty() && !name.contains([':', '/', '\\']) && !name.ends_with([' ','.'])
        && !["Public","Default","Default User","All Users","defaultuser0"].iter()
            .any(|s|name.eq_ignore_ascii_case(s))
        && profile.as_os_str().eq_ignore_ascii_case(users.join(name).as_os_str())
}

pub(super) fn private_desktop(profile:&Path,parent:&Path) -> bool {
    profile_root(profile)
        && parent.as_os_str().eq_ignore_ascii_case(profile.join("Desktop").as_os_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    const A:&str="S-1-5-21-20-30-40-500";
    const B:&str="S-1-5-21-20-30-40-1001";
    const ADMINS:&str="S-1-5-32-544";
    fn complete() -> Facts {
        Facts { elevated:1,elevation_type:2,high:true,primary:true,ui_access:0,
            app_container:0,restricted:0,session:2,auth:13 }
    }
    #[test]
    fn only_already_full_interactive_facts_can_qualify() {
        for mask in 0..256u32 {
            for level in 0..=4 {
                let facts=Facts { elevated:mask & 1, elevation_type:level, high:mask&2!=0,
                    primary:mask&4!=0,ui_access:mask&8,app_container:mask&16,
                    restricted:mask&32,session:mask&64,auth:u64::from(mask&128) };
                assert_eq!(facts.complete(),mask==199 && (level==1 || level==2));
            }
        }
        assert!(!Facts{elevated:2,..complete()}.complete());
    }
    #[test]
    fn same_account_is_not_enough_across_logon_or_session() {
        let actor=|f,u:&str|Principal::new(f,u.to_owned(),ADMINS.to_owned());
        assert!(actor(complete(),A).is_some());
        assert!(actor(complete(),A)==actor(complete(),A));
        assert!(actor(complete(),A)!=actor(complete(),B));
        assert!(actor(complete(),A)!=actor(Facts{auth:25,..complete()},A));
        assert!(actor(complete(),A)!=actor(Facts{session:3,..complete()},A));
        for user in ["", "S-1-5-18", "S-1-5-19", "S-1-5-20", ADMINS,
                     "S-1-5-21-0-30-40-500", "S-1-5-21-20-30-40-500-9"] {
            assert!(actor(complete(),user).is_none());
        }
    }
    #[test]
    fn ownership_requires_token_user_or_exact_default_owner() {
        let personal=Principal::new(complete(),A.into(),A.into());
        assert!(personal.is_some_and(|p|p.owns(A) && !p.owns(ADMINS) && !p.owns(B)));
        let admin=Principal::new(complete(),A.into(),ADMINS.into());
        assert!(admin.is_some_and(|p|p.owns(A) && p.owns(ADMINS) && !p.owns(B)));
        assert!(Principal::new(complete(),A.into(),B.into()).is_none());
    }
    #[test]
    fn user_desktop_is_bound_to_os_profile() {
        let profile=Path::new(r"C:\Users\样例");
        assert!(private_desktop(profile,Path::new(r"c:\users\样例\Desktop")));
        for path in [r"C:\Users\Public\Desktop",r"C:\Users\Other\Desktop",
            r"C:\Users\样例\Desktop\sub",r"C:\Users\样例\..\Public\Desktop",
            r"\\server\share\Desktop",r"D:\Users\样例\Desktop"] {
            assert!(!private_desktop(profile,Path::new(path)));
        }
        for root in [r"C:\Users\Public",r"C:\Users\Default",r"C:\Users\defaultuser0",
                     r"C:\Users\A.",r"C:\Users\a\b",r"\\?\C:\Users\admin"] {
            assert!(!profile_root(Path::new(root)));
        }
    }
}
