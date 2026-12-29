use super::ui::{CandidateAction, CandidatePage, CandidateWindow};
use super::user_dictionary;
use super::{add_ref, release_ref, CLSID_HE_IME};
use crate::{Dictionary, Session};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use windows::core::{implement, Interface, IUnknown, BSTR, GUID, HRESULT};
use windows::Win32::Foundation::{BOOL, E_INVALIDARG, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyboardState, GetKeyState, ToUnicode, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_ESCAPE,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_OEM_1, VK_OEM_4, VK_OEM_6, VK_RETURN, VK_RSHIFT, VK_RWIN,
    VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_SHIFT, VK_SPACE,
};
use windows::Win32::UI::TextServices::{
    ITfComposition, ITfCompositionSink, ITfCompositionSink_Impl, ITfContext, ITfContextComposition,
    ITfDocumentMgr, ITfEditSession, ITfEditSession_Impl, ITfInsertAtSelection, ITfKeyEventSink,
    ITfKeyEventSink_Impl, ITfKeyTraceEventSink, ITfKeyTraceEventSink_Impl,
    ITfKeystrokeMgr, ITfLangBarItem, ITfLangBarItem_Impl, ITfLangBarItemButton,
    ITfLangBarItemButton_Impl, ITfLangBarItemMgr, ITfLangBarItemSink, ITfMenu,
    ITfSource, ITfSource_Impl, ITfTextInputProcessor,
    ITfTextInputProcessorEx, ITfTextInputProcessorEx_Impl, ITfTextInputProcessor_Impl,
    ITfThreadMgr, ITfThreadMgrEventSink, ITfThreadMgrEventSink_Impl,
    INSERT_TEXT_AT_SELECTION_FLAGS, TF_ANCHOR_END, TF_DEFAULT_SELECTION, TF_ES_ASYNCDONTCARE,
    TF_ES_READWRITE, TF_ES_SYNC, TF_E_SYNCHRONOUS, TF_IAS_QUERYONLY, TF_MOD_ON_KEYUP,
    TfLBIClick, GUID_LBI_INPUTMODE, TF_LANGBARITEMINFO, TF_LBI_CLK_LEFT, TF_LBI_ICON,
    TF_LBI_STATUS, TF_LBI_STATUS_HIDDEN, TF_LBI_STYLE_BTN_BUTTON, TF_LBI_STYLE_SHOWNINTRAY,
    TF_LBI_TEXT, TF_LBI_TOOLTIP, TF_PRESERVEDKEY, TF_SELECTION, TF_SELECTIONSTYLE, TF_AE_NONE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetGUIThreadInfo, GUITHREADINFO, HICON,
};
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;

const SHIFT_TOGGLE_GUID: GUID = GUID::from_u128(0xa9c4e1b2_7d3f_4e8a_9b1c_2f6e4a8d0103);
const SHIFT_TOGGLE_KEY: TF_PRESERVEDKEY = TF_PRESERVEDKEY {
    uVKey: VK_SHIFT.0 as u32,
    uModifiers: TF_MOD_ON_KEYUP,
};
const MENU_DICTIONARY: u32 = 0x4845_0001;

fn dictionary_manager_path() -> Option<PathBuf> {
    let mut buffer = vec![0u16; 32_768];
    let length = unsafe { GetModuleFileNameW(super::module_handle(), &mut buffer) } as usize;
    if length == 0 || length >= buffer.len() {
        return None;
    }
    let dll = PathBuf::from(String::from_utf16_lossy(&buffer[..length]));
    let path = dll.parent()?.join("manage_codes.ps1");
    path.is_file().then_some(path)
}

fn open_dictionary_manager() {
    let Some(path) = dictionary_manager_path() else { return; };
    let _ = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(path)
        .spawn();
}

#[derive(Clone, Copy)]
enum KeyAction {
    Char(char),
    Page(bool),
    Backspace,
    Escape,
    Enter,
}

#[derive(Default)]
struct ShiftTap {
    pressed: Option<u16>,
    used: bool,
}

impl ShiftTap {
    fn key_down(&mut self, vk: u16, lparam: LPARAM, modified: bool) {
        let Some(shift) = shift_key(vk, lparam) else {
            self.used |= self.pressed.is_some();
            return;
        };
        if let Some(pressed) = self.pressed {
            self.used |= modified || pressed != shift;
        } else if !modified {
            self.pressed = Some(shift);
            self.used = false;
        }
    }

    fn key_up(&mut self, vk: u16, lparam: LPARAM, modified: bool) -> bool {
        let Some(shift) = shift_key(vk, lparam) else {
            return false;
        };
        if self.pressed != Some(shift) {
            return false;
        }
        self.finish(modified)
    }

    fn finish(&mut self, modified: bool) -> bool {
        let tapped = self.pressed.is_some() && !self.used && !modified;
        *self = Self::default();
        tapped
    }
}

#[derive(Default)]
struct InputSession {
    state: Session,
    dictionary: Option<Arc<Dictionary>>,
}

impl InputSession {
    fn clear(&mut self) {
        self.state.clear();
        self.dictionary = None;
    }
}

struct ServiceInner {
    tid: u32,
    thread_mgr: Option<ITfThreadMgr>,
    thread_mgr_cookie: u32,
    key_trace_cookie: Option<u32>,
    sessions: HashMap<usize, InputSession>,
    active_context: Option<ITfContext>,
    active_composition: Option<ITfComposition>,
    shift_tap: ShiftTap,
    shift_key_registered: bool,
    candidate_win: Option<CandidateWindow>,
}

