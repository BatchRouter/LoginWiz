//! The way to sign in as one person: a picture, a password field and an arrow.
use crate::{
    PROVIDER,
    memory::{Slot, bytes, text},
    packing::{Hidden, checker, pack, protect, split},
};
use std::ptr::null_mut;
use windows::Win32::{
    Foundation::{E_FAIL, E_INVALIDARG, E_NOTIMPL, E_POINTER, NTSTATUS, STATUS_SUCCESS},
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, HBITMAP,
    },
    Security::Authentication::Identity::KERB_LOGON_SUBMIT_TYPE,
    UI::Shell::{
        CPFG_CREDENTIAL_PROVIDER_LABEL, CPFG_CREDENTIAL_PROVIDER_LOGO, CPFG_LOGON_PASSWORD,
        CPFIS_FOCUSED, CPFIS_NONE, CPFS_DISPLAY_IN_BOTH, CPFS_DISPLAY_IN_SELECTED_TILE,
        CPFS_HIDDEN, CPFT_PASSWORD_TEXT, CPFT_SMALL_TEXT, CPFT_SUBMIT_BUTTON, CPFT_TILE_IMAGE,
        CPGSR_NO_CREDENTIAL_NOT_FINISHED, CPGSR_RETURN_CREDENTIAL_FINISHED, CPSI_NONE,
        CREDENTIAL_PROVIDER_CREDENTIAL_SERIALIZATION, CREDENTIAL_PROVIDER_FIELD_INTERACTIVE_STATE,
        CREDENTIAL_PROVIDER_FIELD_STATE, CREDENTIAL_PROVIDER_FIELD_TYPE,
        CREDENTIAL_PROVIDER_GET_SERIALIZATION_RESPONSE, CREDENTIAL_PROVIDER_STATUS_ICON,
        ICredentialProviderCredential, ICredentialProviderCredential_Impl,
        ICredentialProviderCredential2, ICredentialProviderCredential2_Impl,
        ICredentialProviderCredentialEvents,
    },
};
use windows_core::{BOOL, GUID, IUnknownImpl, PCWSTR, PWSTR, Ref, Result, implement, w};
use zeroize::Zeroizing;

/// The icon as blue, green, red and alpha.
static ICON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon"));
const SIDE: i32 = 128;

pub struct Field {
    pub kind: CREDENTIAL_PROVIDER_FIELD_TYPE,
    pub label: &'static str,
    pub meaning: GUID,
    shown: CREDENTIAL_PROVIDER_FIELD_STATE,
    state: CREDENTIAL_PROVIDER_FIELD_INTERACTIVE_STATE,
}

/// What Windows calls this way among all the ways to sign in.
const NAME: &str = "LoginWiz";

/// In the order that Windows shows them. The number of a field is its place.
pub const FIELDS: [Field; 4] = [
    Field {
        kind: CPFT_SMALL_TEXT,
        label: NAME,
        meaning: CPFG_CREDENTIAL_PROVIDER_LABEL,
        shown: CPFS_HIDDEN,
        state: CPFIS_NONE,
    },
    Field {
        kind: CPFT_TILE_IMAGE,
        label: "Picture",
        meaning: CPFG_CREDENTIAL_PROVIDER_LOGO,
        shown: CPFS_DISPLAY_IN_BOTH,
        state: CPFIS_NONE,
    },
    Field {
        kind: CPFT_PASSWORD_TEXT,
        label: "Password",
        meaning: CPFG_LOGON_PASSWORD,
        shown: CPFS_DISPLAY_IN_SELECTED_TILE,
        state: CPFIS_FOCUSED,
    },
    Field {
        kind: CPFT_SUBMIT_BUTTON,
        label: "Sign in",
        meaning: GUID::zeroed(),
        shown: CPFS_DISPLAY_IN_SELECTED_TILE,
        state: CPFIS_NONE,
    },
];
const LABEL: u32 = 0;
const PICTURE: u32 = 1;
const PASSWORD: u32 = 2;
const SIGN_IN: u32 = 3;

#[derive(Clone)]
pub struct Person {
    /// With the computer in front, as in `COMPUTER\person`.
    pub name: Hidden,
    /// The number of the account, which puts the tile under the right person.
    pub id: Hidden,
}

#[implement(ICredentialProviderCredential2)]
pub struct Tile {
    kind: KERB_LOGON_SUBMIT_TYPE,
    person: Person,
    password: Slot<Hidden>,
    screen: Slot<Option<ICredentialProviderCredentialEvents>>,
}

impl Tile {
    pub fn make(kind: KERB_LOGON_SUBMIT_TYPE, person: Person) -> ICredentialProviderCredential2 {
        Self {
            kind,
            person,
            password: Slot::default(),
            screen: Slot::default(),
        }
        .into()
    }

    /// The block for Windows, and what checks it. The password is gone here
    /// afterwards.
    fn packed(&self) -> Result<(u32, Zeroizing<Vec<u8>>)> {
        let password = protect(&self.password.take())?;
        let (computer, person) = split(&self.person.name);
        let block = pack(self.kind, computer, person, &password).ok_or(E_INVALIDARG)?;
        Ok((checker()?, block))
    }
}

impl Tile_Impl {
    /// Empties the field here and on the screen.
    fn forget(&self) {
        self.password.take();
        if let Some(screen) = self.screen.get() {
            let tile: ICredentialProviderCredential2 = self.to_interface();
            let tile: ICredentialProviderCredential = tile.into();
            // SAFETY: the screen comes from Windows and is there until it
            // says otherwise. A screen that refuses changes nothing.
            let _ = unsafe { screen.SetFieldString(&tile, PASSWORD, w!("")) };
        }
    }
}

