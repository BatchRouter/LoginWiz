//! Memory that goes to Windows, and values that change behind a shared
//! reference.
use std::cell::Cell;
use windows::Win32::{Foundation::E_OUTOFMEMORY, System::Com::CoTaskMemAlloc};
use windows_core::{PWSTR, Result};

/// Room for `count` values, which Windows gives back when it is done.
pub fn room<T>(count: usize) -> Result<*mut T> {
    let size = count.checked_mul(size_of::<T>()).ok_or(E_OUTOFMEMORY)?;
    // SAFETY: it takes any size and returns null when there is no room.
    let place = unsafe { CoTaskMemAlloc(size) }.cast::<T>();
    if place.is_null() {
        return Err(E_OUTOFMEMORY.into());
    }
    Ok(place)
}

/// A copy of the bytes for Windows.
pub fn bytes(bytes: &[u8]) -> Result<*mut u8> {
    let place = room::<u8>(bytes.len())?;
    // SAFETY: the new room is as long as the bytes.
    unsafe { place.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len()) };
    Ok(place)
}

/// A copy of the text for Windows, with the zero at the end.
pub fn text(text: &str) -> Result<PWSTR> {
    let letters: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let place = room::<u16>(letters.len())?;
    // SAFETY: the new room is as long as the letters.
    unsafe { place.copy_from_nonoverlapping(letters.as_ptr(), letters.len()) };
    Ok(PWSTR(place))
}

/// A value that can be replaced. Unlike a `RefCell` it never panics when
/// Windows calls back in the middle of something.
#[derive(Default)]
pub struct Slot<T>(Cell<T>);

impl<T: Default> Slot<T> {
    pub fn put(&self, value: T) {
        self.0.set(value);
    }

    pub fn take(&self) -> T {
        self.0.take()
    }

    pub fn get(&self) -> T
    where
        T: Clone,
    {
        let value = self.0.take();
        self.0.set(value.clone());
        value
    }
}