impl ServiceInner {
    fn new() -> Self {
        Self {
            tid: 0,
            thread_mgr: None,
            thread_mgr_cookie: 0,
            key_trace_cookie: None,
            sessions: HashMap::new(),
            active_context: None,
            active_composition: None,
            shift_tap: ShiftTap::default(),
            shift_key_registered: false,
            candidate_win: None,
        }
    }

    fn session_for_mut(&mut self, pic: &ITfContext) -> &mut InputSession {
        let key = pic.as_raw() as usize;
        self.sessions.entry(key).or_default()
    }

    fn hide_candidates(&self) {
        if let Some(win) = &self.candidate_win {
            win.hide();
        }
    }

    fn clear_active_composition(&mut self) {
        self.active_composition = None;
        if let Some(ctx) = &self.active_context {
            let key = ctx.as_raw() as usize;
            if let Some(s) = self.sessions.get_mut(&key) {
                s.clear();
            }
        }
        self.hide_candidates();
    }
}

#[implement(
    ITfTextInputProcessorEx,
    ITfTextInputProcessor,
    ITfKeyEventSink,
    ITfKeyTraceEventSink,
    ITfThreadMgrEventSink,
    ITfCompositionSink,
    ITfLangBarItemButton,
    ITfLangBarItem,
    ITfSource
)]
pub struct HeTextService {
    inner: Rc<RefCell<ServiceInner>>,
    mode_item_added: Cell<bool>,
    mode_item_hidden: Cell<bool>,
    mode_sink: RefCell<Option<ITfLangBarItemSink>>,
}

impl HeTextService {
    pub fn new() -> Self {
        add_ref();
        Self {
            inner: Rc::new(RefCell::new(ServiceInner::new())),
            mode_item_added: Cell::new(false),
            mode_item_hidden: Cell::new(false),
            mode_sink: RefCell::new(None),
        }
    }

    fn activate_internal(&self, ptim: Option<&ITfThreadMgr>, tid: u32) -> windows::core::Result<()> {
        let Some(tm) = ptim else {
            return Ok(());
        };

        // Pre-warm the dictionary on first activation.
        let _ = user_dictionary::current();

        {
            let mut inner = self.inner.borrow_mut();
            inner.tid = tid;
            inner.thread_mgr = Some(tm.clone());
        }

        let ks_mgr: ITfKeystrokeMgr = tm.cast()?;
        let key_sink: ITfKeyEventSink = unsafe { self.cast()? };
        unsafe { ks_mgr.AdviseKeyEventSink(tid, &key_sink, true)? };

        let source: ITfSource = tm.cast()?;
        let tm_sink: ITfThreadMgrEventSink = unsafe { self.cast()? };
        let cookie = unsafe { source.AdviseSink(&ITfThreadMgrEventSink::IID, &tm_sink)? };
        self.inner.borrow_mut().thread_mgr_cookie = cookie;
        let trace_sink: ITfKeyTraceEventSink = unsafe { self.cast()? };
        let trace_cookie = unsafe { source.AdviseSink(&ITfKeyTraceEventSink::IID, &trace_sink) }.ok();
        self.inner.borrow_mut().key_trace_cookie = trace_cookie;
        let description: Vec<u16> = "Toggle Chinese and English input".encode_utf16().collect();
        let registered = unsafe {
            ks_mgr.PreserveKey(tid, &SHIFT_TOGGLE_GUID, &SHIFT_TOGGLE_KEY, &description)
        }.is_ok();
        self.inner.borrow_mut().shift_key_registered = registered;

        if let Ok(doc_mgr) = unsafe { tm.GetFocus() } {
            if let Ok(ctx) = unsafe { doc_mgr.GetTop() } {
                self.inner.borrow_mut().active_context = Some(ctx);
            }
        }

        if let (Ok(manager), Ok(item)) = (tm.cast::<ITfLangBarItemMgr>(), unsafe {
            self.cast::<ITfLangBarItem>()
        }) {
            self.mode_item_hidden.set(false);
            self.mode_item_added.set(unsafe { manager.AddItem(&item) }.is_ok());
        }

        Ok(())
    }

    fn apply_key_action(&self, pic: &ITfContext, action: KeyAction) -> windows::core::Result<()> {
        let page_only = matches!(action, KeyAction::Page(_));
        let (committed, preedit, candidates, tid) = {
            let mut inner = self.inner.borrow_mut();
            inner.active_context = Some(pic.clone());
            let tid = inner.tid;
            let input = inner.session_for_mut(pic);
            let dict = input.dictionary.get_or_insert_with(user_dictionary::current);
            let session = &mut input.state;
            let prev_len = session.output.len();
            match action {
                KeyAction::Char(c) => session.key(dict, c),
                KeyAction::Page(forward) => {
                    if !session.turn_page(dict, forward) {
                        return Ok(());
                    }
                }
                KeyAction::Backspace => {
                    if !session.code.is_empty() {
                        session.key(dict, '\u{8}');
                    }
                }
                KeyAction::Escape => session.clear(),
                KeyAction::Enter => {
                    if !session.select(dict, 0) && !session.code.is_empty() {
                        let raw = session.code.clone();
                        session.output.push_str(&raw);
                        session.clear();
                    }
                }
            }
            let committed = session.output[prev_len..].to_string();
            let preedit = session.code.clone();
            let candidates = candidate_page(session, dict);
            if preedit.is_empty() {
                input.dictionary = None;
            }
            (committed, preedit, candidates, tid)
        };

        request_edit(
            &self.inner,
            unsafe { self.cast()? },
            pic,
            tid,
            committed,
            preedit,
            candidates,
            page_only,
        )
    }
}

