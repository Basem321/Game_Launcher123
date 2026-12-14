use super::runner::DetectorSignal;
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW, TranslateMessage,
    EVENT_SYSTEM_FOREGROUND, MSG, PM_REMOVE, WINEVENT_OUTOFCONTEXT, WM_QUIT,
};

static FOREGROUND_SENDER: OnceLock<Mutex<Option<Sender<DetectorSignal>>>> = OnceLock::new();

pub(super) fn spawn(sender: Sender<DetectorSignal>) -> (u32, JoinHandle<()>) {
    let (ready_tx, ready_rx) = mpsc::sync_channel(1);
    let handle = thread::spawn(move || unsafe {
        let mut initial = MSG::default();
        let _ = PeekMessageW(&mut initial, None, 0, 0, PM_REMOVE);
        let thread_id = GetCurrentThreadId();
        install_sender(sender);
        let _ = ready_tx.send(thread_id);

        let hook: HWINEVENTHOOK = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground_callback),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        if hook.0.is_null() {
            return;
        }
        let mut message = MSG::default();
        loop {
            let result = GetMessageW(&mut message, None, 0, 0);
            if result.0 <= 0 {
                break;
            }
            let _ = TranslateMessage(&message);
            let _ = DispatchMessageW(&message);
        }
        let _ = UnhookWinEvent(hook);
    });
    (ready_rx.recv().unwrap_or_default(), handle)
}

fn install_sender(sender: Sender<DetectorSignal>) {
    *FOREGROUND_SENDER
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap() = Some(sender);
}

pub(super) fn stop(thread_id: u32, handle: JoinHandle<()>) {
    if thread_id != 0 {
        let _ = unsafe { PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
    let _ = handle.join();
}

unsafe extern "system" fn foreground_callback(
    _hook: HWINEVENTHOOK,
    event: u32,
    _hwnd: HWND,
    _object_id: i32,
    _child_id: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if event != EVENT_SYSTEM_FOREGROUND {
        return;
    }
    if let Some(sender) = FOREGROUND_SENDER.get() {
        if let Some(sender) = sender
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
        {
            let _ = sender.send(DetectorSignal::ForegroundChanged);
        }
    }
}
