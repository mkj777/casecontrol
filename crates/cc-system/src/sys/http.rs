//! WinHTTP, used synchronously.

use std::ffi::c_void;
use std::mem::size_of;
use std::time::{Duration, Instant};

use windows::Win32::Networking::WinHttp::{
    URL_COMPONENTS, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3, WINHTTP_INTERNET_SCHEME_HTTPS,
    WINHTTP_OPTION_SECURE_PROTOCOLS, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts,
};
use windows::Win32::System::Diagnostics::Debug::{
    FORMAT_MESSAGE_FROM_HMODULE, FORMAT_MESSAGE_IGNORE_INSERTS, FormatMessageW,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use crate::Error;

/// How long a single step (connecting, sending, waiting for the next bytes) may take, in milliseconds.
const STEP_TIMEOUT: i32 = 30_000;

/// An open WinHTTP handle.
struct Handle(*mut c_void);

impl Handle {
    fn new(call: &'static str, raw: *mut c_void) -> Result<Self, Error> {
        if raw.is_null() {
            Err(failure(call, &windows::core::Error::from_thread()))
        } else {
            Ok(Self(raw))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is open and only this value has it.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// The error of a failed call, in words a person can use. WinHTTP keeps its messages in its own library, not with
/// those of the system.
fn failure(call: &'static str, e: &windows::core::Error) -> Error {
    let code = e.code().0 as u32 & 0xFFFF;
    let mut text = [0u16; 512];
    // SAFETY: the library is loaded, since one of its functions was just called; the buffer lives through the call and
    // is passed with its length.
    let len = unsafe {
        let library = GetModuleHandleW(w!("winhttp.dll")).unwrap_or_default();
        FormatMessageW(
            FORMAT_MESSAGE_FROM_HMODULE | FORMAT_MESSAGE_IGNORE_INSERTS,
            Some(library.0.cast_const()),
            code,
            0,
            PWSTR(text.as_mut_ptr()),
            text.len() as u32,
            None,
        )
    };
    match String::from_utf16_lossy(&text[..len as usize]).trim() {
        "" => Error::win32(call, e),
        text => Error::Invalid(format!("{text} ({code})")),
    }
}

pub fn get(url: &str, accept: &str, timeout: Duration, limit: usize) -> Result<(u32, Vec<u8>), Error> {
    let deadline = Instant::now() + timeout;
    let failed = |call| move |e: windows::core::Error| failure(call, &e);
    let wide: Vec<u16> = url.encode_utf16().collect();
    let mut host = [0u16; 256];
    let mut path = vec![0u16; 2048];
    let mut parts = URL_COMPONENTS {
        dwStructSize: size_of::<URL_COMPONENTS>() as u32,
        lpszHostName: PWSTR(host.as_mut_ptr()),
        dwHostNameLength: host.len() as u32,
        // Without a buffer of its own, a query (`?…`) stays part of the path.
        lpszUrlPath: PWSTR(path.as_mut_ptr()),
        dwUrlPathLength: path.len() as u32,
        ..URL_COMPONENTS::default()
    };
    // SAFETY: `parts` names two buffers with their lengths; both live through the call.
    unsafe { WinHttpCrackUrl(&wide, 0, &mut parts) }.map_err(failed("WinHttpCrackUrl"))?;
    if parts.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS {
        return Err(Error::Invalid(format!("not an HTTPS address: {url}")));
    }
    let accept = HSTRING::from(accept);
    let accepts = [PCWSTR(accept.as_ptr()), PCWSTR::null()];
    // SAFETY: strings, lists and out-parameters live through the calls that use them; the handles are open and are
    // closed in reverse order when this returns.
    unsafe {
        let session = Handle::new(
            "WinHttpOpen",
            WinHttpOpen(
                w!("CaseControl"),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            ),
        )?;
        WinHttpSetTimeouts(session.0, STEP_TIMEOUT, STEP_TIMEOUT, STEP_TIMEOUT, STEP_TIMEOUT)
            .map_err(failed("WinHttpSetTimeouts"))?;
        let protocols =
            (WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3).to_ne_bytes();
        WinHttpSetOption(Some(session.0), WINHTTP_OPTION_SECURE_PROTOCOLS, Some(&protocols))
            .map_err(failed("WinHttpSetOption"))?;
        let connection = Handle::new(
            "WinHttpConnect",
            WinHttpConnect(session.0, PCWSTR(host.as_ptr()), parts.nPort, 0),
        )?;
        // Redirects are followed, but never from HTTPS to HTTP: that is WinHTTP's own rule.
        let request = Handle::new(
            "WinHttpOpenRequest",
            WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                PCWSTR(path.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                accepts.as_ptr(),
                WINHTTP_FLAG_SECURE,
            ),
        )?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(failed("WinHttpSendRequest"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(failed("WinHttpReceiveResponse"))?;
        let mut status = 0u32;
        let mut len = size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut len,
            std::ptr::null_mut(),
        )
        .map_err(failed("WinHttpQueryHeaders"))?;
        let mut body = Vec::new();
        let mut part = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0u32;
            WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut read)
                .map_err(failed("WinHttpReadData"))?;
            if read == 0 {
                return Ok((status, body));
            }
            body.extend_from_slice(&part[..read as usize]);
            if body.len() > limit {
                return Err(Error::Invalid(format!("the answer is longer than {limit} bytes")));
            }
            if Instant::now() > deadline {
                return Err(Error::Invalid(format!(
                    "the answer took longer than {} s",
                    timeout.as_secs()
                )));
            }
        }
    }
}