impl Drop for HeTextService {
    fn drop(&mut self) {
        release_ref();
    }
}

fn candidate_page(session: &Session, dict: &Dictionary) -> CandidatePage {
    CandidatePage {
        rows: session.candidates(dict),
        index: session.page,
        total: session.page_count(dict),
    }
}

fn on_candidate_clicked(
    weak: &Weak<RefCell<ServiceInner>>,
    comp_sink: &ITfCompositionSink,
    action: CandidateAction,
) {
    let Some(inner_rc) = weak.upgrade() else {
        return;
    };
    let (pic, tid, committed, preedit, candidates) = {
        let mut inner = inner_rc.borrow_mut();
        let Some(pic) = inner.active_context.clone() else {
            return;
        };
        let tid = inner.tid;
        let input = inner.session_for_mut(&pic);
        let Some(dict) = input.dictionary.as_deref() else { return; };
        let session = &mut input.state;
        let prev_len = session.output.len();
        let handled = match action {
            CandidateAction::Select(index) => session.select(dict, index),
            CandidateAction::Page(forward) => session.turn_page(dict, forward),
        };
        if !handled {
            return;
        }
        let committed = session.output[prev_len..].to_string();
        let preedit = session.code.clone();
        let candidates = candidate_page(session, dict);
        if preedit.is_empty() {
            input.dictionary = None;
        }
        (pic, tid, committed, preedit, candidates)
    };
    let _ = request_edit(
        &inner_rc,
        comp_sink.clone(),
        &pic,
        tid,
        committed,
        preedit,
        candidates,
        matches!(action, CandidateAction::Page(_)),
    );
}

fn request_edit(
    inner: &Rc<RefCell<ServiceInner>>,
    comp_sink: ITfCompositionSink,
    pic: &ITfContext,
    tid: u32,
    committed: String,
    preedit: String,
    candidates: CandidatePage,
    page_only: bool,
) -> windows::core::Result<()> {
    let session: ITfEditSession = EditSession {
        inner: inner.clone(),
        comp_sink,
        context: pic.clone(),
        committed,
        preedit,
        candidates,
        page_only,
    }
    .into();
    let result = unsafe { pic.RequestEditSession(tid, &session, TF_ES_SYNC | TF_ES_READWRITE) };
    match result {
        Ok(hr) if hr == TF_E_SYNCHRONOUS => {}
        Err(err) if err.code() == TF_E_SYNCHRONOUS => {}
        other => return other?.ok(),
    }
    unsafe { pic.RequestEditSession(tid, &session, TF_ES_ASYNCDONTCARE | TF_ES_READWRITE) }?.ok()
}

impl ITfTextInputProcessor_Impl for HeTextService_Impl {
    fn Activate(&self, ptim: Option<&ITfThreadMgr>, tid: u32) -> windows::core::Result<()> {
        self.activate_internal(ptim, tid)
    }

    fn Deactivate(&self) -> windows::core::Result<()> {
        let (tm, tid, cookie, trace_cookie, shift_key_registered) = {
            let mut inner = self.inner.borrow_mut();
            inner.hide_candidates();
            inner.candidate_win = None;
            inner.active_composition = None;
            inner.active_context = None;
            inner.sessions.clear();
            inner.shift_tap = ShiftTap::default();
            (
                inner.thread_mgr.take(),
                inner.tid,
                std::mem::take(&mut inner.thread_mgr_cookie),
                inner.key_trace_cookie.take(),
                std::mem::take(&mut inner.shift_key_registered),
            )
        };

        if let Some(tm) = tm {
            if self.mode_item_added.replace(false) {
                if let (Ok(manager), Ok(item)) = (tm.cast::<ITfLangBarItemMgr>(), unsafe {
                    self.cast::<ITfLangBarItem>()
                }) {
                    unsafe { let _ = manager.RemoveItem(&item); }
                }
            }
            if let Ok(ks_mgr) = tm.cast::<ITfKeystrokeMgr>() {
                unsafe {
                    if shift_key_registered {
                        let _ = ks_mgr.UnpreserveKey(&SHIFT_TOGGLE_GUID, &SHIFT_TOGGLE_KEY);
                    }
                    let _ = ks_mgr.UnadviseKeyEventSink(tid);
                }
            }
            if let Ok(source) = tm.cast::<ITfSource>() {
                if let Some(trace_cookie) = trace_cookie {
                    unsafe { let _ = source.UnadviseSink(trace_cookie); }
                }
                if cookie != 0 {
                    unsafe {
                        let _ = source.UnadviseSink(cookie);
                    }
                }
            }
        }
        self.mode_sink.borrow_mut().take();
        Ok(())
    }
}

impl ITfTextInputProcessorEx_Impl for HeTextService_Impl {
    fn ActivateEx(
        &self,
        ptim: Option<&ITfThreadMgr>,
        tid: u32,
        _dwflags: u32,
    ) -> windows::core::Result<()> {
        self.activate_internal(ptim, tid)
    }
}

impl HeTextService_Impl {
    fn english_mode(&self) -> bool {
        let inner = self.inner.borrow();
        inner.active_context.as_ref()
            .and_then(|ctx| inner.sessions.get(&(ctx.as_raw() as usize)))
            .is_some_and(|session| session.state.english)
    }

    fn notify_mode_item(&self, flags: u32) {
        let sink = self.mode_sink.borrow().clone();
        if let Some(sink) = sink {
            unsafe { let _ = sink.OnUpdate(flags); }
        }
    }

    fn refresh_mode_item(&self) {
        self.notify_mode_item(TF_LBI_ICON | TF_LBI_TEXT | TF_LBI_TOOLTIP);
    }

