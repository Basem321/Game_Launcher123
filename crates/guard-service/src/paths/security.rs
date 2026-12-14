use super::GuardPaths;
use std::ffi::c_void;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, GetNamedSecurityInfoW, SE_FILE_OBJECT,
};
use windows::Win32::Security::{
    AclSizeInformation, GetAce, GetAclInformation, ACCESS_ALLOWED_ACE, ACE_HEADER, ACL,
    ACL_SIZE_INFORMATION, OBJECT_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
};

const OWNER_SECURITY_INFORMATION: u32 = 0x0000_0001;
const DACL_SECURITY_INFORMATION: u32 = 0x0000_0004;
const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;
const ACCESS_DENIED_ACE_TYPES: [u8; 4] = [1, 6, 10, 12];
/// Any right that would let a non-admin principal tamper with Guard data.
const UNSAFE_WRITE_MASK: u32 = 0x4000_0000 // GENERIC_WRITE
    | 0x1000_0000 // GENERIC_ALL
    | 0x0008_0000 // WRITE_OWNER
    | 0x0004_0000 // WRITE_DAC
    | 0x0001_0000 // DELETE
    | 0x0000_0100 // FILE_WRITE_ATTRIBUTES
    | 0x0000_0040 // FILE_DELETE_CHILD
    | 0x0000_0010 // FILE_WRITE_EA
    | 0x0000_0004 // FILE_APPEND_DATA
    | 0x0000_0002; // FILE_WRITE_DATA

pub(super) fn verify_secure_input_files(paths: &GuardPaths) -> Result<(), String> {
    // BUG-014: every file the service later trusts must be checked —
    // including tuning_gate.json (enables SYSTEM registry/power/QoS
    // tuning with self-attested contents), its backups, the profiles
    // fallback backup, and the journal backup.
    let journal_bak = paths.journal_file.with_extension("json.bak");
    let profiles_bak = paths.profiles_file.with_extension("json.bak");
    let tuning_bak = paths.tuning_gate_file.with_extension("json.bak");
    for path in [
        &paths.config_file,
        &paths.catalog_file,
        &paths.profiles_file,
        &paths.journal_file,
        &paths.tuning_gate_file,
        &paths.adaptive_memory_file,
        &paths.adaptive_baseline_file,
        &journal_bak,
        &profiles_bak,
        &tuning_bak,
    ] {
        match fs::metadata(path) {
            Ok(_) => verify_secure_path(path, "Guard input file")?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!("cannot inspect {}: {error}", path.display()));
            }
        }
    }
    Ok(())
}

pub(super) fn verify_secure_path(path: &Path, label: &str) -> Result<(), String> {
    let path_w: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut owner = PSID::default();
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    let status = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(path_w.as_ptr()),
            SE_FILE_OBJECT,
            OBJECT_SECURITY_INFORMATION(OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION),
            Some(&mut owner),
            None,
            Some(&mut dacl),
            None,
            &mut descriptor,
        )
    };
    if status.is_err() {
        return Err(format!(
            "GetNamedSecurityInfoW({}) failed: {status:?}",
            path.display()
        ));
    }
    let _descriptor = DescriptorGuard(descriptor);

    let owner_name = sid_to_string(owner)
        .ok_or_else(|| format!("{label} {} has no readable owner SID", path.display()))?;
    if !is_trusted_writer(&owner_name) {
        return Err(format!(
            "{label} {} owner {owner_name} is not SYSTEM/Administrators",
            path.display()
        ));
    }
    if dacl.is_null() {
        return Err(format!("{label} {} has a null DACL", path.display()));
    }
    let mut info = ACL_SIZE_INFORMATION::default();
    unsafe {
        GetAclInformation(
            dacl,
            &mut info as *mut _ as *mut c_void,
            std::mem::size_of::<ACL_SIZE_INFORMATION>() as u32,
            AclSizeInformation,
        )
    }
    .map_err(|error| format!("GetAclInformation({}) failed: {error}", path.display()))?;

    for index in 0..info.AceCount {
        let mut ace_ptr: *mut c_void = std::ptr::null_mut();
        if let Err(error) = unsafe { GetAce(dacl, index, &mut ace_ptr) } {
            return Err(format!(
                "GetAce({}, {index}) failed: {error}",
                path.display()
            ));
        }
        if ace_ptr.is_null() {
            return Err(format!(
                "GetAce({}, {index}) returned a null ACE",
                path.display()
            ));
        }
        let header = unsafe { &*(ace_ptr as *const ACE_HEADER) };
        if ACCESS_DENIED_ACE_TYPES.contains(&header.AceType) {
            continue;
        }
        if header.AceType != ACCESS_ALLOWED_ACE_TYPE {
            return Err(format!(
                "{label} {} has unsupported DACL ACE type {}",
                path.display(),
                header.AceType
            ));
        }
        if usize::from(header.AceSize) < std::mem::size_of::<ACCESS_ALLOWED_ACE>() {
            return Err(format!(
                "{label} {} has a truncated allow ACE",
                path.display()
            ));
        }
        let ace = unsafe { &*(ace_ptr as *const ACCESS_ALLOWED_ACE) };
        if ace.Mask & UNSAFE_WRITE_MASK == 0 {
            continue;
        }
        let sid = PSID(&ace.SidStart as *const u32 as *mut c_void);
        let sid_name = sid_to_string(sid).ok_or_else(|| {
            format!(
                "{label} {} has a write ACE with an unreadable SID",
                path.display()
            )
        })?;
        if !is_trusted_writer(&sid_name) {
            return Err(format!(
                "{label} {} grants write access to untrusted SID {sid_name}",
                path.display()
            ));
        }
    }
    Ok(())
}

struct DescriptorGuard(PSECURITY_DESCRIPTOR);
impl Drop for DescriptorGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0 .0)));
            }
        }
    }
}

fn sid_to_string(sid: PSID) -> Option<String> {
    if sid.is_invalid() {
        return None;
    }
    let mut raw = windows::core::PWSTR::null();
    if unsafe { ConvertSidToStringSidW(sid, &mut raw) }.is_err() {
        return None;
    }
    let text = unsafe { raw.to_string() }.ok();
    unsafe {
        let _ = LocalFree(Some(HLOCAL(raw.0 as *mut c_void)));
    }
    text
}

fn is_trusted_writer(sid: &str) -> bool {
    matches!(sid, "S-1-5-18" | "S-1-5-32-544")
}

#[cfg(test)]
mod tests {
    use super::is_trusted_writer;

    #[test]
    fn only_system_and_builtin_administrators_are_trusted_writers() {
        assert!(is_trusted_writer("S-1-5-18"));
        assert!(is_trusted_writer("S-1-5-32-544"));
        assert!(!is_trusted_writer("S-1-5-21-1-2-3-1001"));
    }
}
