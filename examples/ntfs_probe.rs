//! Standalone read-only experiment, never launched by Popik. No paths are
//! emitted. A successful call counts metadata, not a usable file index.
use std::{
    fs::OpenOptions,
    io,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{IO::DeviceIoControl, Ioctl::*},
};

fn control<T>(file: &std::fs::File, code: u32, input: &T, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    // Synchronous, read-only FSCTLs. The file and both buffers live through the call.
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            code,
            if size_of::<T>() == 0 {
                std::ptr::null()
            } else {
                std::ptr::from_ref(input).cast()
            },
            size_of::<T>() as u32,
            buf.as_mut_ptr().cast(),
            buf.len() as u32,
            &mut n,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(n as usize)
}

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let drive = args.next().expect("Pass a single local NTFS drive letter");
    assert!(drive.len() == 1 && drive.as_bytes()[0].is_ascii_alphabetic());
    let device = format!(r"\\.\{drive}:");
    let open = |access| {
        OpenOptions::new()
            .access_mode(access)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .open(&device)
    };
    let mut buf = vec![0u8; 1024 * 1024];
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .open(format!(r"{drive}:\"))?;

    let n = control(&file, FSCTL_QUERY_USN_JOURNAL, &(), &mut buf)?;
    if n < 24 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let id = u64::from_le_bytes(buf[..8].try_into().unwrap());
    let first = i64::from_le_bytes(buf[8..16].try_into().unwrap());
    let next = i64::from_le_bytes(buf[16..24].try_into().unwrap());
    let start = args.next().map_or(next, |s| s.parse().expect("start USN"));
    println!("next={next}");
    if !(first..=next).contains(&start) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let expected_parent = args
        .next()
        .map(|s| u64::from_str_radix(&s, 16).expect("hex parent file id"));
    let elevated = open(GENERIC_READ);
    if let Err(e) = &elevated {
        println!("volume read access: {e}");
    }
    let handle = elevated.as_ref().unwrap_or(&file);
    for (mode, code) in [
        ("unprivileged", FSCTL_READ_UNPRIVILEGED_USN_JOURNAL),
        ("standard", FSCTL_READ_USN_JOURNAL),
        ("enum", FSCTL_ENUM_USN_DATA),
    ] {
        let mut times = Vec::new();
        let mut count = 0;
        let mut names = 0;
        let mut matched = 0;
        let mut bytes = 0;
        for _ in 0..5 {
            count = 0;
            names = 0;
            matched = 0;
            bytes = 0;
            let t = Instant::now();
            let mut cursor = if mode == "enum" { 0 } else { start };
            loop {
                let res = if mode == "enum" {
                    control(
                        handle,
                        code,
                        &MFT_ENUM_DATA_V0 {
                            StartFileReferenceNumber: cursor as u64,
                            LowUsn: 0,
                            HighUsn: i64::MAX,
                        },
                        &mut buf,
                    )
                } else {
                    control(
                        if mode == "standard" { handle } else { &file },
                        code,
                        &READ_USN_JOURNAL_DATA_V1 {
                            StartUsn: cursor,
                            ReasonMask: u32::MAX,
                            UsnJournalID: id,
                            MinMajorVersion: 2,
                            MaxMajorVersion: 2,
                            ..Default::default()
                        },
                        &mut buf,
                    )
                };
                let n = match res {
                    Ok(n) => n,
                    Err(e)
                        if mode == "enum" && e.raw_os_error() == Some(ERROR_HANDLE_EOF as i32) =>
                    {
                        break;
                    }
                    Err(e) => {
                        println!("{mode}: {e}");
                        bytes = 0;
                        break;
                    }
                };
                if n < 8 {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                bytes += n;
                let mut data = &buf[8..n];
                while !data.is_empty() {
                    if data.len() < 60 {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                    let len = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
                    if len < 60 || len > data.len() || data[4..6] != [2, 0] {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                    if mode != "enum"
                        && i64::from_le_bytes(data[24..32].try_into().unwrap()) >= next
                    {
                        break;
                    }
                    count += 1;
                    let parent = u64::from_le_bytes(data[16..24].try_into().unwrap());
                    matched += usize::from(Some(parent) == expected_parent);
                    names += usize::from(data[56..58] != [0, 0]);
                    data = &data[len..];
                }
                let end = i64::from_le_bytes(buf[..8].try_into().unwrap());
                if mode != "enum" && end >= next {
                    break;
                }
                if end <= cursor {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                cursor = end;
            }
            if bytes == 0 {
                break;
            }
            times.push(t.elapsed().as_micros());
        }
        if !times.is_empty() {
            times.sort_unstable();
            println!(
                "{mode} records={count} with_name={names} matched_parent={matched} bytes={bytes} median_us={}",
                times[times.len() / 2]
            );
        }
    }
    Ok(())
}
