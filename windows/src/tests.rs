//! Does what the sign-in screen of Windows does with a provider.
use crate::{
    DllGetClassObject, PROVIDER,
    memory::text,
    packing::{pack, split},
};
use std::{ffi::c_void, ptr::null_mut};
use windows::Win32::{
    Foundation::{
        CloseHandle, E_INVALIDARG, E_NOTIMPL, HANDLE, LUID, NTSTATUS, PROPERTYKEY, STATUS_SUCCESS,
    },
    Graphics::Gdi::DeleteObject,
    Security::{
        Authentication::Identity::{
            KERB_INTERACTIVE_UNLOCK_LOGON, KerbInteractiveLogon, LSA_STRING, LsaConnectUntrusted,
            LsaDeregisterLogonProcess, LsaFreeReturnBuffer, LsaLogonUser, SECURITY_LOGON_TYPE,
        },
        Credentials::STATUS_LOGON_FAILURE,
        QUOTA_LIMITS, TOKEN_SOURCE,
    },
    Storage::EnhancedStorage::PKEY_Identity_QualifiedUserName,
    System::Com::{IClassFactory, StructuredStorage::PROPVARIANT},
    UI::Shell::{
        CPGSR_NO_CREDENTIAL_NOT_FINISHED, CPGSR_RETURN_CREDENTIAL_FINISHED, CPSI_ERROR,
        CPUS_CREDUI, CPUS_LOGON, CREDENTIAL_PROVIDER_ACCOUNT_OPTIONS,
        CREDENTIAL_PROVIDER_NO_DEFAULT, ICredentialProvider, ICredentialProviderCredential,
        ICredentialProviderCredential2, ICredentialProviderSetUserArray, ICredentialProviderUser,
        ICredentialProviderUser_Impl, ICredentialProviderUserArray,
        ICredentialProviderUserArray_Impl, Identity_LocalUserProvider,
    },
};
use windows_core::{BOOL, GUID, HSTRING, Interface, PCWSTR, PSTR, PWSTR, Result, implement};

const PASSWORD: u32 = 2;

/// A made-up person in the list of Windows.
#[implement(ICredentialProviderUser)]
struct User {
    name: String,
    from: GUID,
}

impl ICredentialProviderUser_Impl for User_Impl {
    fn GetSid(&self) -> Result<PWSTR> {
        text("S-1-5-21-1-2-3-1001")
    }

    fn GetProviderID(&self) -> Result<GUID> {
        Ok(self.from)
    }

    fn GetStringValue(&self, key: *const PROPERTYKEY) -> Result<PWSTR> {
        // SAFETY: the provider passes the place of a constant.
        if unsafe { key.read() } != PKEY_Identity_QualifiedUserName {
            return Err(E_INVALIDARG.into());
        }
        text(&self.name)
    }

    fn GetValue(&self, _: *const PROPERTYKEY) -> Result<PROPVARIANT> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(ICredentialProviderUserArray)]
struct Users(Vec<ICredentialProviderUser>);

impl ICredentialProviderUserArray_Impl for Users_Impl {
    fn SetProviderFilter(&self, _: *const GUID) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetAccountOptions(&self) -> Result<CREDENTIAL_PROVIDER_ACCOUNT_OPTIONS> {
        Ok(CREDENTIAL_PROVIDER_ACCOUNT_OPTIONS(0))
    }

    fn GetCount(&self) -> Result<u32> {
        Ok(self.0.len() as u32)
    }

    fn GetAt(&self, number: u32) -> Result<ICredentialProviderUser> {
        Ok(self.0.get(number as usize).ok_or(E_INVALIDARG)?.clone())
    }
}

/// The provider as Windows gets it, for one person of this computer and one
/// with an account from somewhere else.
fn provider(name: &str) -> Result<ICredentialProvider> {
    let user = |name: &str, from| {
        User {
            name: name.to_owned(),
            from,
        }
        .into()
    };
    let users = vec![
        user("elsewhere\\grace", GUID::zeroed()),
        user(name, Identity_LocalUserProvider),
    ];
    let users: ICredentialProviderUserArray = Users(users).into();
    let mut factory: *mut c_void = null_mut();
    // SAFETY: all the places live until the end of this function.
    unsafe {
        DllGetClassObject(&PROVIDER, &IClassFactory::IID, &mut factory).ok()?;
        let factory = IClassFactory::from_raw(factory);
        let provider: ICredentialProvider = factory.CreateInstance(None)?;
        provider.SetUsageScenario(CPUS_LOGON, 0)?;
        provider
            .cast::<ICredentialProviderSetUserArray>()?
            .SetUserArray(&users)?;
        Ok(provider)
    }
}

