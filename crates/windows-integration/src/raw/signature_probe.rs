//! Handle-bound embedded Authenticode verification. No execution/certificate mutation API.

use std::fs::File;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::Arc;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Cryptography::{CertGetNameStringW, CERT_NAME_ATTR_TYPE};
use windows_sys::Win32::Security::WinTrust::*;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FileBasicInfo, GetFileInformationByHandleEx, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_BASIC_INFO, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
    OPEN_EXISTING,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

use crate::application_catalog::signature_probe::{
    same_signature_path, EmbeddedSignatureStatus as Status, ScannedSignatureTarget,
    SignatureFileVersion, SignatureProbeError as Error, SignerOrganization,
};

pub(crate) struct OpenedSignatureFile {
    opened: super::RawOpenedPath,
    path: Vec<u16>,
    expected_path: std::path::PathBuf,
    version: SignatureFileVersion,
    organization: Option<SignerOrganization>,
}

fn version(opened: &super::RawOpenedPath) -> Result<SignatureFileVersion, Error> {
    let tag = opened.attribute_tag().map_err(|_| Error::Unavailable)?;
    if tag.attributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) != 0
        || tag.reparse_tag != 0
    {
        return Err(Error::Changed);
    }
    let id = opened.file_identity().map_err(|_| Error::Unavailable)?;
    let metadata = opened.file.metadata().map_err(|_| Error::Unavailable)?;
    let mut basic = FILE_BASIC_INFO::default();
    // SAFETY: live read-only handle and correctly sized writable FILE_BASIC_INFO buffer.
    if unsafe {
        GetFileInformationByHandleEx(
            opened.file.as_raw_handle(),
            FileBasicInfo,
            (&mut basic as *mut FILE_BASIC_INFO).cast(),
            std::mem::size_of::<FILE_BASIC_INFO>() as u32,
        )
    } == 0
    {
        return Err(Error::Unavailable);
    }
    Ok(SignatureFileVersion {
        identity: fs_model::FileIdentity {
            volume_serial: id.volume_serial,
            file_index: id.file_index.ok_or(Error::Unavailable)?,
        },
        size: metadata.len(),
        modified: metadata.modified().map_err(|_| Error::Unavailable)?,
        change_ticks: basic.ChangeTime,
    })
}

impl OpenedSignatureFile {
    pub(crate) fn open(target: &ScannedSignatureTarget) -> Result<Self, Error> {
        let path = super::wide_path(&target.path).map_err(|_| Error::Ineligible)?;
        // SAFETY: NUL-terminated validated local path. Read only; denying write/delete sharing
        // keeps ordinary writers/replacements out while checking. No privilege fallback.
        let raw = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT,
                std::ptr::null_mut(),
            )
        };
        if raw == INVALID_HANDLE_VALUE {
            return Err(Error::Unavailable);
        }
        // SAFETY: newly owned handle transferred once to File, closed on every return path.
        let file = unsafe { File::from_raw_handle(raw) };
        let opened = super::RawOpenedPath {
            file: Arc::new(file),
        };
        if !opened
            .final_path()
            .is_ok_and(|path| same_signature_path(&path, &target.expected_final_path))
        {
            return Err(Error::Changed);
        }
        let version = version(&opened)?;
        if version.identity != target.identity
            || version.size != target.size
            || version.modified != target.modified
        {
            return Err(Error::Changed);
        }
        Ok(Self {
            opened,
            path,
            expected_path: target.expected_final_path.clone(),
            version,
            organization: None,
        })
    }

    pub(crate) fn version(&self) -> &SignatureFileVersion {
        &self.version
    }
    pub(crate) fn organization(&self) -> Option<SignerOrganization> {
        self.organization.clone()
    }
    pub(crate) fn unchanged(&self) -> bool {
        version(&self.opened).is_ok_and(|value| value == self.version)
            && self
                .opened
                .final_path()
                .is_ok_and(|path| same_signature_path(&path, &self.expected_path))
    }

    pub(crate) fn verify(&mut self) -> Status {
        self.organization = None;
        let mut file_info = WINTRUST_FILE_INFO {
            cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: self.path.as_ptr(),
            hFile: self.opened.file.as_raw_handle(),
            pgKnownSubject: std::ptr::null_mut(),
        };
        // Declared after file_info: the guard closes provider state while file_info, path,
        // and read handle are all alive. No provider/certificate pointer escapes this call.
        let mut state = TrustState {
            action: WINTRUST_ACTION_GENERIC_VERIFY_V2,
            data: WINTRUST_DATA {
                cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
                dwUIChoice: WTD_UI_NONE,
                fdwRevocationChecks: WTD_REVOKE_NONE,
                dwUnionChoice: WTD_CHOICE_FILE,
                Anonymous: WINTRUST_DATA_0 {
                    pFile: &mut file_info,
                },
                dwStateAction: WTD_STATEACTION_VERIFY,
                dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL
                    | WTD_REVOCATION_CHECK_NONE
                    | WTD_DISABLE_MD2_MD4,
                ..Default::default()
            },
        };
        // SAFETY: exact WinTrust structures, live same-file read handle and path. -1 HWND
        // plus WTD_UI_NONE prohibit UI; cache-only policy prohibits network retrieval.
        let result = unsafe {
            WinVerifyTrust(
                INVALID_HANDLE_VALUE,
                &mut state.action,
                (&mut state.data as *mut WINTRUST_DATA).cast(),
            )
        };
        if result == 0 {
            self.organization = state.organization();
        }
        classify(result)
    }
}

