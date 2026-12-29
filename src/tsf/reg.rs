use super::{CLSID_HE_IME, GUID_HE_IME_PROFILE, HE_IME_LANGID};
use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, HMODULE, WIN32_ERROR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CLASSES_ROOT,
    KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, GUID_TFCAT_TIPCAP_COMLESS,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
    GUID_TFCAT_TIPCAP_SECUREMODE, GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
    GUID_TFCAT_TIPCAP_UIELEMENTENABLED, GUID_TFCAT_TIP_KEYBOARD, ITfCategoryMgr,
    ITfInputProcessorProfileMgr,
};

const PROFILE_DESC: &str = "鹤提示 (He IME)";
const CLSID_DESC: &str = "He IME (Flypy)";
// A negative icon index selects the RT_GROUP_ICON resource ID in build.rs.
const BRAND_ICON_INDEX: u32 = (-101i32) as u32;

const TIP_CATEGORIES: [GUID; 7] = [
    GUID_TFCAT_TIP_KEYBOARD,
    GUID_TFCAT_TIPCAP_SECUREMODE,
    GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
    GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
    GUID_TFCAT_TIPCAP_COMLESS,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
];

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn format_guid(g: &GUID) -> String {
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7],
    )
}

fn module_path(hmodule: HMODULE) -> windows::core::Result<Vec<u16>> {
    let mut buf = vec![0u16; 1024];
    let len = unsafe { GetModuleFileNameW(hmodule, &mut buf) } as usize;
    if len == 0 {
        return Err(windows::core::Error::from_win32());
    }
    buf.truncate(len);
    buf.push(0);
    Ok(buf)
}

fn reg_set_sz(hkey: HKEY, name: Option<&str>, value_wide_null: &[u16]) -> windows::core::Result<()> {
    let name_wide = name.map(to_wide_null);
    let name_ptr = name_wide
        .as_ref()
        .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
    let bytes = unsafe {
        std::slice::from_raw_parts(
            value_wide_null.as_ptr() as *const u8,
            value_wide_null.len() * std::mem::size_of::<u16>(),
        )
    };
    let status = unsafe { RegSetValueExW(hkey, name_ptr, 0, REG_SZ, Some(bytes)) };
    if status != ERROR_SUCCESS {
        return Err(windows::core::HRESULT::from_win32(status.0).into());
    }
    Ok(())
}

fn reg_create_and_set(subkey: &str, name: Option<&str>, value_wide_null: &[u16]) -> windows::core::Result<()> {
    let subkey_wide = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CLASSES_ROOT,
            PCWSTR(subkey_wide.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(windows::core::HRESULT::from_win32(status.0).into());
    }
    let res = reg_set_sz(hkey, name, value_wide_null);
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    res
}

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn new() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

pub fn register_server(hmodule: HMODULE) -> windows::core::Result<()> {
    let dll_path = module_path(hmodule)?;
    let clsid_str = format_guid(&CLSID_HE_IME);
    let clsid_key = format!("CLSID\\{}", clsid_str);
    let inproc_key = format!("{}\\InprocServer32", clsid_key);

    reg_create_and_set(&clsid_key, None, &to_wide_null(CLSID_DESC))?;
    reg_create_and_set(&inproc_key, None, &dll_path)?;
    reg_create_and_set(&inproc_key, Some("ThreadingModel"), &to_wide_null("Apartment"))?;

    let _com = ComGuard::new();

    let profile_mgr: ITfInputProcessorProfileMgr =
        unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) }?;
    let desc_utf16: Vec<u16> = PROFILE_DESC.encode_utf16().collect();
    unsafe {
        profile_mgr.RegisterProfile(
            &CLSID_HE_IME,
            HE_IME_LANGID,
            &GUID_HE_IME_PROFILE,
            &desc_utf16,
            &dll_path[..dll_path.len() - 1],
            BRAND_ICON_INDEX,
            None,
            0,
            true,
            0,
        )?;
    }

    let cat_mgr: ITfCategoryMgr =
        unsafe { CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER) }?;
    for cat in TIP_CATEGORIES {
        unsafe {
            cat_mgr.RegisterCategory(&CLSID_HE_IME, &cat, &CLSID_HE_IME)?;
        }
    }

    Ok(())
}

pub fn unregister_server() -> windows::core::Result<()> {
    let _com = ComGuard::new();

    if let Ok(cat_mgr) =
        unsafe { CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER) }
    {
        for cat in TIP_CATEGORIES {
            unsafe {
                let _ = cat_mgr.UnregisterCategory(&CLSID_HE_IME, &cat, &CLSID_HE_IME);
            }
        }
    }

    if let Ok(profile_mgr) = unsafe {
        CoCreateInstance::<_, ITfInputProcessorProfileMgr>(
            &CLSID_TF_InputProcessorProfiles,
            None,
            CLSCTX_INPROC_SERVER,
        )
    } {
        unsafe {
            let _ = profile_mgr.UnregisterProfile(&CLSID_HE_IME, HE_IME_LANGID, &GUID_HE_IME_PROFILE, 0);
        }
    }

    let clsid_key = to_wide_null(&format!("CLSID\\{}", format_guid(&CLSID_HE_IME)));
    let status: WIN32_ERROR = unsafe { RegDeleteTreeW(HKEY_CLASSES_ROOT, PCWSTR(clsid_key.as_ptr())) };
    if status != ERROR_SUCCESS && status.0 != 2 {
        // Ignore ERROR_FILE_NOT_FOUND (2) if key was already removed.
        return Err(windows::core::HRESULT::from_win32(status.0).into());
    }
    Ok(())
}