fn tiles(provider: &ICredentialProvider) -> Result<u32> {
    let (mut count, mut default, mut at_once) = (9, 9, BOOL(1));
    // SAFETY: the places live until the call is over.
    unsafe { provider.GetCredentialCount(&mut count, &mut default, &mut at_once) }?;
    assert_eq!(
        (default, at_once.as_bool()),
        (CREDENTIAL_PROVIDER_NO_DEFAULT, false)
    );
    Ok(count)
}

#[test]
fn only_people_of_this_computer_get_a_tile() -> Result<()> {
    let provider = provider("PC\\ada")?;
    assert_eq!(tiles(&provider)?, 1);
    // SAFETY: plain calls, and the texts are only read.
    unsafe {
        let tile = provider.GetCredentialAt(0)?;
        assert!(tile == provider.GetCredentialAt(0)?);
        assert!(provider.GetCredentialAt(1).is_err());
        let id = tile
            .cast::<ICredentialProviderCredential2>()?
            .GetUserSid()?;
        assert_eq!(id.to_string().ok().as_deref(), Some("S-1-5-21-1-2-3-1001"));
        // The window that asks for an administrator stays with Microsoft.
        assert!(provider.SetUsageScenario(CPUS_CREDUI, 0).is_err());
        assert!(provider.GetCredentialAt(0).is_err());
        assert_eq!(tiles(&provider)?, 0);
    }
    Ok(())
}

#[test]
fn failed_user_refresh_drops_the_old_tiles_and_can_recover() -> Result<()> {
    let provider = provider("PC\\ada")?;
    let list = provider.cast::<ICredentialProviderSetUserArray>()?;
    let replacement: ICredentialProviderUserArray = Users(vec![
        User {
            name: "PC\\grace".into(),
            from: Identity_LocalUserProvider,
        }
        .into(),
    ])
    .into();
    assert_eq!(tiles(&provider)?, 1);
    // SAFETY: this is an in-process fixture. A missing array must be rejected.
    unsafe {
        let first = provider.GetCredentialAt(0)?;
        assert!(list.SetUserArray(None).is_err());
        assert!(provider.GetCredentialAt(0).is_err());
        assert_eq!(tiles(&provider)?, 0);
        list.SetUserArray(&replacement)?;
        assert_eq!(tiles(&provider)?, 1);
        assert!(first != provider.GetCredentialAt(0)?);
    }
    Ok(())
}

#[test]
fn every_field_can_be_drawn() -> Result<()> {
    let provider = provider("PC\\ada")?;
    tiles(&provider)?;
    // SAFETY: the descriptor is ours to read, and the picture ours to delete.
    unsafe {
        let count = provider.GetFieldDescriptorCount()?;
        assert!(provider.GetFieldDescriptorAt(count).is_err());
        let tile = provider.GetCredentialAt(0)?;
        for number in 0..count {
            let field = provider.GetFieldDescriptorAt(number)?.read();
            assert_eq!(field.dwFieldID, number);
            assert!(!field.pszLabel.to_string().unwrap_or_default().is_empty());
            let (mut shown, mut state) = Default::default();
            tile.GetFieldState(number, &mut shown, &mut state)?;
        }
        assert!(DeleteObject(tile.GetBitmapValue(1)?.into()).as_bool());
        assert_eq!(tile.GetSubmitButtonValue(3)?, PASSWORD);
        assert!(tile.GetStringValue(0).is_ok());
        assert!(tile.GetBitmapValue(0).is_err());
    }
    Ok(())
}

#[test]
fn the_typed_password_does_not_come_back() -> Result<()> {
    let provider = provider("PC\\ada")?;
    tiles(&provider)?;
    // SAFETY: plain calls with texts that live long enough.
    unsafe {
        let tile = provider.GetCredentialAt(0)?;
        tile.SetStringValue(PASSWORD, &HSTRING::from("open sesame"))?;
        assert_eq!(
            tile.GetStringValue(PASSWORD)?.to_string().ok().as_deref(),
            Some("")
        );
        assert!(tile.SetStringValue(0, PCWSTR::null()).is_err());
    }
    Ok(())
}

