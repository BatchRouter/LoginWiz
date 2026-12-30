//! What Windows asks first: for whom there is a way to sign in, and with which
//! fields.
use crate::{
    memory::{Slot, room, text},
    packing::Hidden,
    tile::{FIELDS, Person, Tile},
};
use windows::Win32::{
    Foundation::{E_INVALIDARG, E_NOTIMPL, E_POINTER},
    Security::Authentication::Identity::{
        KERB_LOGON_SUBMIT_TYPE, KerbInteractiveLogon, KerbWorkstationUnlockLogon,
    },
    Storage::EnhancedStorage::PKEY_Identity_QualifiedUserName,
    System::Com::CoTaskMemFree,
    UI::Shell::{
        CPUS_LOGON, CPUS_UNLOCK_WORKSTATION, CREDENTIAL_PROVIDER_CREDENTIAL_SERIALIZATION,
        CREDENTIAL_PROVIDER_FIELD_DESCRIPTOR, CREDENTIAL_PROVIDER_NO_DEFAULT,
        CREDENTIAL_PROVIDER_USAGE_SCENARIO, ICredentialProvider, ICredentialProvider_Impl,
        ICredentialProviderCredential, ICredentialProviderEvents, ICredentialProviderSetUserArray,
        ICredentialProviderSetUserArray_Impl, ICredentialProviderUser,
        ICredentialProviderUserArray, Identity_LocalUserProvider,
    },
};
use windows_core::{BOOL, PWSTR, Ref, Result, implement};
use zeroize::Zeroizing;

#[implement(ICredentialProvider, ICredentialProviderSetUserArray)]
#[derive(Default)]
pub struct Provider {
    /// Sign in or unlock. None before Windows has said so.
    kind: Slot<Option<KERB_LOGON_SUBMIT_TYPE>>,
    people: Slot<Vec<Person>>,
    /// Made when Windows asks how many there are, and kept so that the same
    /// number is always the same tile.
    tiles: Slot<Option<Vec<ICredentialProviderCredential>>>,
}

impl ICredentialProvider_Impl for Provider_Impl {
    fn SetUsageScenario(&self, scenario: CREDENTIAL_PROVIDER_USAGE_SCENARIO, _: u32) -> Result<()> {
        let kind = match scenario {
            CPUS_LOGON => KerbInteractiveLogon,
            CPUS_UNLOCK_WORKSTATION => KerbWorkstationUnlockLogon,
            // A changed password and the window for administrators stay with
            // Microsoft's own way.
            _ => {
                // A rejected scenario must not keep offering the previous tiles.
                self.kind.put(None);
                self.people.take();
                self.tiles.put(None);
                return Err(E_NOTIMPL.into());
            }
        };
        self.kind.put(Some(kind));
        self.tiles.put(None);
        Ok(())
    }

    /// For a password that came along with a remote connection.
    fn SetSerialization(
        &self,
        _: *const CREDENTIAL_PROVIDER_CREDENTIAL_SERIALIZATION,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Advise(&self, _: Ref<ICredentialProviderEvents>, _: usize) -> Result<()> {
        // The list of tiles never changes by itself.
        Err(E_NOTIMPL.into())
    }

    fn UnAdvise(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetFieldDescriptorCount(&self) -> Result<u32> {
        Ok(FIELDS.len() as u32)
    }

    fn GetFieldDescriptorAt(
        &self,
        number: u32,
    ) -> Result<*mut CREDENTIAL_PROVIDER_FIELD_DESCRIPTOR> {
        let field = FIELDS.get(number as usize).ok_or(E_INVALIDARG)?;
        let descriptor = CREDENTIAL_PROVIDER_FIELD_DESCRIPTOR {
            dwFieldID: number,
            cpft: field.kind,
            pszLabel: text(field.label)?,
            guidFieldType: field.meaning,
        };
        let place = room::<CREDENTIAL_PROVIDER_FIELD_DESCRIPTOR>(1)
            .inspect_err(|_| free(descriptor.pszLabel))?;
        // SAFETY: it is new room for one descriptor.
        unsafe { place.write(descriptor) };
        Ok(place)
    }

    fn GetCredentialCount(
        &self,
        count: *mut u32,
        default: *mut u32,
        sign_in_at_once: *mut BOOL,
    ) -> Result<()> {
        if count.is_null() || default.is_null() || sign_in_at_once.is_null() {
            return Err(E_POINTER.into());
        }
        let tiles = self.tiles.get().unwrap_or_else(|| self.make_tiles());
        // SAFETY: none of them is null, and Windows wants the answers there.
        unsafe {
            count.write(tiles.len() as u32);
            default.write(CREDENTIAL_PROVIDER_NO_DEFAULT);
            sign_in_at_once.write(false.into());
        }
        self.tiles.put(Some(tiles));
        Ok(())
    }

    fn GetCredentialAt(&self, number: u32) -> Result<ICredentialProviderCredential> {
        let tiles = self.tiles.get().unwrap_or_default();
        let tile = tiles.get(number as usize).ok_or(E_INVALIDARG)?;
        Ok(tile.clone())
    }
}

impl Provider {
    fn make_tiles(&self) -> Vec<ICredentialProviderCredential> {
        let Some(kind) = self.kind.get() else {
            return Vec::new();
        };
        let people = self.people.get().into_iter();
        people
            .map(|person| Tile::make(kind, person).into())
            .collect()
    }
}

impl ICredentialProviderSetUserArray_Impl for Provider_Impl {
    /// The people that Windows shows. Those with an account of Microsoft keep
    /// Microsoft's own way.
    fn SetUserArray(&self, users: Ref<ICredentialProviderUserArray>) -> Result<()> {
        // A missing list or a failed GetCount must not leave the old users
        // visible. Clear both caches before calling back into Windows.
        self.people.take();
        self.tiles.put(None);
        let users = users.ok()?;
        // SAFETY: Windows gave us this list, and every number is below its
        // length.
        let people = unsafe {
            (0..users.GetCount()?)
                .filter_map(|number| person(&users.GetAt(number).ok()?))
                .collect()
        };
        self.people.put(people);
        self.tiles.put(None);
        Ok(())
    }
}

/// None for an account that is not of this computer.
fn person(user: &ICredentialProviderUser) -> Option<Person> {
    // SAFETY: the user comes from Windows, and each text it returns is ours.
    unsafe {
        if user.GetProviderID().ok()? != Identity_LocalUserProvider {
            return None;
        }
        Some(Person {
            name: taken(user.GetStringValue(&PKEY_Identity_QualifiedUserName).ok()?),
            id: taken(user.GetSid().ok()?),
        })
    }
}

/// The text without the zero at the end. The memory goes back to Windows.
///
/// # Safety
/// `text` has to be null or a text that ends with zero and that is ours.
unsafe fn taken(text: PWSTR) -> Hidden {
    let mut letters = Vec::new();
    if !text.is_null() {
        // SAFETY: the caller promises that it ends with zero.
        letters.extend_from_slice(unsafe { text.as_wide() });
    }
    free(text);
    Zeroizing::new(letters)
}

pub fn free(text: PWSTR) {
    // SAFETY: only texts from CoTaskMemAlloc come here. Null is allowed.
    unsafe { CoTaskMemFree(Some(text.0.cast_const().cast())) };
}
