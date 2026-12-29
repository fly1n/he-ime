mod mode_icon;
mod user_dictionary;
pub mod reg;
pub mod service;
pub mod ui;

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use windows::core::{implement, IUnknown, Interface, GUID, HRESULT};
use windows::Win32::Foundation::{BOOL, CLASS_E_CLASSNOTAVAILABLE, E_NOINTERFACE, E_POINTER, HINSTANCE, HMODULE, S_FALSE, S_OK};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::System::SystemServices::{DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH};
use windows::Win32::UI::TextServices::{ITfTextInputProcessor, ITfTextInputProcessorEx};

/// COM CLSID for the He IME (Flypy) Text Input Processor.
pub const CLSID_HE_IME: GUID = GUID::from_u128(0xa9c4e1b2_7d3f_4e8a_9b1c_2f6e4a8d0101);

/// TSF Language Profile GUID for Simplified Chinese (zh-CN).
pub const GUID_HE_IME_PROFILE: GUID = GUID::from_u128(0xa9c4e1b2_7d3f_4e8a_9b1c_2f6e4a8d0102);

/// Simplified Chinese (PRC) LANGID.
pub const HE_IME_LANGID: u16 = 0x0804;

static MODULE_HANDLE: AtomicUsize = AtomicUsize::new(0);
static DLL_REF_COUNT: AtomicUsize = AtomicUsize::new(0);

pub fn module_handle() -> HMODULE {
    HMODULE(MODULE_HANDLE.load(Ordering::Relaxed) as *mut c_void)
}

pub fn add_ref() {
    DLL_REF_COUNT.fetch_add(1, Ordering::Relaxed);
}

pub fn release_ref() {
    DLL_REF_COUNT.fetch_sub(1, Ordering::Relaxed);
}

#[implement(IClassFactory)]
struct ClassFactory;

impl IClassFactory_Impl for ClassFactory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Option<&IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> windows::core::Result<()> {
        if ppvobject.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *ppvobject = std::ptr::null_mut() };

        if punkouter.is_some() {
            return Err(windows::Win32::Foundation::CLASS_E_NOAGGREGATION.into());
        }
        if riid.is_null() {
            return Err(E_POINTER.into());
        }

        let service: ITfTextInputProcessorEx = service::HeTextService::new().into();
        let iid = unsafe { *riid };
        if iid == ITfTextInputProcessor::IID || iid == ITfTextInputProcessorEx::IID || iid == IUnknown::IID {
            unsafe { service.query(&iid, ppvobject).ok()? };
            Ok(())
        } else {
            // Let COM query any other supported interface on the object.
            unsafe { service.query(&iid, ppvobject).ok()? };
            Ok(())
        }
    }

    fn LockServer(&self, flock: BOOL) -> windows::core::Result<()> {
        if flock.as_bool() {
            add_ref();
        } else {
            release_ref();
        }
        Ok(())
    }
}

#[no_mangle]
#[allow(non_snake_case)]
pub unsafe extern "system" fn DllMain(
    hinst_dll: HINSTANCE,
    fdw_reason: u32,
    _lpv_reserved: *mut c_void,
) -> BOOL {
    match fdw_reason {
        DLL_PROCESS_ATTACH => {
            MODULE_HANDLE.store(hinst_dll.0 as usize, Ordering::Relaxed);
        }
        DLL_PROCESS_DETACH => {}
        _ => {}
    }
    BOOL(1)
}

#[no_mangle]
#[allow(non_snake_case)]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() || rclsid.is_null() || riid.is_null() {
        return E_POINTER;
    }
    *ppv = std::ptr::null_mut();

    if *rclsid != CLSID_HE_IME {
        return CLASS_E_CLASSNOTAVAILABLE;
    }

    let factory: IClassFactory = ClassFactory.into();
    let iid = *riid;
    if iid == IClassFactory::IID || iid == IUnknown::IID {
        factory.query(&iid, ppv)
    } else {
        E_NOINTERFACE
    }
}

#[no_mangle]
#[allow(non_snake_case)]
pub unsafe extern "system" fn DllCanUnloadNow() -> HRESULT {
    if DLL_REF_COUNT.load(Ordering::Relaxed) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

#[no_mangle]
#[allow(non_snake_case)]
pub unsafe extern "system" fn DllRegisterServer() -> HRESULT {
    match reg::register_server(module_handle()) {
        Ok(()) => S_OK,
        Err(e) => e.code(),
    }
}

#[no_mangle]
#[allow(non_snake_case)]
pub unsafe extern "system" fn DllUnregisterServer() -> HRESULT {
    match reg::unregister_server() {
        Ok(()) => S_OK,
        Err(e) => e.code(),
    }
}