#[test]
fn the_parts_of_the_block_are_where_it_says() {
    let wide = |text: &str| text.encode_utf16().collect::<Vec<_>>();
    let name = wide("PC\\ada");
    let (computer, person) = split(&name);
    let block = pack(KerbInteractiveLogon, computer, person, &wide("a€ 🔑")).unwrap();
    // SAFETY: the block starts with this structure.
    let logon = unsafe {
        block
            .as_ptr()
            .cast::<KERB_INTERACTIVE_UNLOCK_LOGON>()
            .read_unaligned()
    }
    .Logon;
    let part = |place: windows::Win32::Security::Authentication::Identity::LSA_UNICODE_STRING| {
        let start = place.Buffer.0 as usize;
        let bytes = &block[start..start + usize::from(place.Length)];
        let (letters, rest) = bytes.as_chunks::<2>();
        assert!(rest.is_empty());
        String::from_utf16(
            &letters
                .iter()
                .copied()
                .map(u16::from_le_bytes)
                .collect::<Vec<_>>(),
        )
        .unwrap()
    };
    assert_eq!(logon.MessageType, KerbInteractiveLogon);
    assert_eq!(part(logon.LogonDomainName), "PC");
    assert_eq!(part(logon.UserName), "ada");
    assert_eq!(part(logon.Password), "a€ 🔑");
    assert_eq!(split(&wide("ada")).1, wide("ada"));
    assert!(pack(KerbInteractiveLogon, &[], &[], &vec![65; 40_000]).is_none());
}

/// Hands the block to the part of Windows that checks passwords, as the
/// sign-in screen does.
fn sign_in(tile: &ICredentialProviderCredential) -> Result<NTSTATUS> {
    let (mut answer, mut block) = Default::default();
    let (mut message, mut icon) = (PWSTR::null(), CPSI_ERROR);
    let mut origin = *b"test";
    let origin = LSA_STRING {
        Length: 4,
        MaximumLength: 4,
        Buffer: PSTR(origin.as_mut_ptr()),
    };
    let source = TOKEN_SOURCE {
        SourceName: b"wiz-test".map(|letter| letter as i8),
        ..Default::default()
    };
    let (mut link, mut token) = (HANDLE::default(), HANDLE::default());
    let (mut profile, mut length) = (null_mut(), 0);
    let (mut number, mut limits, mut more) = (LUID::default(), QUOTA_LIMITS::default(), 0);
    // SAFETY: every place lives until the end of this function, and what
    // Windows opened is closed again.
    unsafe {
        tile.GetSerialization(&mut answer, &mut block, &mut message, &mut icon)?;
        assert_ne!(answer, CPGSR_NO_CREDENTIAL_NOT_FINISHED);
        assert_eq!(answer, CPGSR_RETURN_CREDENTIAL_FINISHED);
        assert_eq!(block.clsidCredentialProvider, PROVIDER);
        assert!(message.is_null());
        LsaConnectUntrusted(&mut link).ok()?;
        let result = LsaLogonUser(
            link,
            &origin,
            SECURITY_LOGON_TYPE::Interactive,
            block.ulAuthenticationPackage,
            block.rgbSerialization.cast_const().cast(),
            block.cbSerialization,
            None,
            &source,
            &mut profile,
            &mut length,
            &mut number,
            &mut token,
            &mut limits,
            &mut more,
        );
        let _ = LsaDeregisterLogonProcess(link);
        if result == STATUS_SUCCESS {
            CloseHandle(token)?;
            let _ = LsaFreeReturnBuffer(profile);
        }
        tile.ReportResult(result, NTSTATUS(more), &mut message, &mut icon)?;
        Ok(result)
    }
}

/// Needs an account that exists, in WIZ_TEST_USER and WIZ_TEST_PASSWORD. Only
/// a computer that is thrown away afterwards should have such an account.
#[test]
#[ignore = "needs an account made for it"]
fn windows_accepts_the_right_password_only() -> Result<()> {
    let from = |name| std::env::var(name).unwrap();
    let name = format!("{}\\{}", from("COMPUTERNAME"), from("WIZ_TEST_USER"));
    let provider = provider(&name)?;
    tiles(&provider)?;
    // SAFETY: plain calls with texts that live long enough.
    unsafe {
        let tile = provider.GetCredentialAt(0)?;
        tile.SetStringValue(PASSWORD, &HSTRING::from("not the password"))?;
        assert_eq!(sign_in(&tile)?, STATUS_LOGON_FAILURE);
        // The wrong one is gone, so this is an empty password.
        assert_ne!(sign_in(&tile)?, STATUS_SUCCESS);
        tile.SetStringValue(PASSWORD, &HSTRING::from(from("WIZ_TEST_PASSWORD")))?;
        assert_eq!(sign_in(&tile)?, STATUS_SUCCESS);
        assert_ne!(sign_in(&tile)?, STATUS_SUCCESS);
    }
    Ok(())
}
