//! The window plumbing of the Everything IPC: find its window, send `QUERY2`, pump messages
//! until Everything answers with a `WM_COPYDATA` reply.

use super::{
    COPYDATA_QUERY2W, Query2, WINDOW_CLASS, encode_query2, is_indexable_root, parse_list2,
    search_flags, search_text,
};
use crate::engine::{
    Availability, Capabilities, SearchEngine, SearchError, SearchOutcome, SearchProgress,
    SearchRequest,
};
use crate::filter::HitFilter;
use crate::types::SearchEvent;
use std::cell::RefCell;
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant, SystemTime};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, HWND_MESSAGE,
    MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT, RegisterClassW,
    SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COPYDATA, WNDCLASSW,
};

const REPLY_MESSAGE: usize = 0x4658;
const PAGE_SIZE: u32 = 4096;
const SEND_TIMEOUT_MS: u32 = 2000;
const REPLY_TIMEOUT: Duration = Duration::from_secs(30);
const CANCEL_POLL_MS: u32 = 10;

thread_local! {
    static REPLY: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

/// Everything keeps its database current from the NTFS change journal, so it counts as live.
pub struct EverythingEngine;

impl SearchEngine for EverythingEngine {
    fn id(&self) -> &'static str {
        "everything"
    }

    fn name_key(&self) -> &'static str {
        "search.engine.everything"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            live: false,
            relative_path_glob: false,
        }
    }

    fn availability(&self, root: &Path) -> Availability {
        if everything_window().is_null() {
            return Availability::Unavailable("Everything is not running".to_string());
        }
        if !is_indexable_root(&root.to_string_lossy()) {
            return Availability::NotCovered;
        }
        Availability::Ready {
            index_as_of: Some(SystemTime::now()),
        }
    }

    fn search(
        &self,
        req: &SearchRequest<'_>,
        sink: &(dyn Fn(SearchEvent) + Sync),
    ) -> Result<SearchOutcome, SearchError> {
        let everything = everything_window();
        if everything.is_null() {
            return Err(SearchError::Unavailable(
                "Everything is not running".to_string(),
            ));
        }
        let window = ReplyWindow::create()?;
        let mut filter = HitFilter::new(req.root, req.query, sink);
        let text = search_text(&req.root.to_string_lossy(), req.query);
        let mut offset = 0u32;
        while !req.progress.is_cancelled() && filter.accepted() < req.limit {
            let page = query_page(everything, &window, req, &text, offset)?;
            let Some(page) = page else { break };
            req.progress
                .scanned
                .fetch_add(page.items.len() as u64, Relaxed);
            offset += page.items.len() as u32;
            for (units, _) in &page.items {
                filter.push(Path::new(&OsString::from_wide(units)));
            }
            if page.items.is_empty() || offset >= page.total {
                break;
            }
        }
        Ok(SearchOutcome {
            scanned: req.progress.scanned(),
            index_as_of: Some(SystemTime::now()),
            dropped_stale: filter.finish(),
            ..SearchOutcome::default()
        })
    }
}

fn wide(text: &str) -> Vec<u16> {
    std::ffi::OsStr::new(text)
        .encode_wide()
        .chain([0])
        .collect()
}

fn everything_window() -> HWND {
    unsafe { FindWindowW(wide(WINDOW_CLASS).as_ptr(), null()) }
}

/// One page of results, or `None` when the search was cancelled while waiting.
fn query_page(
    everything: HWND,
    window: &ReplyWindow,
    req: &SearchRequest<'_>,
    text: &str,
    offset: u32,
) -> Result<Option<super::ListPage>, SearchError> {
    let query = Query2 {
        reply_hwnd: window.0 as usize as u32,
        reply_message: REPLY_MESSAGE as u32,
        search_flags: search_flags(req.query),
        offset,
        max_results: PAGE_SIZE,
        search: text,
    };
    send(everything, &encode_query2(&query))?;
    let Some(reply) = wait_for_reply(req.progress)? else {
        return Ok(None);
    };
    parse_list2(&reply)
        .map(Some)
        .map_err(|_| SearchError::Failed("Everything sent a malformed reply".to_string()))
}

fn send(everything: HWND, query: &[u8]) -> Result<(), SearchError> {
    let data = COPYDATASTRUCT {
        dwData: COPYDATA_QUERY2W,
        cbData: query.len() as u32,
        lpData: query.as_ptr() as *mut _,
    };
    let mut result = 0usize;
    let sent = unsafe {
        SendMessageTimeoutW(
            everything,
            WM_COPYDATA,
            0,
            &data as *const COPYDATASTRUCT as LPARAM,
            SMTO_ABORTIFHUNG,
            SEND_TIMEOUT_MS,
            &mut result,
        )
    };
    if sent == 0 || result == 0 {
        return Err(SearchError::Failed(
            "Everything refused the query".to_string(),
        ));
    }
    Ok(())
}

/// Everything answers by sending a message to our window, which is only delivered while this
/// thread pumps messages.
fn wait_for_reply(progress: &SearchProgress) -> Result<Option<Vec<u8>>, SearchError> {
    let deadline = Instant::now() + REPLY_TIMEOUT;
    while !progress.is_cancelled() {
        pump_messages();
        if let Some(reply) = REPLY.with(|r| r.borrow_mut().take()) {
            return Ok(Some(reply));
        }
        if Instant::now() > deadline {
            return Err(SearchError::Failed("Everything did not answer".to_string()));
        }
        unsafe { MsgWaitForMultipleObjects(0, null(), 0, CANCEL_POLL_MS, QS_ALLINPUT) };
    }
    Ok(None)
}

fn pump_messages() {
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
        unsafe { DispatchMessageW(&msg) };
    }
}

/// Hidden message-only window that receives Everything's reply.
struct ReplyWindow(HWND);

impl ReplyWindow {
    fn create() -> Result<Self, SearchError> {
        let class = wide("FxSearchEverythingReply");
        let instance = unsafe { GetModuleHandleW(null()) };
        let mut wc: WNDCLASSW = unsafe { std::mem::zeroed() };
        wc.lpfnWndProc = Some(reply_proc);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        unsafe { RegisterClassW(&wc) };
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                instance,
                null(),
            )
        };
        if hwnd.is_null() {
            return Err(SearchError::Failed(
                "cannot create the reply window".to_string(),
            ));
        }
        Ok(Self(hwnd))
    }
}

impl Drop for ReplyWindow {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

unsafe extern "system" fn reply_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_COPYDATA {
        let data = unsafe { &*(lparam as *const COPYDATASTRUCT) };
        if data.dwData == REPLY_MESSAGE && !data.lpData.is_null() {
            let bytes = unsafe {
                std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize)
            };
            REPLY.with(|r| *r.borrow_mut() = Some(bytes.to_vec()));
            return 1;
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
