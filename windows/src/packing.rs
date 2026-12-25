//! The name and the password as one block, which Windows hands to the part that
//! checks them.
use windows::Win32::{
    Foundation::NTSTATUS,
    Security::{
        Authentication::Identity::{
            KERB_INTERACTIVE_UNLOCK_LOGON, KERB_LOGON_SUBMIT_TYPE, LSA_STRING, LsaConnectUntrusted,
            LsaDeregisterLogonProcess, LsaLookupAuthenticationPackage,
        },
        Credentials::CredProtectW,
    },
};
use windows_core::{PSTR, PWSTR, Result};
use zeroize::Zeroizing;

/// Text that is wiped when it is no longer needed.
pub type Hidden = Zeroizing<Vec<u16>>;

/// The parts of `COMPUTER\person`.
pub fn split(name: &[u16]) -> (&[u16], &[u16]) {
    let mut parts = name.splitn(2, |letter| *letter == u16::from(b'\\'));
    match (parts.next(), parts.next()) {
        (Some(computer), Some(person)) => (computer, person),
        _ => (&[], name),
    }
}

/// Everything in one piece. Where Windows expects the place of a text in
/// memory, there is its distance from the start. None when a text is longer
/// than Windows allows.
pub fn pack(
    kind: KERB_LOGON_SUBMIT_TYPE,
    computer: &[u16],
    person: &[u16],
    password: &[u16],
) -> Option<Zeroizing<Vec<u8>>> {
    let texts = [computer, person, password];
    let mut start = size_of::<KERB_INTERACTIVE_UNLOCK_LOGON>();
    let sizes = texts.iter().map(|text| size_of_val(*text));
    let size = sizes.fold(start, usize::saturating_add);
    // All the room at once. A growing list leaves copies of the password behind.
    let mut block = Zeroizing::new(Vec::with_capacity(size));
    block.resize(start, 0);
    let logon = block.as_mut_ptr().cast::<KERB_INTERACTIVE_UNLOCK_LOGON>();
    // SAFETY: the block starts with room for this structure. Each value is
    // written on its own, so that the gaps between them stay zero.
    unsafe {
        (&raw mut (*logon).Logon.MessageType).write_unaligned(kind);
        let places = [
            &raw mut (*logon).Logon.LogonDomainName,
            &raw mut (*logon).Logon.UserName,
            &raw mut (*logon).Logon.Password,
        ];
        for (place, text) in places.into_iter().zip(texts) {
            let length = u16::try_from(size_of_val(text)).ok()?;
            (&raw mut (*place).Length).write_unaligned(length);
            (&raw mut (*place).MaximumLength).write_unaligned(length);
            (&raw mut (*place).Buffer).write_unaligned(PWSTR(start as *mut u16));
            start = start.checked_add(usize::from(length))?;
        }
    }
    for text in texts {
        block.extend(text.iter().flat_map(|letter| letter.to_le_bytes()));
    }
    Some(block)
}

/// The password in a form that only Windows itself can read again. The result
/// has no zero at the end.
pub fn protect(password: &Hidden) -> Result<Hidden> {
    if password.is_empty() {
        return Ok(password.clone());
    }
    let mut open = Zeroizing::new(Vec::with_capacity(password.len().saturating_add(1)));
    open.extend_from_slice(password);
    open.push(0);
    let mut length = 0;
    // SAFETY: with a length of zero it writes nothing and only says how much
    // room it needs. That counts as an error, which is why it is left alone.
    let _ = unsafe { CredProtectW(false, &open, PWSTR::null(), &mut length, None) };
    let mut closed: Hidden = Zeroizing::new(vec![0; length as usize]);
    // SAFETY: the room is as long as Windows asked for.
    unsafe { CredProtectW(false, &open, PWSTR(closed.as_mut_ptr()), &mut length, None) }?;
    if let Some(end) = closed.iter().position(|letter| *letter == 0) {
        closed.truncate(end);
    }
    Ok(closed)
}

/// The number of the part of Windows that checks passwords.
pub fn checker() -> Result<u32> {
    let mut name = *b"Negotiate";
    let length = name.len() as u16;
    let name = LSA_STRING {
        Length: length,
        MaximumLength: length,
        Buffer: PSTR(name.as_mut_ptr()),
    };
    let mut link = Default::default();
    let mut number = 0;
    // SAFETY: every place lives until the end of this function, and the link is
    // closed again.
    unsafe {
        LsaConnectUntrusted(&mut link).ok()?;
        let found: NTSTATUS = LsaLookupAuthenticationPackage(link, &name, &mut number);
        let _ = LsaDeregisterLogonProcess(link);
        found.ok()?;
    }
    Ok(number)
}
