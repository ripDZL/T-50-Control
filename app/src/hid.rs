//! Minimal Win32 HID transport for feature reports (SetupAPI + HidD_Set/GetFeature).
//! No C dependencies. On non-Windows builds a stub reports "unsupported"
//! (the `check-win` feature type-checks the real code on any host).

#[derive(Clone, Debug)]
pub struct DeviceInfo {
    pub path: Vec<u16>,
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub input_len: usize,
    pub feature_len: usize,
}

impl DeviceInfo {
    pub fn path_lossy(&self) -> String {
        String::from_utf16_lossy(&self.path[..self.path.len().saturating_sub(1)])
    }
}

#[cfg(any(windows, feature = "check-win"))]
mod imp {
    use super::DeviceInfo;
    use std::io;
    use std::mem::{size_of, zeroed};
    use std::ptr::{null, null_mut};

    use windows_sys::core::GUID;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
        SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, HDEVINFO, SP_DEVICE_INTERFACE_DATA,
        SP_DEVICE_INTERFACE_DETAIL_DATA_W,
    };
    use windows_sys::Win32::Devices::HumanInterfaceDevice::{
        HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetFeature, HidD_GetHidGuid, HidD_GetPreparsedData,
        HidD_SetFeature, HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, PHIDP_PREPARSED_DATA,
    };
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};

    struct Handle(HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
                unsafe { CloseHandle(self.0) };
            }
        }
    }

    // Win32 HID handles may be used from any thread.
    unsafe impl Send for Handle {}

    fn open_path(path: &[u16], access: u32) -> io::Result<Handle> {
        let h = unsafe {
            CreateFileW(path.as_ptr(), access, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut())
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Handle(h))
    }

    /// Lists all present HID interfaces with their top-level collection caps.
    pub fn enumerate() -> Vec<DeviceInfo> {
        let mut out = Vec::new();
        unsafe {
            let mut guid: GUID = zeroed();
            HidD_GetHidGuid(&mut guid);
            let set = SetupDiGetClassDevsW(&guid, null(), null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
            if set == INVALID_HANDLE_VALUE as isize {
                return out;
            }
            let mut index = 0u32;
            loop {
                let mut iface: SP_DEVICE_INTERFACE_DATA = zeroed();
                iface.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
                if SetupDiEnumDeviceInterfaces(set, null(), &guid, index, &mut iface) == 0 {
                    break;
                }
                index += 1;
                if let Some(path) = interface_path(set, &iface) {
                    if let Some(info) = query(&path) {
                        out.push(info);
                    }
                }
            }
            SetupDiDestroyDeviceInfoList(set);
        }
        out
    }

    unsafe fn interface_path(set: HDEVINFO, iface: &SP_DEVICE_INTERFACE_DATA) -> Option<Vec<u16>> {
        let mut required = 0u32;
        SetupDiGetDeviceInterfaceDetailW(set, iface, null_mut(), 0, &mut required, null_mut());
        if required == 0 {
            return None;
        }
        // u64 backing store keeps the struct aligned.
        let mut buf = vec![0u64; (required as usize).div_ceil(8)];
        let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
        (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
        if SetupDiGetDeviceInterfaceDetailW(set, iface, detail, required, null_mut(), null_mut()) == 0 {
            return None;
        }
        let start = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
        let max = (required as usize - std::mem::offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath)) / 2;
        let mut path = Vec::with_capacity(max);
        for i in 0..max {
            let c = *start.add(i);
            path.push(c);
            if c == 0 {
                break;
            }
        }
        if path.last() != Some(&0) {
            path.push(0);
        }
        Some(path)
    }

    /// Opens with zero access (works for mouse collections too) to read VID/PID and caps.
    fn query(path: &[u16]) -> Option<DeviceInfo> {
        let h = open_path(path, 0).ok()?;
        unsafe {
            let mut attr: HIDD_ATTRIBUTES = zeroed();
            attr.Size = size_of::<HIDD_ATTRIBUTES>() as u32;
            if HidD_GetAttributes(h.0, &mut attr) == 0 {
                return None;
            }
            let mut pp: PHIDP_PREPARSED_DATA = 0;
            if HidD_GetPreparsedData(h.0, &mut pp) == 0 {
                return None;
            }
            let mut caps: HIDP_CAPS = zeroed();
            let status = HidP_GetCaps(pp, &mut caps);
            HidD_FreePreparsedData(pp);
            if status != HIDP_STATUS_SUCCESS {
                return None;
            }
            Some(DeviceInfo {
                path: path.to_vec(),
                vid: attr.VendorID,
                pid: attr.ProductID,
                usage_page: caps.UsagePage,
                usage: caps.Usage,
                input_len: caps.InputReportByteLength as usize,
                feature_len: caps.FeatureReportByteLength as usize,
            })
        }
    }

    pub struct HidDevice {
        h: Handle,
        feature_len: usize,
    }

    impl HidDevice {
        /// The official driver opens this collection GENERIC_WRITE only; try
        /// read+write first, then write-only.
        pub fn open(info: &DeviceInfo) -> io::Result<HidDevice> {
            let h = open_path(&info.path, GENERIC_READ | GENERIC_WRITE).or_else(|_| open_path(&info.path, GENERIC_WRITE))?;
            Ok(HidDevice { h, feature_len: info.feature_len })
        }

        fn buffer(&self, data: &[u8]) -> Vec<u8> {
            let mut buf = vec![0u8; self.feature_len.max(data.len())];
            buf[..data.len()].copy_from_slice(data);
            buf
        }

        /// `data[0]` is the report ID.
        pub fn set_feature(&self, data: &[u8]) -> io::Result<()> {
            let mut buf = self.buffer(data);
            if unsafe { HidD_SetFeature(self.h.0, buf.as_mut_ptr() as _, buf.len() as u32) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        pub fn get_feature(&self, report_id: u8) -> io::Result<Vec<u8>> {
            let mut buf = self.buffer(&[report_id]);
            if unsafe { HidD_GetFeature(self.h.0, buf.as_mut_ptr() as _, buf.len() as u32) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(buf)
        }
    }
}

#[cfg(not(any(windows, feature = "check-win")))]
mod imp {
    use super::DeviceInfo;
    use std::io;

    pub fn enumerate() -> Vec<DeviceInfo> {
        Vec::new()
    }

    pub struct HidDevice;

    impl HidDevice {
        pub fn open(_: &DeviceInfo) -> io::Result<HidDevice> {
            Err(super::unsupported())
        }
        pub fn set_feature(&self, _: &[u8]) -> io::Result<()> {
            Err(super::unsupported())
        }
        pub fn get_feature(&self, _: u8) -> io::Result<Vec<u8>> {
            Err(super::unsupported())
        }
    }
}

pub use imp::{enumerate, HidDevice};

/// All interfaces of any T-50 (for `list`).
pub fn t50_interfaces() -> Vec<DeviceInfo> {
    enumerate().into_iter().filter(|d| t50_proto::is_t50(d.vid, d.pid)).collect()
}

/// The config collection: usage page FF01, usage 1, with a feature report.
pub fn config_interface() -> Option<DeviceInfo> {
    t50_interfaces()
        .into_iter()
        .find(|d| d.usage_page == t50_proto::USAGE_PAGE_CONFIG && d.usage == 1 && d.feature_len > 0)
}

#[cfg(not(any(windows, feature = "check-win")))]
pub fn unsupported() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Unsupported, "HID access is only implemented on Windows")
}
