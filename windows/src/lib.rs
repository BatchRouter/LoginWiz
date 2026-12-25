//! A credential provider: one more way to sign in on the screen that Windows
//! draws. Windows loads it for the sign-in screen and for the lock screen, and
//! checks the password itself. The ways of Microsoft stay next to it.
#![cfg(windows)]
// The linker wants the two functions marked in a way that Rust does not have.
#![allow(linker_messages)]
// A panic in here would take the whole sign-in screen down.
#![cfg_attr(
    not(test),
    deny(
        clippy::arithmetic_side_effects,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::panic,
        clippy::unreachable,
        clippy::unwrap_used
    )
)]

mod memory;
mod packing;
mod provider;
#[cfg(test)]
mod tests;
mod tile;

use std::{ffi::c_void, ptr::null_mut};
use windows::Win32::{
    Foundation::{CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, S_FALSE},
    System::Com::{IClassFactory, IClassFactory_Impl},
};
use windows_core::{BOOL, GUID, HRESULT, IUnknown, Interface, Ref, Result, implement};

/// The number that Windows knows this provider by. `setup.ps1` has it too.
pub const PROVIDER: GUID = GUID::from_u128(0x05646d88_d31a_4d9e_b525_9b5e17252d2f);

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        kind: *const GUID,
        made: *mut *mut c_void,
    ) -> Result<()> {
        if made.is_null() || kind.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: it is not null, and COM lets us write there.
        unsafe { made.write(null_mut()) };
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let provider: IUnknown = provider::Provider::default().into();
        // SAFETY: both places are not null and belong to the caller.
        unsafe { provider.query(kind, made) }.ok()
    }

    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

/// Windows calls this first, to get the factory.
///
/// # Safety
/// The places have to be valid, as COM promises.
#[unsafe(no_mangle)]
unsafe extern "system" fn DllGetClassObject(
    class: *const GUID,
    kind: *const GUID,
    made: *mut *mut c_void,
) -> HRESULT {
    if class.is_null() || kind.is_null() || made.is_null() {
        return E_POINTER;
    }
    // SAFETY: none of them is null.
    unsafe {
        made.write(null_mut());
        if class.read() != PROVIDER {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let factory: IClassFactory = Factory.into();
        factory.query(kind, made)
    }
}

/// It stays loaded until the screen is gone, which is soon.
#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}