    fn terminate_pending_composition(&self) {
        let (prev_ctx, tid, has_comp) = {
            let mut inner = self.inner.borrow_mut();
            inner.shift_tap = ShiftTap::default();
            let has_comp = inner.active_composition.is_some();
            let ctx = inner.active_context.clone();
            if let Some(c) = &ctx {
                if let Some(s) = inner.sessions.get_mut(&(c.as_raw() as usize)) {
                    s.clear();
                }
            }
            inner.hide_candidates();
            (ctx, inner.tid, has_comp)
        };
        if has_comp {
            if let (Some(ctx), Ok(sink)) = (prev_ctx, unsafe { self.cast::<ITfCompositionSink>() }) {
                let _ = request_edit(
                    &self.inner,
                    sink,
                    &ctx,
                    tid,
                    String::new(),
                    String::new(),
                    CandidatePage::default(),
                    false,
                );
            }
        }
        self.inner.borrow_mut().active_composition = None;
    }

    fn handle_shift_release(&self, pic: Option<&ITfContext>, vk: u16, lparam: LPARAM) -> windows::core::Result<()> {
        let tapped = {
            let mut inner = self.inner.borrow_mut();
            !inner.shift_key_registered && inner.shift_tap.key_up(vk, lparam, has_non_shift_modifier())
        };
        if let Some(ctx) = pic.filter(|_| tapped) {
            self.toggle_input_mode(ctx)?;
        }
        Ok(())
    }

    fn toggle_input_mode(&self, ctx: &ITfContext) -> windows::core::Result<()> {
        let (committed, tid, had_composition) = {
            let mut inner = self.inner.borrow_mut();
            inner.active_context = Some(ctx.clone());
            let tid = inner.tid;
            let had_composition = inner.active_composition.is_some();
            let input = inner.session_for_mut(ctx);
            let session = &mut input.state;
            let prev_len = session.output.len();
            session.toggle();
            let committed = session.output[prev_len..].to_string();
            input.dictionary = None;
            inner.hide_candidates();
            (committed, tid, had_composition)
        };
        self.refresh_mode_item();
        if !committed.is_empty() || had_composition {
            request_edit(&self.inner, unsafe { self.cast()? }, ctx, tid, committed, String::new(), CandidatePage::default(), false)?;
        }
        Ok(())
    }
}

impl ITfKeyTraceEventSink_Impl for HeTextService_Impl {
    fn OnKeyTraceDown(&self, wparam: WPARAM, lparam: LPARAM) -> windows::core::Result<()> {
        let vk = (wparam.0 & 0xffff) as u16;
        self.inner.borrow_mut().shift_tap.key_down(vk, lparam, has_non_shift_modifier());
        Ok(())
    }

    fn OnKeyTraceUp(&self, wparam: WPARAM, lparam: LPARAM) -> windows::core::Result<()> {
        let vk = (wparam.0 & 0xffff) as u16;
        if !is_shift_vk(vk) {
            return Ok(());
        }
        let manager = {
            let mut inner = self.inner.borrow_mut();
            if !inner.shift_tap.key_up(vk, lparam, has_non_shift_modifier()) {
                return Ok(());
            }
            inner.thread_mgr.clone()
        };
        let Some(manager) = manager else { return Ok(()); };
        let keyboard: ITfKeystrokeMgr = manager.cast()?;
        if unsafe { keyboard.GetForeground() }.ok() != Some(CLSID_HE_IME) {
            return Ok(());
        }
        if let Some(ctx) = unsafe { manager.GetFocus().ok() }
            .and_then(|doc| unsafe { doc.GetTop().ok() })
        {
            self.toggle_input_mode(&ctx)?;
        }
        Ok(())
    }
}

impl ITfKeyEventSink_Impl for HeTextService_Impl {
    fn OnSetFocus(&self, fforeground: BOOL) -> windows::core::Result<()> {
        if fforeground.as_bool() {
            self.refresh_mode_item();
        } else {
            self.terminate_pending_composition();
        }
        Ok(())
    }

