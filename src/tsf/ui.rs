use super::module_handle;
use crate::Candidate;
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::rc::Rc;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetMonitorInfoW,
    MonitorFromPoint, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, LoadCursorW,
    RegisterClassExW, SetWindowLongPtrW, ShowWindow, UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW,
    GWLP_USERDATA, IDC_ARROW, MA_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_LBUTTONDOWN,
    WM_MOUSEACTIVATE, WM_NCDESTROY, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

const WINDOW_CLASS: PCWSTR = w!("HeImeCandidateWindow");

#[cfg(test)]
#[test]
fn candidate_window_shows() {
    let win =
        CandidateWindow::new(HWND::default(), Rc::new(|_| {})).expect("create candidate window");
    let mut page = CandidatePage {
        rows: vec![Candidate {
            text: "的".into(),
            hint: None,
            shape_hint: Some("白(b)＋勺(u)"),
        }],
        index: 0,
        total: 2,
    };
    let anchor = RECT {
        left: 100,
        top: 100,
        right: 110,
        bottom: 120,
    };
    win.show(&page, anchor).expect("render candidate window");
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    assert!(unsafe { IsWindowVisible(win.hwnd) }.as_bool());
    assert!(win
        .data
        .hit_rects
        .borrow()
        .iter()
        .any(|(_, action)| *action == CandidateAction::Page(true)));
    assert!(!win
        .data
        .hit_rects
        .borrow()
        .iter()
        .any(|(_, action)| *action == CandidateAction::Page(false)));
    page.index = 1;
    win.show(&page, anchor).expect("render last candidate page");
    assert!(win
        .data
        .hit_rects
        .borrow()
        .iter()
        .any(|(_, action)| *action == CandidateAction::Page(false)));
    assert!(!win
        .data
        .hit_rects
        .borrow()
        .iter()
        .any(|(_, action)| *action == CandidateAction::Page(true)));
}

const PRIMARY_COLOR: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 176.0 / 255.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};
const SECONDARY_COLOR: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 0.0,
    g: 128.0 / 255.0,
    b: 1.0,
    a: 1.0,
};
const HINT_GRAY: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 128.0 / 255.0,
    g: 128.0 / 255.0,
    b: 128.0 / 255.0,
    a: 1.0,
};
const HINT_RED: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 210.0 / 255.0,
    g: 30.0 / 255.0,
    b: 30.0 / 255.0,
    a: 1.0,
};
const SHAPE_COLOR: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 0.28,
    g: 0.36,
    b: 0.43,
    a: 1.0,
};
const BAR_FILL: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};
const BAR_BORDER: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 198.0 / 255.0,
    g: 198.0 / 255.0,
    b: 198.0 / 255.0,
    a: 1.0,
};
const BAR_SHADOW: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.12,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CandidateAction {
    Select(usize),
    Page(bool),
}

#[derive(Default)]
pub(super) struct CandidatePage {
    pub rows: Vec<Candidate>,
    pub index: usize,
    pub total: usize,
}

type ClickCallback = Rc<dyn Fn(CandidateAction)>;

struct WindowUserData {
    hit_rects: RefCell<Vec<(RECT, CandidateAction)>>,
    on_click: ClickCallback,
}

struct MeasuredCandidate {
    primary_layout: IDWriteTextLayout,
    primary_width: f32,
    primary_height: f32,
    hint_layout: Option<(IDWriteTextLayout, f32, f32, bool)>,
    shape_layout: Option<IDWriteTextLayout>,
    column_width: f32,
    color: D2D1_COLOR_F,
}

pub struct CandidateWindow {
    hwnd: HWND,
    data: Box<WindowUserData>,
    pub owner: HWND,
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    text_format: IDWriteTextFormat,
    dc_target: ID2D1DCRenderTarget,
}