struct TrustState {
    action: windows_sys::core::GUID,
    data: WINTRUST_DATA,
}
impl TrustState {
    fn organization(&self) -> Option<SignerOrganization> {
        type Provider = unsafe extern "system" fn(HANDLE) -> *mut core::ffi::c_void;
        type Signer = unsafe extern "system" fn(
            *mut core::ffi::c_void,
            u32,
            windows_sys::core::BOOL,
            u32,
        ) -> *mut CRYPT_PROVIDER_SGNR;
        type Certificate =
            unsafe extern "system" fn(*mut CRYPT_PROVIDER_SGNR, u32) -> *mut CRYPT_PROVIDER_CERT;
        type Export = unsafe extern "system" fn() -> isize;
        if self.data.hWVTStateData.is_null() {
            return None;
        }
        // SAFETY: WinVerifyTrust statically imports this module, keeping it loaded. Borrow its
        // exact fixed-name module; no DLL search/load or unloading, and no caller-supplied name.
        let module = unsafe { GetModuleHandleW(windows_sys::core::w!("wintrust.dll")) };
        if module.is_null() {
            return None;
        }
        // SAFETY: fixed documented exports from that live system module, with exact ABI/signatures.
        let (provider, signer, certificate): (Provider, Signer, Certificate) = unsafe {
            (
                std::mem::transmute::<Export, Provider>(GetProcAddress(
                    module,
                    c"WTHelperProvDataFromStateData".as_ptr().cast(),
                )?),
                std::mem::transmute::<Export, Signer>(GetProcAddress(
                    module,
                    c"WTHelperGetProvSignerFromChain".as_ptr().cast(),
                )?),
                std::mem::transmute::<Export, Certificate>(GetProcAddress(
                    module,
                    c"WTHelperGetProvCertFromChain".as_ptr().cast(),
                )?),
            )
        };
        // SAFETY: the accepted WinTrust state owns all returned pointers and remains live until
        // this method finishes. Only primary signer 0 and leaf certificate 0 are requested.
        let certificate_context = unsafe {
            let data = provider(self.data.hWVTStateData);
            if data.is_null() {
                return None;
            }
            let signer_ptr = signer(data, 0, 0, 0);
            let signer_ref = signer_ptr.as_ref()?;
            if signer_ref.cbStruct < std::mem::size_of::<CRYPT_PROVIDER_SGNR>() as u32
                || signer_ref.dwError != 0
                || signer_ref.csCertChain == 0
            {
                return None;
            }
            let cert = certificate(signer_ptr, 0).as_ref()?;
            if cert.cbStruct < std::mem::size_of::<CRYPT_PROVIDER_CERT>() as u32
                || cert.dwError != 0
                || cert.pCert.is_null()
            {
                return None;
            }
            cert.pCert
        };
        // Organization OID only: no common-name/email/friendly-name fallback or issuer flag.
        let oid = c"2.5.4.10";
        // SAFETY: borrowed leaf CERT_CONTEXT lives in this still-open trust state. The fixed OID
        // is NUL-terminated; the first call only obtains a bounded required UTF-16 length.
        let required = unsafe {
            CertGetNameStringW(
                certificate_context,
                CERT_NAME_ATTR_TYPE,
                0,
                oid.as_ptr().cast(),
                std::ptr::null_mut(),
                0,
            )
        };
        if !(2..=129).contains(&required) {
            return None;
        }
        let mut buffer = [0_u16; 129];
        // SAFETY: exact fixed-capacity writable buffer and the same live context/OID.
        let written = unsafe {
            CertGetNameStringW(
                certificate_context,
                CERT_NAME_ATTR_TYPE,
                0,
                oid.as_ptr().cast(),
                buffer.as_mut_ptr(),
                required,
            )
        };
        if written != required || buffer[written as usize - 1] != 0 {
            return None;
        }
        let value = String::from_utf16(&buffer[..written as usize - 1]).ok()?;
        SignerOrganization::parse(&value)
    }
}
impl Drop for TrustState {
    fn drop(&mut self) {
        self.data.dwStateAction = WTD_STATEACTION_CLOSE;
        // SAFETY: paired CLOSE for every VERIFY, including failed verification. All referenced
        // buffers/file handles remain alive; no state or subject pointers are retained.
        unsafe {
            WinVerifyTrust(
                INVALID_HANDLE_VALUE,
                &mut self.action,
                (&mut self.data as *mut WINTRUST_DATA).cast(),
            );
        }
    }
}

fn classify(code: i32) -> Status {
    match code {
        0 => Status::AcceptedLocalPolicy,
        TRUST_E_NOSIGNATURE => Status::NoEmbeddedSignature,
        TRUST_E_BAD_DIGEST => Status::DigestMismatch,
        CERT_E_EXPIRED => Status::Expired,
        CERT_E_UNTRUSTEDROOT | CERT_E_CHAINING | CERT_E_UNTRUSTEDCA => Status::UntrustedChain,
        CERT_E_REVOKED | TRUST_E_EXPLICIT_DISTRUST => Status::Rejected,
        _ => Status::Indeterminate,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_exact_zero_is_local_policy_acceptance() {
        assert_eq!(classify(0), Status::AcceptedLocalPolicy);
        for code in [
            1,
            -1,
            TRUST_E_PROVIDER_UNKNOWN,
            CRYPT_E_REVOCATION_OFFLINE,
            TRUST_E_SUBJECT_FORM_UNKNOWN,
        ] {
            assert_eq!(classify(code), Status::Indeterminate);
        }
        assert_eq!(classify(TRUST_E_NOSIGNATURE), Status::NoEmbeddedSignature);
        assert_eq!(classify(TRUST_E_BAD_DIGEST), Status::DigestMismatch);
        assert_eq!(classify(CERT_E_REVOKED), Status::Rejected);
    }
}