    fn OnTestKeyDown(
        &self,
        pic: Option<&ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> windows::core::Result<BOOL> {
        let vk = (wparam.0 & 0xffff) as u16;
        let modified = has_non_shift_modifier();
        self.inner.borrow_mut().shift_tap.key_down(vk, lparam, modified);
        if is_shift_vk(vk) || modified || is_caps_on() {
            return Ok(BOOL(0));
        }

        let Some(ctx) = pic else {
            return Ok(BOOL(0));
        };

        let action = {
            let mut inner = self.inner.borrow_mut();
            translate_key(vk, lparam, inner.session_for_mut(ctx))
        };
        Ok(BOOL::from(action.is_some()))
    }

    fn OnTestKeyUp(
        &self,
        pic: Option<&ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> windows::core::Result<BOOL> {
        let vk = (wparam.0 & 0xffff) as u16;
        self.handle_shift_release(pic, vk, lparam)?;
        Ok(BOOL(0))
    }

    fn OnKeyDown(
        &self,
        pic: Option<&ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> windows::core::Result<BOOL> {
        let vk = (wparam.0 & 0xffff) as u16;
        let modified = has_non_shift_modifier();
        self.inner.borrow_mut().shift_tap.key_down(vk, lparam, modified);
        if is_shift_vk(vk) || modified || is_caps_on() {
            return Ok(BOOL(0));
        }

        let Some(ctx) = pic else {
            return Ok(BOOL(0));
        };

        let action = {
            let mut inner = self.inner.borrow_mut();
            translate_key(vk, lparam, inner.session_for_mut(ctx))
        };
        let Some(action) = action else {
            return Ok(BOOL(0));
        };

        self.apply_key_action(ctx, action)?;
        Ok(BOOL(1))
    }

    fn OnKeyUp(
        &self,
        pic: Option<&ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> windows::core::Result<BOOL> {
        self.handle_shift_release(pic, (wparam.0 & 0xffff) as u16, lparam)?;
        Ok(BOOL(0))
    }

    fn OnPreservedKey(
        &self,
        pic: Option<&ITfContext>,
        rguid: *const GUID,
    ) -> windows::core::Result<BOOL> {
        let Some(ctx) = pic else { return Ok(BOOL(0)); };
        if unsafe { rguid.as_ref() } != Some(&SHIFT_TOGGLE_GUID) {
            return Ok(BOOL(0));
        }
        if !self.inner.borrow_mut().shift_tap.finish(has_non_shift_modifier()) {
            return Ok(BOOL(0));
        }
        self.toggle_input_mode(ctx)?;
        Ok(BOOL(1))
    }
}

impl ITfThreadMgrEventSink_Impl for HeTextService_Impl {
    fn OnInitDocumentMgr(&self, _pdim: Option<&ITfDocumentMgr>) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnUninitDocumentMgr(&self, _pdim: Option<&ITfDocumentMgr>) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnSetFocus(
        &self,
        pdimfocus: Option<&ITfDocumentMgr>,
        _pdimprevfocus: Option<&ITfDocumentMgr>,
    ) -> windows::core::Result<()> {
        self.terminate_pending_composition();
        let context = pdimfocus.and_then(|dm| unsafe { dm.GetTop().ok() });
        self.inner.borrow_mut().active_context = context;
        self.refresh_mode_item();
        Ok(())
    }

    fn OnPushContext(&self, pic: Option<&ITfContext>) -> windows::core::Result<()> {
        self.terminate_pending_composition();
        if let Some(c) = pic {
            self.inner.borrow_mut().active_context = Some(c.clone());
        }
        self.refresh_mode_item();
        Ok(())
    }

    fn OnPopContext(&self, pic: Option<&ITfContext>) -> windows::core::Result<()> {
        let mut inner = self.inner.borrow_mut();
        if let Some(c) = pic {
            let key = c.as_raw() as usize;
            inner.sessions.remove(&key);
            if inner
                .active_context
                .as_ref()
                .is_some_and(|ac| ac.as_raw() == c.as_raw())
            {
                inner.active_composition = None;
                inner.active_context = None;
                inner.hide_candidates();
            }
        }
        drop(inner);
        self.refresh_mode_item();
        Ok(())
    }
}

impl ITfLangBarItem_Impl for HeTextService_Impl {
    fn GetInfo(&self, info: *mut TF_LANGBARITEMINFO) -> windows::core::Result<()> {
        let info = unsafe { info.as_mut() }.ok_or(E_INVALIDARG)?;
        *info = TF_LANGBARITEMINFO {
            clsidService: CLSID_HE_IME,
            guidItem: GUID_LBI_INPUTMODE,
            dwStyle: TF_LBI_STYLE_BTN_BUTTON | TF_LBI_STYLE_SHOWNINTRAY,
            ..Default::default()
        };
        for (dst, ch) in info.szDescription.iter_mut().zip("鹤提示输入模式".encode_utf16()) {
            *dst = ch;
        }
        Ok(())
    }

    fn GetStatus(&self) -> windows::core::Result<u32> {
        Ok(if self.mode_item_hidden.get() { TF_LBI_STATUS_HIDDEN } else { 0 })
    }

    fn Show(&self, show: BOOL) -> windows::core::Result<()> {
        let hidden = !show.as_bool();
        if self.mode_item_hidden.replace(hidden) != hidden {
            self.notify_mode_item(TF_LBI_STATUS);
        }
        Ok(())
    }

    fn GetTooltipString(&self) -> windows::core::Result<BSTR> {
        Ok(BSTR::from(if self.english_mode() { "鹤提示 · 英文半角" } else { "鹤提示 · 中文" }))
    }
}

impl ITfLangBarItemButton_Impl for HeTextService_Impl {
    fn OnClick(&self, click: TfLBIClick, _: &POINT, _: *const RECT) -> windows::core::Result<()> {
        if click == TF_LBI_CLK_LEFT {
            let context = self.inner.borrow().active_context.clone();
            if let Some(ctx) = context {
                self.toggle_input_mode(&ctx)?;
            }
        }
        Ok(())
    }

    fn InitMenu(&self, menu: Option<&ITfMenu>) -> windows::core::Result<()> {
        let Some(menu) = menu else { return Ok(()); };
        let label: Vec<u16> = "词库管理…".encode_utf16().collect();
        unsafe {
            menu.AddMenuItem(
                MENU_DICTIONARY,
                0,
                HBITMAP::default(),
                HBITMAP::default(),
                &label,
                std::ptr::null_mut(),
            )?;
        }
        Ok(())
    }

    fn OnMenuSelect(&self, uid: u32) -> windows::core::Result<()> {
        if uid == MENU_DICTIONARY {
            open_dictionary_manager();
        }
        Ok(())
    }

    fn GetIcon(&self) -> windows::core::Result<HICON> {
        super::mode_icon::create(self.english_mode())
    }

    fn GetText(&self) -> windows::core::Result<BSTR> {
        Ok(BSTR::from(if self.english_mode() { "英" } else { "中" }))
    }
}

impl ITfSource_Impl for HeTextService_Impl {
    fn AdviseSink(&self, iid: *const GUID, unknown: Option<&IUnknown>) -> windows::core::Result<u32> {
        const CONNECT_E_CANNOTCONNECT: HRESULT = HRESULT(0x8004_0202u32 as i32);
        const CONNECT_E_ADVISELIMIT: HRESULT = HRESULT(0x8004_0201u32 as i32);
        if unsafe { iid.as_ref() } != Some(&ITfLangBarItemSink::IID) {
            return Err(CONNECT_E_CANNOTCONNECT.into());
        }
        let sink = unknown.ok_or(E_INVALIDARG)?.cast()?;
        let mut slot = self.mode_sink.borrow_mut();
        if slot.is_some() {
            return Err(CONNECT_E_ADVISELIMIT.into());
        }
        *slot = Some(sink);
        Ok(1)
    }

    fn UnadviseSink(&self, cookie: u32) -> windows::core::Result<()> {
        const CONNECT_E_NOCONNECTION: HRESULT = HRESULT(0x8004_0200u32 as i32);
        if cookie != 1 || self.mode_sink.borrow_mut().take().is_none() {
            return Err(CONNECT_E_NOCONNECTION.into());
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn mode_indicator_exposes_the_windows_tray_item() {
    use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

    let button: ITfLangBarItemButton = HeTextService::new().into();
    let item: ITfLangBarItem = button.cast().unwrap();
    assert!(button.cast::<ITfSource>().is_ok());
    let mut info = TF_LANGBARITEMINFO::default();
    unsafe { item.GetInfo(&mut info) }.unwrap();
    assert_eq!(info.guidItem, GUID_LBI_INPUTMODE);
    assert_eq!(unsafe { button.GetText() }.unwrap().to_string(), "中");
    unsafe {
        DestroyIcon(button.GetIcon().unwrap()).unwrap();
        DestroyIcon(super::mode_icon::create(true).unwrap()).unwrap();
    }
}

impl ITfCompositionSink_Impl for HeTextService_Impl {
    fn OnCompositionTerminated(
        &self,
        _ecwrite: u32,
        _pcomposition: Option<&ITfComposition>,
    ) -> windows::core::Result<()> {
        self.inner.borrow_mut().clear_active_composition();
        Ok(())
    }
}

#[implement(ITfEditSession)]
struct EditSession {
    inner: Rc<RefCell<ServiceInner>>,
    comp_sink: ITfCompositionSink,
    context: ITfContext,
    committed: String,
    preedit: String,
    candidates: CandidatePage,
    page_only: bool,
}

impl ITfEditSession_Impl for EditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> windows::core::Result<()> {
        let result = self.update_composition(ec);
        self.update_candidates(ec, result.as_ref().ok().and_then(|range| range.as_ref()));
        result.map(|_| ())
    }
}

impl EditSession_Impl {
    fn update_composition(
        &self,
        ec: u32,
    ) -> windows::core::Result<Option<windows::Win32::UI::TextServices::ITfRange>> {
        let existing_comp = self.inner.borrow().active_composition.clone();
        if self.page_only {
            return existing_comp.map(|comp| unsafe { comp.GetRange() }).transpose();
        }
        let mut anchor_range = None;

        if let Some(comp) = existing_comp {
            let comp_range = unsafe { comp.GetRange()? };
            if !self.committed.is_empty() && !self.preedit.is_empty() {
                let committed_w: Vec<u16> = self.committed.encode_utf16().collect();
                unsafe {
                    comp_range.SetText(ec, 0, &committed_w)?;
                    comp_range.Collapse(ec, TF_ANCHOR_END)?;
                    set_selection_range(&self.context, ec, &comp_range)?;
                    comp.EndComposition(ec)?;
                }
                let ctx_comp: ITfContextComposition = self.context.cast()?;
                let new_comp =
                    unsafe { ctx_comp.StartComposition(ec, &comp_range, &self.comp_sink)? };
                let new_range = unsafe { new_comp.GetRange()? };
                let preedit_w: Vec<u16> = self.preedit.encode_utf16().collect();
                unsafe {
                    new_range.SetText(ec, 0, &preedit_w)?;
                    let caret = new_range.Clone()?;
                    caret.Collapse(ec, TF_ANCHOR_END)?;
                    set_selection_range(&self.context, ec, &caret)?;
                }
                anchor_range = Some(new_range);
                self.inner.borrow_mut().active_composition = Some(new_comp);
            } else if !self.committed.is_empty() {
                let committed_w: Vec<u16> = self.committed.encode_utf16().collect();
                unsafe {
                    comp_range.SetText(ec, 0, &committed_w)?;
                    comp_range.Collapse(ec, TF_ANCHOR_END)?;
                    set_selection_range(&self.context, ec, &comp_range)?;
                    comp.EndComposition(ec)?;
                }
                self.inner.borrow_mut().active_composition = None;
            } else if !self.preedit.is_empty() {
                let preedit_w: Vec<u16> = self.preedit.encode_utf16().collect();
                unsafe {
                    comp_range.SetText(ec, 0, &preedit_w)?;
                    let caret = comp_range.Clone()?;
                    caret.Collapse(ec, TF_ANCHOR_END)?;
                    set_selection_range(&self.context, ec, &caret)?;
                }
                anchor_range = Some(comp_range);
            } else {
                unsafe {
                    comp_range.SetText(ec, 0, &[])?;
                    comp_range.Collapse(ec, TF_ANCHOR_END)?;
                    set_selection_range(&self.context, ec, &comp_range)?;
                    comp.EndComposition(ec)?;
                }
                self.inner.borrow_mut().active_composition = None;
            }
        } else {
            if !self.committed.is_empty() {
                let committed_w: Vec<u16> = self.committed.encode_utf16().collect();
                let insert: ITfInsertAtSelection = self.context.cast()?;
                let range = unsafe {
                    insert.InsertTextAtSelection(
                        ec,
                        INSERT_TEXT_AT_SELECTION_FLAGS(0),
                        &committed_w,
                    )?
                };
                unsafe {
                    range.Collapse(ec, TF_ANCHOR_END)?;
                    set_selection_range(&self.context, ec, &range)?;
                }
                if !self.preedit.is_empty() {
                    let ctx_comp: ITfContextComposition = self.context.cast()?;
                    let new_comp =
                        unsafe { ctx_comp.StartComposition(ec, &range, &self.comp_sink)? };
                    let new_range = unsafe { new_comp.GetRange()? };
                    let preedit_w: Vec<u16> = self.preedit.encode_utf16().collect();
                    unsafe {
                        new_range.SetText(ec, 0, &preedit_w)?;
                        let caret = new_range.Clone()?;
                        caret.Collapse(ec, TF_ANCHOR_END)?;
                        set_selection_range(&self.context, ec, &caret)?;
                    }
                    anchor_range = Some(new_range);
                    self.inner.borrow_mut().active_composition = Some(new_comp);
                }
            } else if !self.preedit.is_empty() {
                let insert: ITfInsertAtSelection = self.context.cast()?;
                let range = unsafe {
                    insert.InsertTextAtSelection(ec, TF_IAS_QUERYONLY, &[])?
                };
                let ctx_comp: ITfContextComposition = self.context.cast()?;
                let new_comp =
                    unsafe { ctx_comp.StartComposition(ec, &range, &self.comp_sink)? };
                let new_range = unsafe { new_comp.GetRange()? };
                let preedit_w: Vec<u16> = self.preedit.encode_utf16().collect();
                unsafe {
                    range.SetText(ec, 0, &preedit_w)?;
                    let caret = range.Clone()?;
                    caret.Collapse(ec, TF_ANCHOR_END)?;
                    set_selection_range(&self.context, ec, &caret)?;
                }
                anchor_range = Some(new_range);
                self.inner.borrow_mut().active_composition = Some(new_comp);
            }
        }

        Ok(anchor_range)
    }

    fn update_candidates(
        &self,
        ec: u32,
        anchor_range: Option<&windows::Win32::UI::TextServices::ITfRange>,
    ) {
        let mut inner = self.inner.borrow_mut();
        if !inner.active_context.as_ref().is_some_and(|ctx| ctx == &self.context) {
            return;
        }
        if self.candidates.rows.is_empty() {
            inner.hide_candidates();
            return;
        }

        let mut win = inner.candidate_win.take();
        drop(inner);
        let owner = unsafe {
            self.context.GetActiveView()
                .and_then(|view| view.GetWnd())
                .ok()
                .filter(|hwnd| !hwnd.0.is_null())
                .unwrap_or_else(|| GetFocus())
        };
        win = win.filter(|window| window.owner == owner);
        if win.is_none() {
            let weak = Rc::downgrade(&self.inner);
            let sink = self.comp_sink.clone();
            win = CandidateWindow::new(owner, Rc::new(move |action| {
                on_candidate_clicked(&weak, &sink, action);
            })).ok();
        }
        let rect = resolve_anchor_rect(&self.context, ec, anchor_range);
        if let Some(window) = win {
            if window.show(&self.candidates, rect).is_ok() {
                self.inner.borrow_mut().candidate_win = Some(window);
            }
        }
    }
}

unsafe fn set_selection_range(
    context: &ITfContext,
    ec: u32,
    range: &windows::Win32::UI::TextServices::ITfRange,
) -> windows::core::Result<()> {
    let mut sel = [TF_SELECTION {
        range: std::mem::ManuallyDrop::new(Some(range.clone())),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_NONE,
            fInterimChar: BOOL(0),
        },
    }];
    let res = context.SetSelection(ec, &sel);
    std::mem::ManuallyDrop::drop(&mut sel[0].range);
    res
}

fn resolve_anchor_rect(
    context: &ITfContext,
    ec: u32,
    range: Option<&windows::Win32::UI::TextServices::ITfRange>,
) -> RECT {
    if let Some(r) = range {
        if let Ok(view) = unsafe { context.GetActiveView() } {
            let mut rc = RECT::default();
            let mut clipped = BOOL(0);
            if unsafe { view.GetTextExt(ec, r, &mut rc, &mut clipped) }.is_ok()
                && (rc.right > rc.left || rc.bottom > rc.top)
            {
                return rc;
            }
        }
    }

    let mut sel = [TF_SELECTION::default()];
    let mut fetched = 0u32;
    if unsafe { context.GetSelection(ec, TF_DEFAULT_SELECTION, &mut sel, &mut fetched) }.is_ok()
        && fetched > 0
    {
        if let Some(r) = (*sel[0].range).as_ref() {
            if let Ok(view) = unsafe { context.GetActiveView() } {
                let mut rc = RECT::default();
                let mut clipped = BOOL(0);
                if unsafe { view.GetTextExt(ec, r, &mut rc, &mut clipped) }.is_ok()
                    && (rc.right > rc.left || rc.bottom > rc.top)
                {
                    unsafe { std::mem::ManuallyDrop::drop(&mut sel[0].range) };
                    return rc;
                }
            }
        }
        unsafe { std::mem::ManuallyDrop::drop(&mut sel[0].range) };
    }

    let mut gti = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetGUIThreadInfo(0, &mut gti) }.is_ok() && !gti.hwndCaret.0.is_null() {
        let mut tl = POINT {
            x: gti.rcCaret.left,
            y: gti.rcCaret.top,
        };
        let mut br = POINT {
            x: gti.rcCaret.right,
            y: gti.rcCaret.bottom,
        };
        unsafe {
            let _ = ClientToScreen(gti.hwndCaret, &mut tl);
            let _ = ClientToScreen(gti.hwndCaret, &mut br);
        }
        return RECT {
            left: tl.x,
            top: tl.y,
            right: br.x,
            bottom: br.y,
        };
    }

    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    RECT {
        left: pt.x,
        top: pt.y,
        right: pt.x + 1,
        bottom: pt.y + 20,
    }
}

fn is_shift_vk(vk: u16) -> bool {
    vk == VK_SHIFT.0 || vk == VK_LSHIFT.0 || vk == VK_RSHIFT.0
}

fn shift_key(vk: u16, lparam: LPARAM) -> Option<u16> {
    if vk == VK_SHIFT.0 {
        return Some(if (lparam.0 >> 16) & 0xff == 0x36 { VK_RSHIFT.0 } else { VK_LSHIFT.0 });
    }
    is_shift_vk(vk).then_some(vk)
}

#[cfg(test)]
#[test]
fn shift_taps_toggle_once_and_shortcuts_do_not_toggle() {
    let mut tap = ShiftTap::default();
    let left = LPARAM(0x2a << 16);
    let right = LPARAM(0x36 << 16);
    tap.key_down(VK_SHIFT.0, left, false);
    tap.key_down(VK_LSHIFT.0, left, false);
    assert!(tap.key_up(VK_LSHIFT.0, left, false));
    assert!(!tap.key_up(VK_SHIFT.0, left, false));

    tap.key_down(VK_RSHIFT.0, right, false);
    tap.key_down(u16::from(b'A'), LPARAM(0), false);
    assert!(!tap.key_up(VK_SHIFT.0, right, false));

    tap.key_down(VK_SHIFT.0, left, false);
    tap.key_down(VK_SHIFT.0, right, false);
    assert!(!tap.key_up(VK_SHIFT.0, right, false));
    assert!(!tap.key_up(VK_SHIFT.0, left, false));

    tap.key_down(VK_RSHIFT.0, right, true);
    assert!(!tap.key_up(VK_RSHIFT.0, right, false));
    tap.key_down(VK_RSHIFT.0, right, false);
    assert!(tap.key_up(VK_SHIFT.0, right, false));
}

fn is_key_down(vk: u16) -> bool {
    (unsafe { GetKeyState(vk as i32) } as u16 & 0x8000) != 0
}

fn is_caps_on() -> bool {
    (unsafe { GetKeyState(VK_CAPITAL.0 as i32) } as u16 & 1) != 0
}

fn has_non_shift_modifier() -> bool {
    is_key_down(VK_CONTROL.0)
        || is_key_down(VK_MENU.0)
        || is_key_down(VK_LWIN.0)
        || is_key_down(VK_RWIN.0)
}

fn translate_key(vk: u16, lparam: LPARAM, input: &InputSession) -> Option<KeyAction> {
    let session = &input.state;
    if session.english {
        return None;
    }
    let has_code = !session.code.is_empty();
    let shift = is_key_down(VK_SHIFT.0);
    let page_direction = match vk {
        v if v == VK_LEFT.0 || v == VK_PRIOR.0 => Some(false),
        v if v == VK_RIGHT.0 || v == VK_NEXT.0 => Some(true),
        _ => None,
    };
    if let Some(forward) = page_direction {
        return (!shift && has_code && input.dictionary.as_ref().is_some_and(|dict| session.page_count(dict) > 1))
            .then_some(KeyAction::Page(forward));
    }
    if !shift {
        match vk {
            0x41..=0x5A => {
                let c = (b'a' + (vk - 0x41) as u8) as char;
                return Some(KeyAction::Char(c));
            }
            v if v == VK_OEM_1.0 => return Some(KeyAction::Char(';')),
            _ => {}
        }
    }

    match vk {
        v if v == VK_BACK.0 && has_code => Some(KeyAction::Backspace),
        v if v == VK_ESCAPE.0 && has_code => Some(KeyAction::Escape),
        v if v == VK_RETURN.0 && has_code => Some(KeyAction::Enter),
        v if v == VK_SPACE.0 && has_code && !shift => Some(KeyAction::Char(' ')),
        0x31..=0x39 if has_code && !shift => {
            let c = (b'1' + (vk - 0x31) as u8) as char;
            Some(KeyAction::Char(c))
        }
        v if v == VK_OEM_4.0 && has_code && !shift => Some(KeyAction::Page(false)),
        v if v == VK_OEM_6.0 && has_code && !shift => Some(KeyAction::Page(true)),
        _ => {
            let mut state = [0u8; 256];
            if unsafe { GetKeyboardState(&mut state) }.is_err() {
                return None;
            }
            let scan = ((lparam.0 >> 16) & 0xff) as u32;
            let mut buf = [0u16; 4];
            // TSF may ask about the same key in both OnTestKeyDown and OnKeyDown.
            const NO_KEYBOARD_STATE_CHANGE: u32 = 1 << 2;
            let len = unsafe {
                ToUnicode(vk as u32, scan, Some(&state), &mut buf, NO_KEYBOARD_STATE_CHANGE)
            };
            if len == 1 {
                char::from_u32(buf[0] as u32)
                    .filter(|c| !c.is_control() && (has_code || c.is_ascii_punctuation()))
                    .map(KeyAction::Char)
            } else {
                None
            }
        }
    }
}
