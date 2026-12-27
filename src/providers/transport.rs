//! One bounded, synchronous COPYDATA exchange. No shared window or message pump.
use std::{cell::RefCell, ptr::null_mut};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW},
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

struct Pending {
    peer: HWND,
    receiver: HWND,
    tag: usize,
    limit: u32,
    reply: Option<Vec<u8>>,
    invalid: bool,
}
thread_local! {static PENDING:RefCell<Option<Pending>>=const{RefCell::new(None)};}

unsafe extern "system" fn receive(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    if msg != WM_COPYDATA || l == 0 {
        return DefWindowProcW(h, msg, w, l);
    }
    PENDING.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(p) = slot.as_mut() else { return 0 };
        if p.peer != w as HWND || h != p.receiver {
            return 0;
        }
        // Windows marshals COPYDATASTRUCT and its bytes for this call only.
        let packet = &*(l as *const COPYDATASTRUCT);
        if packet.dwData != p.tag {
            return 0;
        }
        if p.reply.is_some() || packet.lpData.is_null() || !(1..=p.limit).contains(&packet.cbData) {
            p.invalid = true;
            return 0;
        }
        p.reply = Some(
            std::slice::from_raw_parts(packet.lpData.cast::<u8>(), packet.cbData as usize).to_vec(),
        );
        1
    })
}

// None indicates an unavailable transport. A malformed or duplicate reply is
// returned as empty bytes, so a protocol error never triggers a CLI retry.
pub(super) fn query(
    peer: HWND,
    tag: usize,
    reply_tag: usize,
    request: &[u8],
    limit: u32,
) -> Option<Vec<u8>> {
    if peer.is_null() || PENDING.with(|s| s.borrow().is_some()) {
        return None;
    }
    // The jump worker owns this message-only window. The request is alive
    // through SendMessageTimeoutW. Allow synchronous replies while waiting.
    unsafe {
        let instance = GetModuleHandleW(null_mut());
        let name = w!("Popik.FolderReceiver");
        RegisterClassW(&WNDCLASSW {
            hInstance: instance,
            lpszClassName: name,
            lpfnWndProc: Some(receive),
            ..Default::default()
        });
        let receiver = CreateWindowExW(
            0,
            name,
            null_mut(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            instance,
            null_mut(),
        );
        if receiver.is_null() {
            return None;
        }
        PENDING.set(Some(Pending {
            peer,
            receiver,
            tag: reply_tag,
            limit,
            reply: None,
            invalid: false,
        }));
        let packet = COPYDATASTRUCT {
            dwData: tag,
            cbData: request.len() as u32,
            lpData: request.as_ptr().cast_mut().cast(),
        };
        let sent = SendMessageTimeoutW(
            peer,
            WM_COPYDATA,
            receiver as usize,
            (&raw const packet) as isize,
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            350,
            null_mut(),
        );
        let state = PENDING.take();
        DestroyWindow(receiver);
        let p = state?;
        if p.invalid {
            Some(vec![])
        } else if sent == 0 {
            None
        } else {
            p.reply
        }
    }
}