impl ICredentialProviderCredential2_Impl for Tile_Impl {
    fn GetUserSid(&self) -> Result<PWSTR> {
        text(&String::from_utf16_lossy(&self.person.id))
    }
}

impl ICredentialProviderCredential_Impl for Tile_Impl {
    fn Advise(&self, screen: Ref<ICredentialProviderCredentialEvents>) -> Result<()> {
        self.screen.put(screen.cloned());
        Ok(())
    }

    fn UnAdvise(&self) -> Result<()> {
        self.screen.take();
        Ok(())
    }

    /// Never signs in by itself.
    fn SetSelected(&self) -> Result<BOOL> {
        Ok(false.into())
    }

    fn SetDeselected(&self) -> Result<()> {
        self.forget();
        Ok(())
    }

    fn GetFieldState(
        &self,
        field: u32,
        shown: *mut CREDENTIAL_PROVIDER_FIELD_STATE,
        state: *mut CREDENTIAL_PROVIDER_FIELD_INTERACTIVE_STATE,
    ) -> Result<()> {
        let field = FIELDS.get(field as usize).ok_or(E_INVALIDARG)?;
        if shown.is_null() || state.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: neither is null, and Windows wants the answers there.
        unsafe {
            shown.write(field.shown);
            state.write(field.state);
        }
        Ok(())
    }

    fn GetStringValue(&self, field: u32) -> Result<PWSTR> {
        match field {
            LABEL => text(NAME),
            // Windows never gets the typed password back this way.
            PASSWORD => text(""),
            _ => Err(E_INVALIDARG.into()),
        }
    }

    fn GetBitmapValue(&self, field: u32) -> Result<HBITMAP> {
        if field != PICTURE {
            return Err(E_INVALIDARG.into());
        }
        let about = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SIDE,
                // Negative means that the first line is at the top.
                biHeight: -SIDE,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = null_mut();
        // SAFETY: Windows makes room for a picture of the size of ICON, and
        // the copy happens only when it did.
        unsafe {
            let picture = CreateDIBSection(None, &about, DIB_RGB_COLORS, &mut pixels, None, 0)?;
            if pixels.is_null() {
                return Err(E_FAIL.into());
            }
            pixels
                .cast::<u8>()
                .copy_from_nonoverlapping(ICON.as_ptr(), ICON.len());
            Ok(picture)
        }
    }

    fn GetSubmitButtonValue(&self, field: u32) -> Result<u32> {
        // The arrow sits next to the password.
        if field == SIGN_IN {
            Ok(PASSWORD)
        } else {
            Err(E_INVALIDARG.into())
        }
    }

    fn SetStringValue(&self, field: u32, value: &PCWSTR) -> Result<()> {
        if field != PASSWORD {
            return Err(E_INVALIDARG.into());
        }
        let mut password = Hidden::default();
        if !value.is_null() {
            // SAFETY: Windows gives a text that ends with zero.
            password.extend_from_slice(unsafe { value.as_wide() });
        }
        self.password.put(password);
        Ok(())
    }

    fn GetSerialization(
        &self,
        answer: *mut CREDENTIAL_PROVIDER_GET_SERIALIZATION_RESPONSE,
        block: *mut CREDENTIAL_PROVIDER_CREDENTIAL_SERIALIZATION,
        message: *mut PWSTR,
        icon: *mut CREDENTIAL_PROVIDER_STATUS_ICON,
    ) -> Result<()> {
        if answer.is_null() || block.is_null() {
            return Err(E_POINTER.into());
        }
        no_message(message, icon);
        // SAFETY: neither is null, and Windows wants the answers there.
        unsafe {
            answer.write(CPGSR_NO_CREDENTIAL_NOT_FINISHED);
            block.write(Default::default());
        }
        let (checker, packed) = self.packed()?;
        let filled = CREDENTIAL_PROVIDER_CREDENTIAL_SERIALIZATION {
            ulAuthenticationPackage: checker,
            clsidCredentialProvider: PROVIDER,
            cbSerialization: u32::try_from(packed.len()).map_err(|_| E_FAIL)?,
            rgbSerialization: bytes(&packed)?,
        };
        // SAFETY: as above. The copy of the block belongs to Windows now.
        unsafe {
            block.write(filled);
            answer.write(CPGSR_RETURN_CREDENTIAL_FINISHED);
        }
        Ok(())
    }

    /// Windows says in the language of the computer what went wrong. After a
    /// wrong password the field is empty again.
    fn ReportResult(
        &self,
        result: NTSTATUS,
        _: NTSTATUS,
        message: *mut PWSTR,
        icon: *mut CREDENTIAL_PROVIDER_STATUS_ICON,
    ) -> Result<()> {
        no_message(message, icon);
        if result != STATUS_SUCCESS {
            self.forget();
        }
        Ok(())
    }

    fn GetCheckboxValue(&self, _: u32, _: *mut BOOL, _: *mut PWSTR) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn SetCheckboxValue(&self, _: u32, _: BOOL) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetComboBoxValueCount(&self, _: u32, _: *mut u32, _: *mut u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetComboBoxValueAt(&self, _: u32, _: u32) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn SetComboBoxSelectedValue(&self, _: u32, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn CommandLinkClicked(&self, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

fn no_message(message: *mut PWSTR, icon: *mut CREDENTIAL_PROVIDER_STATUS_ICON) {
    // SAFETY: both are places for an answer, or null.
    unsafe {
        if !message.is_null() {
            message.write(PWSTR::null());
        }
        if !icon.is_null() {
            icon.write(CPSI_NONE);
        }
    }
}