impl CandidateWindow {
    pub(super) fn new(owner: HWND, on_click: ClickCallback) -> windows::core::Result<Self> {
        let hinst = module_handle();
        let d2d: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }?;
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }?;
        let text_format = unsafe {
            dwrite.CreateTextFormat(
                w!("Microsoft YaHei UI"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                20.0,
                w!("zh-CN"),
            )
        }?;

        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: Default::default(),
        };
        let dc_target = unsafe { d2d.CreateDCRenderTarget(&props) }?;

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            lpszClassName: WINDOW_CLASS,
            ..Default::default()
        };
        let data = Box::new(WindowUserData {
            hit_rects: RefCell::new(Vec::new()),
            on_click,
        });
        let instance: HINSTANCE = hinst.into();
        let hwnd = unsafe {
            let _ = RegisterClassExW(&wc);
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                WINDOW_CLASS,
                w!(""),
                WS_POPUP,
                0,
                0,
                1,
                1,
                owner,
                None,
                instance,
                Some(std::ptr::from_ref(data.as_ref()).cast::<c_void>()),
            )?
        };

        Ok(Self {
            hwnd,
            data,
            owner,
            d2d,
            dwrite,
            text_format,
            dc_target,
        })
    }

    pub fn hide(&self) {
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    pub(super) fn show(&self, page: &CandidatePage, anchor: RECT) -> windows::core::Result<()> {
        let candidates = &page.rows;
        if candidates.is_empty() {
            self.hide();
            return Ok(());
        }

        let item_gap = 18.0_f32;
        let mut content_w = 0.0_f32;
        let mut max_h = 26.0_f32;
        let mut navigation = Vec::new();
        if page.total > 1 {
            let label = format!("{}/{}", page.index + 1, page.total);
            for (text, action) in [
                (
                    "‹",
                    (page.index > 0).then_some(CandidateAction::Page(false)),
                ),
                (label.as_str(), None),
                (
                    "›",
                    (page.index + 1 < page.total).then_some(CandidateAction::Page(true)),
                ),
            ] {
                let utf16: Vec<u16> = text.encode_utf16().collect();
                let layout = unsafe {
                    self.dwrite
                        .CreateTextLayout(&utf16, &self.text_format, 200.0, 100.0)
                }?;
                let mut metrics = DWRITE_TEXT_METRICS::default();
                unsafe { layout.GetMetrics(&mut metrics) }?;
                let width = metrics.widthIncludingTrailingWhitespace + 14.0;
                content_w += width;
                max_h = max_h.max(metrics.height);
                navigation.push((layout, metrics, width, action));
            }
            content_w += item_gap;
        }

        let _ = &self.d2d;
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96) as f32;
        let scale = dpi / 96.0;

        let pad_x = 16.0_f32;
        let pad_y = 9.0_f32;
        let corner_radius = 12.0_f32;
        let shadow_margin = 3.0_f32;

        let mut measured = Vec::with_capacity(candidates.len());
        let mut shape_height = 0.0_f32;
        let shape_gap = 3.0_f32;

        for (i, c) in candidates.iter().enumerate() {
            let primary_str = format!("{} {}", i + 1, c.text);
            let primary_utf16: Vec<u16> = primary_str.encode_utf16().collect();
            let primary_layout = unsafe {
                self.dwrite
                    .CreateTextLayout(&primary_utf16, &self.text_format, 2000.0, 200.0)
            }?;
            let mut m = DWRITE_TEXT_METRICS::default();
            unsafe { primary_layout.GetMetrics(&mut m) }?;
            let primary_w = m.widthIncludingTrailingWhitespace;
            max_h = max_h.max(m.height);

            let hint_layout = if let Some(h) = &c.hint {
                let hint_str = format!(" ({})", h.text);
                let hint_utf16: Vec<u16> = hint_str.encode_utf16().collect();
                let hl = unsafe {
                    self.dwrite
                        .CreateTextLayout(&hint_utf16, &self.text_format, 2000.0, 200.0)
                }?;
                let mut hm = DWRITE_TEXT_METRICS::default();
                unsafe { hl.GetMetrics(&mut hm) }?;
                max_h = max_h.max(hm.height);
                Some((hl, hm.widthIncludingTrailingWhitespace, hm.height, h.red))
            } else {
                None
            };

            let mut column_width = primary_w + hint_layout.as_ref().map_or(0.0, |hint| hint.1);
            let shape_layout = if let Some(shape) = c.shape_hint {
                let utf16: Vec<u16> = shape.encode_utf16().collect();
                let layout = unsafe {
                    let layout =
                        self.dwrite
                            .CreateTextLayout(&utf16, &self.text_format, 2000.0, 100.0)?;
                    layout.SetFontSize(
                        14.0,
                        DWRITE_TEXT_RANGE {
                            startPosition: 0,
                            length: utf16.len() as u32,
                        },
                    )?;
                    layout
                };
                let mut metrics = DWRITE_TEXT_METRICS::default();
                unsafe { layout.GetMetrics(&mut metrics) }?;
                column_width = column_width.max(metrics.widthIncludingTrailingWhitespace);
                shape_height = shape_height.max(metrics.height);
                Some(layout)
            } else {
                None
            };
            content_w += column_width;

            if i > 0 {
                content_w += item_gap;
            }

            measured.push(MeasuredCandidate {
                primary_layout,
                primary_width: primary_w,
                primary_height: m.height,
                hint_layout,
                shape_layout,
                column_width,
                color: if i == 0 {
                    PRIMARY_COLOR
                } else {
                    SECONDARY_COLOR
                },
            });
        }

        let bar_w = content_w + pad_x * 2.0;
        let shape_row = if shape_height > 0.0 {
            shape_height + shape_gap
        } else {
            0.0
        };
        let bar_h = max_h + shape_row + pad_y * 2.0;
        let total_dip_w = bar_w + shadow_margin * 2.0;
        let total_dip_h = bar_h + shadow_margin * 2.0;

        let px_w = (total_dip_w * scale).ceil() as i32;
        let px_h = (total_dip_h * scale).ceil() as i32;

        let hdc_mem = unsafe { CreateCompatibleDC(None) };
        if hdc_mem.0.is_null() {
            return Err(windows::core::Error::from_win32());
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: px_w,
                biHeight: -px_h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbmp: HBITMAP =
            unsafe { CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }?;
        let old_obj: HGDIOBJ = unsafe { SelectObject(hdc_mem, HGDIOBJ(hbmp.0)) };

        let bind_rect = RECT {
            left: 0,
            top: 0,
            right: px_w,
            bottom: px_h,
        };

        let draw_res = (|| -> windows::core::Result<Vec<(RECT, CandidateAction)>> {
            unsafe {
                self.dc_target.SetDpi(dpi, dpi);
                self.dc_target.BindDC(hdc_mem, &bind_rect)?;
                self.dc_target.BeginDraw();
                self.dc_target.Clear(Some(&D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                }));

                let shadow_brush = self.dc_target.CreateSolidColorBrush(&BAR_SHADOW, None)?;
                let fill_brush = self.dc_target.CreateSolidColorBrush(&BAR_FILL, None)?;
                let border_brush = self.dc_target.CreateSolidColorBrush(&BAR_BORDER, None)?;
                let primary_brush = self.dc_target.CreateSolidColorBrush(&PRIMARY_COLOR, None)?;
                let secondary_brush = self
                    .dc_target
                    .CreateSolidColorBrush(&SECONDARY_COLOR, None)?;
                let gray_brush = self.dc_target.CreateSolidColorBrush(&HINT_GRAY, None)?;
                let red_brush = self.dc_target.CreateSolidColorBrush(&HINT_RED, None)?;
                let shape_brush = self.dc_target.CreateSolidColorBrush(&SHAPE_COLOR, None)?;

                let shadow_rect = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: shadow_margin,
                        top: shadow_margin + 1.0,
                        right: shadow_margin + bar_w,
                        bottom: shadow_margin + bar_h + 1.0,
                    },
                    radiusX: corner_radius,
                    radiusY: corner_radius,
                };
                self.dc_target
                    .FillRoundedRectangle(&shadow_rect, &shadow_brush);

                let bar_rect = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: shadow_margin,
                        top: shadow_margin,
                        right: shadow_margin + bar_w,
                        bottom: shadow_margin + bar_h,
                    },
                    radiusX: corner_radius,
                    radiusY: corner_radius,
                };
                self.dc_target.FillRoundedRectangle(&bar_rect, &fill_brush);
                self.dc_target
                    .DrawRoundedRectangle(&bar_rect, &border_brush, 1.0, None);

                let mut hit_rects = Vec::with_capacity(measured.len());
                let mut cursor_x = shadow_margin + pad_x;
                for (i, item) in measured.iter().enumerate() {
                    let start_x = cursor_x;
                    let text_y = shadow_margin + pad_y + (max_h - item.primary_height) * 0.5;
                    let brush = if i == 0 || item.color.r > 0.5 {
                        &primary_brush
                    } else {
                        &secondary_brush
                    };
                    self.dc_target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: cursor_x,
                            y: text_y,
                        },
                        &item.primary_layout,
                        brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                    cursor_x += item.primary_width;

                    if let Some((hl, _, hh, is_red)) = &item.hint_layout {
                        let hy = shadow_margin + pad_y + (max_h - *hh) * 0.5;
                        let hbrush = if *is_red { &red_brush } else { &gray_brush };
                        self.dc_target.DrawTextLayout(
                            D2D_POINT_2F { x: cursor_x, y: hy },
                            hl,
                            hbrush,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                        );
                    }

                    if let Some(layout) = &item.shape_layout {
                        self.dc_target.DrawTextLayout(
                            D2D_POINT_2F {
                                x: start_x,
                                y: shadow_margin + pad_y + max_h + shape_gap,
                            },
                            layout,
                            &shape_brush,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                        );
                    }
                    cursor_x = start_x + item.column_width;

                    hit_rects.push((
                        RECT {
                            left: (start_x * scale).floor() as i32,
                            top: (shadow_margin * scale).floor() as i32,
                            right: (cursor_x * scale).ceil() as i32,
                            bottom: ((shadow_margin + bar_h) * scale).ceil() as i32,
                        },
                        CandidateAction::Select(i),
                    ));
                    cursor_x += item_gap;
                }

                for (layout, metrics, width, action) in &navigation {
                    let brush = if action.is_some() {
                        &secondary_brush
                    } else {
                        &gray_brush
                    };
                    self.dc_target.DrawTextLayout(
                        D2D_POINT_2F {
                            x: cursor_x + 7.0,
                            y: shadow_margin + pad_y + (max_h - metrics.height) * 0.5,
                        },
                        layout,
                        brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                    if let Some(action) = action {
                        hit_rects.push((
                            RECT {
                                left: (cursor_x * scale).floor() as i32,
                                top: (shadow_margin * scale).floor() as i32,
                                right: ((cursor_x + width) * scale).ceil() as i32,
                                bottom: ((shadow_margin + bar_h) * scale).ceil() as i32,
                            },
                            *action,
                        ));
                    }
                    cursor_x += width;
                }

                self.dc_target.EndDraw(None, None)?;
                Ok(hit_rects)
            }
        })();

        let hit_rects = match draw_res {
            Ok(rects) => rects,
            Err(e) => {
                unsafe {
                    SelectObject(hdc_mem, old_obj);
                    let _ = DeleteObject(HGDIOBJ(hbmp.0));
                    let _ = DeleteDC(hdc_mem);
                }
                return Err(e);
            }
        };

        let pos = clamp_to_monitor(anchor, px_w, px_h, (shadow_margin * scale).round() as i32);
        let size = SIZE { cx: px_w, cy: px_h };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        let update_res = unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&pos),
                Some(&size),
                hdc_mem,
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        };

        unsafe {
            SelectObject(hdc_mem, old_obj);
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            let _ = DeleteDC(hdc_mem);
        }

        update_res?;
        *self.data.hit_rects.borrow_mut() = hit_rects;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(())
    }
}

