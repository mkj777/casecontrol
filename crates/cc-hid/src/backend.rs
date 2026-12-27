//! Windows' HID calls: which interfaces are present, and reading and writing one of them.
//!
//! [`paths`] and most of [`enumerate`] ask Windows alone, which knows an interface's vendor, product and usages. Only
//! the serial number comes from the device itself, in a USB transfer that takes up to 20 ms, so the caller of
//! [`enumerate`] says which interfaces are worth one. [`open`] shares the interface for reading and writing, never
//! exclusively.

use crate::info::HidDeviceInfo;
use crate::transport::{HidError, HidTransport};

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::fs::{File, OpenOptions};
    use std::io::ErrorKind;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::time::Duration;

    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
        CM_Get_Device_Interface_ListW, CR_BUFFER_SMALL, CR_SUCCESS,
    };
    use windows::Win32::Devices::HumanInterfaceDevice::{
        GUID_DEVINTERFACE_HID, HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData,
        HidD_GetAttributes, HidD_GetPreparsedData, HidD_GetSerialNumberString, HidD_SetFeature,
        HidD_SetNumInputBuffers, HidP_GetCaps, PHIDP_PREPARSED_DATA,
    };
    use windows::Win32::Foundation::{
        ERROR_DEVICE_NOT_CONNECTED, ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE,
        HANDLE, WAIT_TIMEOUT, WIN32_ERROR,
    };
    use windows::Win32::Storage::FileSystem::{
        FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, ReadFile, WriteFile,
    };
    use windows::Win32::System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResultEx, OVERLAPPED};
    use windows::Win32::System::Threading::{CreateEventW, INFINITE};
    use windows::core::{Owned, PCWSTR};

    use super::*;
    use crate::hotplug::parse_symbolic_link;

    /// How long a device may take to accept an output report, in milliseconds.
    const WRITE_WAIT: u32 = 1000;
    /// How many input reports Windows keeps for us between two reads.
    const INPUT_BUFFERS: u32 = 64;
    /// `IOCTL_HID_GET_FEATURE`, which the `windows` crate leaves out. Unlike `HidD_GetFeature` it says how long the
    /// report is.
    const GET_FEATURE: u32 = 0x000B_0192;

    fn os_error(e: &std::io::Error) -> HidError {
        if e.raw_os_error() == i32::try_from(ERROR_DEVICE_NOT_CONNECTED.0).ok() {
            HidError::Disconnected
        } else {
            HidError::Io(e.to_string())
        }
    }

    /// Why the call before failed.
    fn last_error() -> HidError {
        os_error(&std::io::Error::last_os_error())
    }

    fn failed(e: &windows::core::Error) -> HidError {
        let code = WIN32_ERROR::from_error(e).map_or(e.code().0, |code| code.0.cast_signed());
        os_error(&std::io::Error::from_raw_os_error(code))
    }

    fn handle(file: &File) -> HANDLE {
        HANDLE(file.as_raw_handle())
    }

    /// Opens an interface next to every other program that uses it. `access` 0 is enough to ask Windows about it.
    fn open_shared(path: &str, access: u32) -> std::io::Result<File> {
        OpenOptions::new()
            .access_mode(access)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
            .custom_flags(FILE_FLAG_OVERLAPPED.0)
            .open(path)
    }

    pub fn paths() -> Result<Vec<String>, HidError> {
        // A device that arrives between the two calls makes the list longer than it was: ask again.
        for _ in 0..8 {
            let mut len = 0;
            // SAFETY: `len` and the class id are live for the call; no device filter is given.
            let cr = unsafe {
                CM_Get_Device_Interface_List_SizeW(
                    &mut len,
                    &GUID_DEVINTERFACE_HID,
                    PCWSTR::null(),
                    CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
                )
            };
            if cr != CR_SUCCESS {
                return Err(HidError::Io(format!(
                    "Windows has no list of HID devices (CONFIGRET {})",
                    cr.0
                )));
            }
            let mut list = vec![0u16; len as usize];
            // SAFETY: as above; the call writes at most the length of `list`.
            let cr = unsafe {
                CM_Get_Device_Interface_ListW(
                    &GUID_DEVINTERFACE_HID,
                    PCWSTR::null(),
                    &mut list,
                    CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
                )
            };
            if cr == CR_SUCCESS {
                return Ok(list
                    .split(|c| *c == 0)
                    .filter(|path| !path.is_empty())
                    .map(String::from_utf16_lossy)
                    .collect());
            }
            if cr != CR_BUFFER_SMALL {
                return Err(HidError::Io(format!(
                    "Windows gave no list of HID devices (CONFIGRET {})",
                    cr.0
                )));
            }
        }
        Err(HidError::Io("the list of HID devices keeps changing".to_owned()))
    }

    pub fn enumerate(wanted: &dyn Fn(&HidDeviceInfo) -> bool) -> Result<Vec<HidDeviceInfo>, HidError> {
        let all = paths()?;
        let count = all.len();
        let found: Vec<HidDeviceInfo> = all
            .into_iter()
            .filter_map(|path| {
                let file = open_shared(&path, 0).ok()?;
                let mut info = describe(path, &file)?;
                if !wanted(&info) {
                    return None;
                }
                info.serial = serial(&file);
                Some(info)
            })
            .collect();
        tracing::debug!(target: "cc_hid", count, wanted = found.len(), "enumerated HID interfaces");
        Ok(found)
    }

    /// What Windows knows about an interface, without asking the device.
    fn describe(path: String, file: &File) -> Option<HidDeviceInfo> {
        let mut ids = HIDD_ATTRIBUTES {
            Size: u32::try_from(size_of::<HIDD_ATTRIBUTES>()).expect("a small struct"),
            ..Default::default()
        };
        // SAFETY: the handle is open and `ids` is live and says its size.
        if !unsafe { HidD_GetAttributes(handle(file), &mut ids) } {
            return None;
        }
        let caps = caps(file).unwrap_or_default();
        Some(HidDeviceInfo {
            interface: interface_number(&path),
            path,
            vid: ids.VendorID,
            pid: ids.ProductID,
            usage_page: caps.UsagePage,
            usage: caps.Usage,
            serial: None,
        })
    }

    /// The usages and report lengths of an interface.
    fn caps(file: &File) -> Option<HIDP_CAPS> {
        let mut data = PHIDP_PREPARSED_DATA::default();
        // SAFETY: the handle is open and `data` is live.
        if !unsafe { HidD_GetPreparsedData(handle(file), &mut data) } {
            return None;
        }
        let mut caps = HIDP_CAPS::default();
        // SAFETY: `data` came from the successful call above, is only read here and freed once.
        let status = unsafe {
            let status = HidP_GetCaps(data, &mut caps);
            HidD_FreePreparsedData(data);
            status
        };
        (status == HIDP_STATUS_SUCCESS).then_some(caps)
    }

    /// Asks the device for its serial number.
    fn serial(file: &File) -> Option<String> {
        let mut text = [0u16; 256];
        let size = u32::try_from(size_of_val(&text)).expect("a small buffer");
        // SAFETY: the handle is open and `text` is `size` writable bytes.
        if !unsafe { HidD_GetSerialNumberString(handle(file), text.as_mut_ptr().cast::<c_void>(), size) } {
            return None;
        }
        let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
        let text = String::from_utf16(&text[..end]).ok()?;
        Some(text.trim().to_owned()).filter(|t| !t.is_empty())
    }

    /// The USB interface number in a path (`…&MI_02&Col01#…`): 0 for a USB device that has only one, -1 for a device
    /// on another bus.
    fn interface_number(path: &str) -> i32 {
        let named = path
            .to_ascii_uppercase()
            .split_once("&MI_")
            .and_then(|(_, rest)| i32::from_str_radix(rest.get(..2)?, 16).ok());
        named.unwrap_or(if parse_symbolic_link(path).is_some() {
            0
        } else {
            -1
        })
    }

    pub fn open(path: &str) -> Result<Box<dyn HidTransport>, HidError> {
        // Windows keeps keyboards and mice to itself. They open without access, which is enough for feature reports.
        let file = open_shared(path, GENERIC_READ.0 | GENERIC_WRITE.0)
            .or_else(|_| open_shared(path, 0))
            .map_err(|e| match e.kind() {
                ErrorKind::NotFound | ErrorKind::InvalidInput => HidError::NotFound(path.to_owned()),
                _ => os_error(&e),
            })?;
        // SAFETY: the handle is open.
        if !unsafe { HidD_SetNumInputBuffers(handle(&file), INPUT_BUFFERS) } {
            return Err(last_error());
        }
        let caps = caps(&file).ok_or_else(last_error)?;
        let device = Device {
            input: Transfer::new(caps.InputReportByteLength)?,
            output: Transfer::new(caps.OutputReportByteLength)?,
            feature: Transfer::new(caps.FeatureReportByteLength)?,
            file,
        };
        tracing::debug!(target: "cc_hid", path, "opened HID device (shared read/write)");
        Ok(Box::new(device))
    }

    /// The report of one direction and what Windows needs to move it. While a transfer runs, Windows uses both the
    /// buffer and the `OVERLAPPED`: neither may move, change or go away before it has ended.
    struct Transfer {
        report: Vec<u8>,
        overlapped: Box<OVERLAPPED>,
        running: bool,
        /// Signalled when a transfer ends; named by `overlapped`.
        _ended: Owned<HANDLE>,
    }

    impl Transfer {
        fn new(len: u16) -> Result<Self, HidError> {
            // SAFETY: the event has no name and no attributes; it is closed once, with its owner.
            let ended = unsafe { Owned::new(CreateEventW(None, true, false, None).map_err(|e| failed(&e))?) };
            Ok(Self {
                report: vec![0; usize::from(len)],
                overlapped: Box::new(OVERLAPPED {
                    hEvent: *ended,
                    ..Default::default()
                }),
                running: false,
                _ended: ended,
            })
        }

        /// Puts `data` into the report. Windows takes only reports of the full length, so the rest is zeros.
        fn fill(&mut self, data: &[u8]) -> Result<(), HidError> {
            if data.is_empty() || data.len() > self.report.len() {
                return Err(HidError::InvalidReport {
                    expected: self.report.len(),
                    got: data.len(),
                });
            }
            self.report.fill(0);
            self.report[..data.len()].copy_from_slice(data);
            Ok(())
        }

        /// Follows up the call that started a transfer: waits for its end as [`wait`](Self::wait) does.
        fn started(
            &mut self,
            device: HANDLE,
            call: windows::core::Result<()>,
            millis: u32,
        ) -> Result<Option<usize>, HidError> {
            if let Err(e) = call
                && e.code() != ERROR_IO_PENDING.to_hresult()
            {
                return Err(failed(&e));
            }
            self.running = true;
            self.wait(device, millis)
        }

        /// The length of what the running transfer moved, or `None` if it has not ended after `millis`.
        fn wait(&mut self, device: HANDLE, millis: u32) -> Result<Option<usize>, HidError> {
            let mut moved = 0;
            // SAFETY: the handle is open, and `overlapped` is the one its running transfer was started with.
            match unsafe { GetOverlappedResultEx(device, &*self.overlapped, &mut moved, millis, false) } {
                Ok(()) => {
                    self.running = false;
                    Ok(Some(moved as usize))
                }
                Err(e)
                    if [ERROR_IO_INCOMPLETE, WIN32_ERROR(WAIT_TIMEOUT.0)]
                        .iter()
                        .any(|code| e.code() == code.to_hresult()) =>
                {
                    Ok(None)
                }
                Err(e) => {
                    self.running = false;
                    Err(failed(&e))
                }
            }
        }

        /// Ends a running transfer. Afterwards Windows no longer uses the buffers.
        fn cancel(&mut self, device: HANDLE) {
            if self.running {
                // SAFETY: as in `wait`. The call fails if the transfer ended by itself just now, which is as good.
                let _ = unsafe { CancelIoEx(device, Some(&*self.overlapped)) };
                let _ = self.wait(device, INFINITE);
            }
        }
    }

    /// An open interface. Used from one thread at a time.
    struct Device {
        file: File,
        input: Transfer,
        output: Transfer,
        feature: Transfer,
    }

    // SAFETY: what keeps this from being `Send` by itself are the event handles in the transfers. They belong to this
    // device alone, and a handle may be used and closed from any thread.
    unsafe impl Send for Device {}

    impl Drop for Device {
        fn drop(&mut self) {
            let device = handle(&self.file);
            for transfer in [&mut self.input, &mut self.output, &mut self.feature] {
                transfer.cancel(device);
            }
        }
    }

    fn millis(timeout: Duration) -> u32 {
        u32::try_from(timeout.as_millis())
            .unwrap_or(INFINITE)
            .min(INFINITE - 1)
    }

    impl HidTransport for Device {
        fn write(&mut self, data: &[u8]) -> Result<usize, HidError> {
            let device = handle(&self.file);
            let output = &mut self.output;
            output.fill(data)?;
            // SAFETY: the handle is open. The report and the OVERLAPPED stay in place until the transfer has ended:
            // `started` or `cancel` sees to that before this returns.
            let call = unsafe {
                WriteFile(
                    device,
                    Some(&output.report),
                    None,
                    Some(&raw mut *output.overlapped),
                )
            };
            if output.started(device, call, WRITE_WAIT)?.is_none() {
                output.cancel(device);
                return Err(HidError::Io(
                    "the device did not take the report within a second".to_owned(),
                ));
            }
            Ok(data.len())
        }

        fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, HidError> {
            let device = handle(&self.file);
            let input = &mut self.input;
            let read = if input.running {
                input.wait(device, millis(timeout))?
            } else {
                input.report.fill(0);
                // SAFETY: as in `write`. A read that outlasts this call stays `running`: nothing touches the report or
                // the OVERLAPPED until a later call or `drop` has seen its end.
                let call = unsafe {
                    ReadFile(
                        device,
                        Some(&mut input.report),
                        None,
                        Some(&raw mut *input.overlapped),
                    )
                };
                input.started(device, call, millis(timeout))?
            };
            // Without a report in time the read goes on, and the next call gets what arrives in between.
            let Some(len) = read.filter(|len| *len > 0) else {
                return Err(HidError::Timeout);
            };
            // Windows puts an id of 0 before the reports of a device that has none.
            let report = match &input.report[..len] {
                [0, rest @ ..] => rest,
                numbered => numbered,
            };
            let n = report.len().min(buf.len());
            buf[..n].copy_from_slice(&report[..n]);
            Ok(n)
        }

        fn send_feature_report(&mut self, data: &[u8]) -> Result<(), HidError> {
            self.feature.fill(data)?;
            let report = &self.feature.report;
            let len = u32::try_from(report.len()).expect("a report length is 16 bits");
            // SAFETY: the handle is open and `report` is `len` readable bytes; the call returns when it is done.
            if unsafe { HidD_SetFeature(handle(&self.file), report.as_ptr().cast::<c_void>(), len) } {
                Ok(())
            } else {
                Err(last_error())
            }
        }

        fn get_feature_report(&mut self, buf: &mut [u8]) -> Result<usize, HidError> {
            let device = handle(&self.file);
            let len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
            let at = buf.as_mut_ptr().cast::<c_void>();
            // SAFETY: the handle is open and `buf` is `len` bytes to read and write. The transfer has ended before this
            // returns, because `started` waits without a limit.
            let call = unsafe {
                DeviceIoControl(
                    device,
                    GET_FEATURE,
                    Some(at),
                    len,
                    Some(at),
                    len,
                    None,
                    Some(&raw mut *self.feature.overlapped),
                )
            };
            let len = self.feature.started(device, call, INFINITE)?.unwrap_or(0);
            // The id of a device without numbered reports is in the buffer but not in the length.
            Ok(len + usize::from(buf.first() == Some(&0)))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn timeout_is_capped() {
            assert_eq!(millis(Duration::from_millis(250)), 250);
            assert_eq!(millis(Duration::ZERO), 0);
            assert_eq!(millis(Duration::from_secs(u64::MAX)), INFINITE - 1);
        }

        #[test]
        fn disconnect_error_maps() {
            let gone = windows::core::Error::from_hresult(ERROR_DEVICE_NOT_CONNECTED.to_hresult());
            assert_eq!(failed(&gone), HidError::Disconnected);
            let denied = windows::core::Error::from_hresult(WIN32_ERROR(5).to_hresult());
            assert!(matches!(failed(&denied), HidError::Io(text) if text.ends_with("(os error 5)")));
        }

        #[test]
        fn interface_number_comes_from_the_path() {
            let of = |ids: &str| {
                interface_number(&format!(
                    r"\\?\HID#{ids}#a&39103f03&0&0002#{{4d1e55b2-f16f-11cf-88cb-001111000030}}"
                ))
            };
            assert_eq!(of("VID_046D&PID_0A78&MI_02&Col03"), 2);
            assert_eq!(of("vid_046d&pid_0a78&mi_0a"), 10);
            assert_eq!(of("VID_1462&PID_7D75"), 0);
            assert_eq!(of("VID_1462&PID_7D75&MI_"), 0);
            assert_eq!(
                of("{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&02046d_PID&b342"),
                -1
            );
        }

        #[test]
        fn a_report_is_padded_and_never_cut() {
            let mut t = Transfer::new(4).expect("an event");
            t.report.fill(0xFF);
            t.fill(&[1, 2]).expect("fits");
            assert_eq!(t.report, [1, 2, 0, 0]);
            assert_eq!(
                t.fill(&[0; 5]),
                Err(HidError::InvalidReport { expected: 4, got: 5 })
            );
            assert!(t.fill(&[]).is_err());
            assert_eq!(t.report, [1, 2, 0, 0], "a refused report changes nothing");
        }

        #[test]
        fn listing_finds_the_same_interfaces_from_several_threads() {
            // Lists only; never opens a device for reading or writing.
            let threads: Vec<_> = (0..4)
                .map(|_| std::thread::spawn(|| enumerate(&|_| true).map(|l| l.len())))
                .collect();
            for t in threads {
                t.join().expect("no panic").expect("a list");
            }
            let all = paths().expect("a list");
            for info in enumerate(&|_| true).expect("a list") {
                assert!(
                    all.contains(&info.path),
                    "{} is not in the list of paths",
                    info.path
                );
            }
            assert_eq!(enumerate(&|_| false), Ok(Vec::new()));
        }

        #[test]
        fn open_bad_path_fails_without_panicking() {
            assert!(matches!(open("not\0a path"), Err(HidError::NotFound(_))));
            assert!(matches!(
                open(r"\\?\HID#VID_0000&PID_0000#none"),
                Err(HidError::NotFound(_))
            ));
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    const WINDOWS_ONLY: HidError = HidError::Unsupported("HID access is only implemented on Windows");

    pub fn paths() -> Result<Vec<String>, HidError> {
        Err(WINDOWS_ONLY)
    }

    pub fn enumerate(_wanted: &dyn Fn(&HidDeviceInfo) -> bool) -> Result<Vec<HidDeviceInfo>, HidError> {
        Err(WINDOWS_ONLY)
    }

    pub fn open(_path: &str) -> Result<Box<dyn HidTransport>, HidError> {
        Err(WINDOWS_ONLY)
    }
}

/// The path of every HID interface present. Asks only Windows and takes well under a millisecond.
///
/// On non-Windows platforms returns [`HidError::Unsupported`].
pub fn paths() -> Result<Vec<String>, HidError> {
    imp::paths()
}

/// The HID interfaces present that `wanted` picks, in one fresh pass.
///
/// `wanted` sees everything but the serial number: that one is asked of the device, and only for the interfaces it
/// picks. Never opens a device for reading or writing. On non-Windows platforms returns [`HidError::Unsupported`].
pub fn enumerate(wanted: impl Fn(&HidDeviceInfo) -> bool) -> Result<Vec<HidDeviceInfo>, HidError> {
    imp::enumerate(&wanted)
}

/// Open the HID interface at `path` for shared read/write access (never exclusive).
///
/// A read that returns no data within its timeout is [`HidError::Timeout`]; the report is not lost, the next read gets
/// it. On non-Windows platforms returns [`HidError::Unsupported`].
pub fn open(path: &str) -> Result<Box<dyn HidTransport>, HidError> {
    imp::open(path)
}
