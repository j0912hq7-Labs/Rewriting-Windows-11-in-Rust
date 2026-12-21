//! Additional file and actor checks when the OS supplied the owning desktop
//! with a full administrator token. Ordinary profiles retain their own checks.
use super::super::{desktop_actor, ffi};
use super::index::{self, Fault};
use std::fs::{self,File,OpenOptions};
use std::io::Read;
use std::os::windows::fs::{MetadataExt,OpenOptionsExt};
use std::path::{Path,PathBuf};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_READ_ATTRIBUTES,FILE_READ_DATA,FILE_SHARE_READ,FILE_SHARE_WRITE,READ_CONTROL,
};

type Result<T>=std::result::Result<T,Fault>;
const SEARCH:&str=r"Packages\windows.immersivecontrolpanel_cw5n1h2txyewy\LocalState\Search";

pub(super) fn full()->Result<bool>{
    match ffi::current_process_elevation(){
        Some(false)=>Ok(false),
        Some(true) if desktop_actor::eligible()=>Ok(true),
        _=>Err(Fault::Policy),
    }
}

pub(super) fn local()->Result<PathBuf>{
    desktop_actor::local_folder().ok_or(Fault::Policy)
}

fn owned(path:&Path,directory:bool,read:bool)->Result<File>{
    let flags=FILE_FLAG_OPEN_REPARSE_POINT|FILE_FLAG_BACKUP_SEMANTICS;
    let access=FILE_READ_ATTRIBUTES.0|READ_CONTROL.0|if read {FILE_READ_DATA.0}else{0};
    let file=OpenOptions::new().access_mode(access).share_mode((FILE_SHARE_READ|FILE_SHARE_WRITE).0)
        .custom_flags(flags.0).open(path).map_err(|err|Fault::Io(err.kind()))?;
    let m=file.metadata().map_err(|err|Fault::Io(err.kind()))?;
    if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
        || m.is_dir()!=directory || m.is_file()==directory || !desktop_actor::profile_owner(&file)
    {return Err(Fault::Path);}
    Ok(file)
}

pub(super) fn backup_dir(path:&Path)->Result<()>{
    if !full()?{return Ok(());}
    let root=local()?.join("S2C");
    if path!=root && path!=root.join("SettingsSearch"){return Err(Fault::Path);}
    // Caller holds the pinned ancestor chain while creating the next entry.
    drop(owned(path,true,false)?);
    Ok(())
}

pub(super) fn backup_file(path:&Path)->Result<Option<File>>{
    if !full()?{return Ok(None);}
    let base=local()?.join(r"S2C\SettingsSearch");
    let name=path.file_name().and_then(|n|n.to_str()).ok_or(Fault::Path)?;
    if path.parent()!=Some(base.as_path()) || !backup_name(name){return Err(Fault::Path);}
    backup_dir(&base)?;
    owned(path,false,false).map(Some)
}

fn backup_name(name:&str)->bool{
    let Some((stamp,lang))=name.strip_prefix("r4-").and_then(|s|s.strip_suffix(".bin"))
        .and_then(|s|s.split_once('-')) else {return false};
    stamp.len()==76 && stamp.bytes().all(|c|c.is_ascii_hexdigit()&&!c.is_ascii_lowercase())
        && lang=="7A682D434E"
}

pub(super) struct Live {
    _pinned:Vec<index::Pins>,
    _owned:Vec<File>,
}

fn wal_header(data:&[u8;20])->bool{
    data.starts_with(b"SQLite format 3\0") && data[18..20]==[2,2]
}

pub(super) fn database(path:&Path)->Result<Option<Live>>{
    if !full()?{return Ok(None);}
    let local=local()?;
    let search=local.join(SEARCH);
    if path!=search.join("settings.db"){return Err(Fault::Path);}
    // Never open the main database with elevated rights while an adjunct is
    // absent. Pin all three real files until after the SQLite connection closes.
    let mut pins=vec![index::pin_folder(&search)?];
    let mut held=vec![owned(&local,true,false)?,owned(&search,true,false)?];
    for name in ["settings.db","settings.db-wal","settings.db-shm"] {
        let entry=search.join(name);
        pins.push(index::pin_file(&entry)?);
        let main=name=="settings.db";
        let mut file=owned(&entry,false,main)?;
        if main {
            let mut header=[0u8;20];
            file.read_exact(&mut header).map_err(|err|Fault::Io(err.kind()))?;
            if !wal_header(&header){return Err(Fault::Path);}
        }
        held.push(file);
    }
    // An existing rollback journal or an unknown access failure is never
    // accepted for a live, WAL-only administrative profile.
    match fs::symlink_metadata(search.join("settings.db-journal")){
        Err(err) if err.kind()==std::io::ErrorKind::NotFound=>(),
        _=>return Err(Fault::Path),
    }
    if !full()?{return Err(Fault::Policy);}
    Ok(Some(Live{_pinned:pins,_owned:held}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn r4_only_accepts_the_exact_chinese_backup_shape(){
        let name=format!("r4-{}-7A682D434E.bin","A".repeat(76));
        assert!(backup_name(&name));
        for bad in [name.replace("r4-","r3-"),name.replace('A',"a"),
            name.replace("7A682D434E","656E2D5553"),format!("{name}:stream"),
            format!("../{name}"),name.replace(".bin",".tmp")] {
            assert!(!backup_name(&bad));
        }
    }
    #[test]
    fn wal_profile_needs_both_header_versions(){
        let mut data=*b"SQLite format 3\0\x10\0\x02\x02";
        assert!(wal_header(&data));
        for i in [0,15,18,19] {
            data[i]^=1;
            assert!(!wal_header(&data));
            data[i]^=1;
        }
    }
}