impl Drop for CandidateWindow {
    fn drop(&mut self) {
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
    }
}

fn clamp_to_monitor(anchor: RECT, win_w: i32, win_h: i32, margin: i32) -> POINT {
    let pt = POINT {
        x: anchor.left,
        y: anchor.bottom,
    };
    let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let gap = 4;
    let mut x = anchor.left - margin;
    let mut y = anchor.bottom + gap - margin;

    if unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool() {
        let work = mi.rcWork;
        if x + win_w > work.right {
            x = (work.right - win_w).max(work.left);
        }
        if x < work.left {
            x = work.left;
        }
        if y + win_h > work.bottom {
            let above_y = anchor.top - gap - win_h + margin;
            if above_y >= work.top {
                y = above_y;
            } else {
                y = (work.bottom - win_h).max(work.top);
            }
        }
        if y < work.top {
            y = work.top;
        }
    }

    POINT { x, y }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        windows::Win32::UI::WindowsAndMessaging::WM_NCCREATE => {
            let cs = lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW;
            if !cs.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowUserData;
            if let Some(data) = ptr.as_ref() {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let action = data.hit_rects.borrow().iter().find_map(|(r, action)| {
                    (x >= r.left && x < r.right && y >= r.top && y < r.bottom).then_some(*action)
                });
                if let Some(action) = action {
                    let callback = data.on_click.clone();
                    callback(action);
                }
            }
            LRESULT(0)
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
