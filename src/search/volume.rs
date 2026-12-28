//! Notification handles stay open for the lifetime of a watch. Prefer manual
//! refresh for removable, external and unknown volumes. Never index UNC roots.
use std::{
    os::windows::ffi::OsStrExt,
    path::{Component, Path, Prefix},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{IO::DeviceIoControl, Ioctl::*},
};

#[derive(PartialEq, Eq, Debug, Clone, Copy)]
pub(super) enum Policy {
    Skip,
    Offline,
    Manual,
    Watch,
}

pub(super) fn fixed_roots() -> Vec<std::path::PathBuf> {
    let mask = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z')
        .filter(|&letter| mask & (1 << (letter - b'A')) != 0)
        .filter(|&letter| unsafe { GetDriveTypeW([letter as u16, 58, 92, 0].as_ptr()) == 3 })
        .map(|letter| std::path::PathBuf::from(format!("{}:\\", letter as char)))
        .filter(|path| policy(path) == Policy::Watch)
        .collect()
}

pub(super) fn policy(path: &Path) -> Policy {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return Policy::Skip;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else {
        return Policy::Skip;
    };
    let drive = [letter as u16, 58, 92, 0];
    // Only query volume metadata. No filesystem data access or exclusive lock.
    // The mounted volume name and both output buffers live through the calls.
    unsafe {
        match GetDriveTypeW(drive.as_ptr()) {
            1 => return Policy::Offline,
            3 | 6 => (),
            2 | 5 => return Policy::Manual,
            _ => return Policy::Skip,
        }
        let mut root = [0u16; 32768];
        let mut volume = [0u16; 80];
        let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        if GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), root.len() as u32) == 0
            || GetVolumeNameForVolumeMountPointW(
                root.as_ptr(),
                volume.as_mut_ptr(),
                volume.len() as u32,
            ) == 0
        {
            return Policy::Manual;
        }
        let Some(end) = volume.iter().position(|&c| c == 0) else {
            return Policy::Manual;
        };
        if end == 0 || volume[end - 1] != 92 {
            return Policy::Manual;
        }
        volume[end - 1] = 0;
        let h = CreateFileW(
            volume.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null_mut(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return Policy::Manual;
        }
        let mut plug = STORAGE_HOTPLUG_INFO::default();
        let mut n = 0;
        let ok = DeviceIoControl(
            h,
            IOCTL_STORAGE_GET_HOTPLUG_INFO,
            null_mut(),
            0,
            (&raw mut plug).cast(),
            size_of_val(&plug) as u32,
            &mut n,
            null_mut(),
        ) != 0
            && n >= size_of_val(&plug) as u32;
        let query = STORAGE_PROPERTY_QUERY::default();
        let mut descriptor = [0u32; 1024];
        let bus = DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&raw const query).cast(),
            size_of_val(&query) as u32,
            descriptor.as_mut_ptr().cast(),
            size_of_val(&descriptor) as u32,
            &mut n,
            null_mut(),
        ) != 0
            && n >= size_of::<STORAGE_DEVICE_DESCRIPTOR>() as u32;
        CloseHandle(h);
        // Only access documented byte fields and the bus type (aligned u32 buffer).
        let offset = std::mem::offset_of!(STORAGE_DEVICE_DESCRIPTOR, BusType) / 4;
        if !ok
            || !bus
            || plug.MediaRemovable
            || plug.MediaHotplug
            || plug.DeviceHotplug
            || [
                BusTypeUsb,
                BusTypeSd,
                BusTypeMmc,
                BusType1394,
                BusTypeUnknown,
            ]
            .contains(&(descriptor[offset] as i32))
        {
            Policy::Manual
        } else {
            Policy::Watch
        }
    }
}
#[test]
fn virtual_and_remote_paths_are_skipped() {
    assert_eq!(policy(Path::new(r"\\example.invalid\share")), Policy::Skip);
    assert_eq!(policy(Path::new(r"relative")), Policy::Skip);
    println!(
        "local test drive notification policy {:?}",
        policy(&std::env::temp_dir())
    );
}
