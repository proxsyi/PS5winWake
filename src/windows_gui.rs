//! Dark-themed, centered native Win32 dialogs for the double-click-friendly
//! setup wizard (`learn_ps5_target.exe` only — `wake_ps5.exe` has no UI at
//! all). No new GUI toolkit dependency: hand-built windows with owner-drawn
//! buttons and a dark color scheme, using only `windows-sys` FFI bindings
//! already used elsewhere in this crate.

use std::ffi::c_void;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreatePen, CreateSolidBrush,
    DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW,
    FF_DONTCARE, FW_NORMAL, FillRect, GetStockObject, HBRUSH, HDC, NULL_BRUSH, OUT_DEFAULT_PRECIS,
    PS_SOLID, Rectangle, SelectObject, SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DEFAULT, ODS_SELECTED};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_OWNERDRAW, CW_USEDEFAULT, CreateWindowExW,
    DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW, GetWindowLongPtrW,
    GetWindowTextW, IDC_ARROW, LoadCursorW, MSG, PostQuitMessage, RegisterClassExW,
    SPI_GETWORKAREA, SW_SHOW, SWP_NOSIZE, SWP_NOZORDER, SendMessageW, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, SystemParametersInfoW, TranslateMessage, WM_CLOSE, WM_COMMAND,
    WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_SETFONT, WNDCLASSEXW, WNDPROC,
    WS_BORDER, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE,
};

// Not re-exported by windows-sys; value per winuser.h (SS_LEFT = 0x00000000L).
const SS_LEFT: u32 = 0x0000_0000;

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const COLOR_BG: u32 = rgb(0x1E, 0x1E, 0x1E);
const COLOR_SURFACE: u32 = rgb(0x2B, 0x2B, 0x2B);
const COLOR_BORDER: u32 = rgb(0x3C, 0x3C, 0x3C);
const COLOR_TEXT: u32 = rgb(0xE8, 0xE8, 0xE8);
const COLOR_ACCENT_BLUE: u32 = rgb(0x4C, 0x8B, 0xF5);
const COLOR_ACCENT_RED: u32 = rgb(0xE2, 0x5A, 0x5A);

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Applies the dark window frame/titlebar (Windows 10 20H1+ / Windows 11).
/// A no-op (silently ignored by `DwmSetWindowAttribute`) on older Windows.
fn apply_dark_titlebar(hwnd: HWND) {
    unsafe {
        let enabled: i32 = 1;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &enabled as *const i32 as *const c_void,
            size_of::<i32>() as u32,
        );
    }
}

/// Moves (already-created, not-yet-shown) `hwnd` to the center of the
/// primary monitor's work area.
fn center_window(hwnd: HWND, width: i32, height: i32) {
    unsafe {
        let mut work_area: RECT = std::mem::zeroed();
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut work_area as *mut RECT as *mut c_void,
            0,
        );
        let work_width = work_area.right - work_area.left;
        let work_height = work_area.bottom - work_area.top;
        let x = work_area.left + (work_width - width) / 2;
        let y = work_area.top + (work_height - height) / 2;
        SetWindowPos(hwnd, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
    }
}

/// Creates the shared modern dialog font (Segoe UI, ~12pt). These dialogs
/// are short-lived enough that each one creating and deleting its own font
/// handle on `WM_DESTROY` is simpler than sharing one across calls.
fn create_dialog_font() -> isize {
    unsafe {
        let face = to_wide("Segoe UI");
        CreateFontW(
            -16,
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            (DEFAULT_PITCH as u32) | (FF_DONTCARE as u32),
            face.as_ptr(),
        ) as isize
    }
}

fn apply_dialog_font(hwnd: HWND, font: isize) {
    unsafe {
        SendMessageW(hwnd, WM_SETFONT, font as usize, 1);
    }
}

/// Shared `WM_CTLCOLORSTATIC` handling: dark background, light text, no
/// visible seam around the control.
unsafe fn style_text_on_dark(hdc: HDC) -> HBRUSH {
    unsafe {
        SetTextColor(hdc, COLOR_TEXT);
        SetBkMode(hdc, TRANSPARENT as i32);
        CreateSolidBrush(COLOR_BG)
    }
}

/// Shared `WM_CTLCOLOREDIT` handling: dark surface background, light text.
unsafe fn style_edit_on_dark(hdc: HDC) -> HBRUSH {
    unsafe {
        SetTextColor(hdc, COLOR_TEXT);
        SetBkColor(hdc, COLOR_SURFACE);
        CreateSolidBrush(COLOR_SURFACE)
    }
}

fn darken(color: u32) -> u32 {
    let r = (color & 0xFF) as u16;
    let g = ((color >> 8) & 0xFF) as u16;
    let b = ((color >> 16) & 0xFF) as u16;
    let scale = |c: u16| ((c * 3) / 4) as u8;
    rgb(scale(r), scale(g), scale(b))
}

/// Owner-draws one push button: dark surface fill (accent fill if it's the
/// default/primary button), a subtle border, and centered light text.
unsafe fn draw_owner_button(dis: &DRAWITEMSTRUCT, accent: u32) {
    unsafe {
        let is_default = dis.itemState & ODS_DEFAULT != 0;
        let is_pressed = dis.itemState & ODS_SELECTED != 0;

        let fill = match (is_default, is_pressed) {
            (true, true) => darken(accent),
            (true, false) => accent,
            (false, true) => darken(COLOR_SURFACE),
            (false, false) => COLOR_SURFACE,
        };

        let fill_brush = CreateSolidBrush(fill);
        FillRect(dis.hDC, &dis.rcItem, fill_brush);
        DeleteObject(fill_brush as _);

        let border_pen = CreatePen(PS_SOLID, 1, COLOR_BORDER);
        let old_pen = SelectObject(dis.hDC, border_pen as _);
        let old_brush = SelectObject(dis.hDC, GetStockObject(NULL_BRUSH));
        Rectangle(
            dis.hDC,
            dis.rcItem.left,
            dis.rcItem.top,
            dis.rcItem.right,
            dis.rcItem.bottom,
        );
        SelectObject(dis.hDC, old_pen);
        SelectObject(dis.hDC, old_brush);
        DeleteObject(border_pen as _);

        let mut text_buf = [0u16; 128];
        let len = GetWindowTextW(dis.hwndItem, text_buf.as_mut_ptr(), text_buf.len() as i32);
        SetBkMode(dis.hDC, TRANSPARENT as i32);
        SetTextColor(dis.hDC, COLOR_TEXT);
        let mut rect = dis.rcItem;
        DrawTextW(
            dis.hDC,
            text_buf.as_ptr(),
            len,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
}

fn register_dark_class(class_name: &[u16], wndproc: WNDPROC) {
    unsafe {
        let instance = GetModuleHandleW(null_mut());
        let wnd_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: wndproc,
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: CreateSolidBrush(COLOR_BG),
            lpszClassName: class_name.as_ptr(),
            ..std::mem::zeroed()
        };
        // Re-registering an already-registered class name fails harmlessly;
        // CreateWindowExW below still works off the first registration.
        RegisterClassExW(&wnd_class);
    }
}

/// Shows an OK-only informational / success message. Dark-themed, centered.
pub fn message_box_info(title: &str, text: &str) {
    prompt_choice_styled(title, text, &["OK"], COLOR_ACCENT_BLUE);
}

/// Shows an OK-only error message. Dark-themed, centered.
pub fn message_box_error(title: &str, text: &str) {
    prompt_choice_styled(title, text, &["OK"], COLOR_ACCENT_RED);
}

const ID_EDIT: i32 = 1001;
const ID_OK: i32 = 1002;
const ID_CANCEL: i32 = 1003;

struct TextPromptState {
    edit_hwnd: HWND,
    result: Option<String>,
    font: isize,
}

unsafe extern "system" fn text_prompt_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_CTLCOLORSTATIC => style_text_on_dark(wparam as _) as isize,
            WM_CTLCOLOREDIT => style_edit_on_dark(wparam as _) as isize,
            WM_DRAWITEM => {
                let dis = &*(lparam as *const DRAWITEMSTRUCT);
                draw_owner_button(dis, COLOR_ACCENT_BLUE);
                1
            }
            WM_COMMAND => {
                let control_id = (wparam & 0xFFFF) as i32;
                if control_id == ID_OK || control_id == ID_CANCEL {
                    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TextPromptState;
                    if !state_ptr.is_null() {
                        let state = &mut *state_ptr;
                        if control_id == ID_OK {
                            let mut buffer = [0u16; 256];
                            let len = GetWindowTextW(
                                state.edit_hwnd,
                                buffer.as_mut_ptr(),
                                buffer.len() as i32,
                            );
                            state.result =
                                Some(String::from_utf16_lossy(&buffer[..len.max(0) as usize]));
                        }
                    }
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TextPromptState;
                if !state_ptr.is_null() {
                    DeleteObject((*state_ptr).font as _);
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Shows a small window with a label, a text box, and Save/Cancel. Returns
/// `Some(text)` if Save was clicked, `None` if cancelled or closed.
pub fn prompt_text(title: &str, label: &str) -> Option<String> {
    unsafe {
        let class_name = to_wide("PS5winWakeTextPrompt");
        register_dark_class(&class_name, Some(text_prompt_wndproc));
        let instance = GetModuleHandleW(null_mut());

        let width = 440;
        let height = 170;
        let wide_title = to_wide(title);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide_title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return None;
        }
        apply_dark_titlebar(hwnd);
        center_window(hwnd, width, height);

        let font = create_dialog_font();
        let wide_label = to_wide(label);
        let label_hwnd = CreateWindowExW(
            0,
            to_wide("STATIC").as_ptr(),
            wide_label.as_ptr(),
            WS_CHILD | WS_VISIBLE | SS_LEFT,
            16,
            16,
            400,
            40,
            hwnd,
            null_mut(),
            instance,
            null_mut(),
        );
        apply_dialog_font(label_hwnd, font);

        let edit_hwnd = CreateWindowExW(
            0,
            to_wide("EDIT").as_ptr(),
            to_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP,
            16,
            58,
            400,
            26,
            hwnd,
            ID_EDIT as *mut c_void,
            instance,
            null_mut(),
        );
        apply_dialog_font(edit_hwnd, font);

        let save_btn = CreateWindowExW(
            0,
            to_wide("BUTTON").as_ptr(),
            to_wide("Save").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_DEFPUSHBUTTON as u32) | (BS_OWNERDRAW as u32),
            246,
            98,
            80,
            30,
            hwnd,
            ID_OK as *mut c_void,
            instance,
            null_mut(),
        );
        apply_dialog_font(save_btn, font);
        let cancel_btn = CreateWindowExW(
            0,
            to_wide("BUTTON").as_ptr(),
            to_wide("Cancel").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_OWNERDRAW as u32),
            334,
            98,
            80,
            30,
            hwnd,
            ID_CANCEL as *mut c_void,
            instance,
            null_mut(),
        );
        apply_dialog_font(cancel_btn, font);

        let state = Box::new(TextPromptState {
            edit_hwnd,
            result: None,
            font,
        });
        let state_ptr = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

        ShowWindow(hwnd, SW_SHOW);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let state = Box::from_raw(state_ptr);
        state.result
    }
}

struct CheckboxPromptState {
    confirmed: bool,
    font: isize,
}

const ID_CHECKBOX_BASE: i32 = 2000;
const ID_CHECK_OK: i32 = 2998;
const ID_CHECK_CANCEL: i32 = 2999;

unsafe extern "system" fn checkbox_prompt_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_CTLCOLORSTATIC => style_text_on_dark(wparam as _) as isize,
            WM_DRAWITEM => {
                let dis = &*(lparam as *const DRAWITEMSTRUCT);
                draw_owner_button(dis, COLOR_ACCENT_BLUE);
                1
            }
            WM_COMMAND => {
                let control_id = (wparam & 0xFFFF) as i32;
                if control_id == ID_CHECK_OK || control_id == ID_CHECK_CANCEL {
                    let state_ptr =
                        GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut CheckboxPromptState;
                    if !state_ptr.is_null() {
                        (*state_ptr).confirmed = control_id == ID_CHECK_OK;
                    }
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut CheckboxPromptState;
                if !state_ptr.is_null() {
                    DeleteObject((*state_ptr).font as _);
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Shows a window with one checkbox per entry in `options`, plus
/// Create/Skip. Returns `Some(states)` (one bool per option, in order) if
/// Create was clicked, `None` if Skip was clicked or the window was closed.
pub fn prompt_checkboxes(title: &str, options: &[&str]) -> Option<Vec<bool>> {
    unsafe {
        let class_name = to_wide("PS5winWakeCheckboxPrompt");
        register_dark_class(&class_name, Some(checkbox_prompt_wndproc));
        let instance = GetModuleHandleW(null_mut());

        let height = 60 + (options.len() as i32) * 28 + 56;
        let width = 420;
        let wide_title = to_wide(title);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide_title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return None;
        }
        apply_dark_titlebar(hwnd);
        center_window(hwnd, width, height);
        let font = create_dialog_font();

        let mut checkbox_hwnds = Vec::with_capacity(options.len());
        for (index, option) in options.iter().enumerate() {
            let y = 16 + (index as i32) * 28;
            let checkbox_hwnd = CreateWindowExW(
                0,
                to_wide("BUTTON").as_ptr(),
                to_wide(option).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_AUTOCHECKBOX as u32),
                16,
                y,
                380,
                24,
                hwnd,
                (ID_CHECKBOX_BASE + index as i32) as *mut c_void,
                instance,
                null_mut(),
            );
            apply_dialog_font(checkbox_hwnd, font);
            checkbox_hwnds.push(checkbox_hwnd);
        }

        let button_y = 16 + (options.len() as i32) * 28 + 18;
        let create_btn = CreateWindowExW(
            0,
            to_wide("BUTTON").as_ptr(),
            to_wide("Create").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_DEFPUSHBUTTON as u32) | (BS_OWNERDRAW as u32),
            210,
            button_y,
            90,
            30,
            hwnd,
            ID_CHECK_OK as *mut c_void,
            instance,
            null_mut(),
        );
        apply_dialog_font(create_btn, font);
        let skip_btn = CreateWindowExW(
            0,
            to_wide("BUTTON").as_ptr(),
            to_wide("Skip").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_OWNERDRAW as u32),
            310,
            button_y,
            90,
            30,
            hwnd,
            ID_CHECK_CANCEL as *mut c_void,
            instance,
            null_mut(),
        );
        apply_dialog_font(skip_btn, font);

        let state = Box::new(CheckboxPromptState {
            confirmed: false,
            font,
        });
        let state_ptr = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

        ShowWindow(hwnd, SW_SHOW);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let state = Box::from_raw(state_ptr);
        if !state.confirmed {
            return None;
        }
        Some(
            checkbox_hwnds
                .iter()
                .map(|&hwnd| SendMessageW(hwnd, BM_GETCHECK, 0, 0) == 1)
                .collect(),
        )
    }
}

const ID_CHOICE_BASE: i32 = 3000;

struct ChoicePromptState {
    selected: Option<usize>,
    font: isize,
    accent: u32,
}

unsafe extern "system" fn choice_prompt_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_CTLCOLORSTATIC => style_text_on_dark(wparam as _) as isize,
            WM_DRAWITEM => {
                let dis = &*(lparam as *const DRAWITEMSTRUCT);
                let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ChoicePromptState;
                let accent = if state_ptr.is_null() {
                    COLOR_ACCENT_BLUE
                } else {
                    (*state_ptr).accent
                };
                draw_owner_button(dis, accent);
                1
            }
            WM_COMMAND => {
                let control_id = (wparam & 0xFFFF) as i32;
                if control_id >= ID_CHOICE_BASE {
                    let state_ptr =
                        GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ChoicePromptState;
                    if !state_ptr.is_null() {
                        (*state_ptr).selected = Some((control_id - ID_CHOICE_BASE) as usize);
                    }
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ChoicePromptState;
                if !state_ptr.is_null() {
                    DeleteObject((*state_ptr).font as _);
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Shows a message with one button per entry in `labels`, each labelled
/// with what it actually does (e.g. "Automatic", "Manual") instead of a
/// generic Yes/No/OK. Returns the index of the clicked button, or `None`
/// if the window was closed without a choice.
pub fn prompt_choice(title: &str, message: &str, labels: &[&str]) -> Option<usize> {
    prompt_choice_styled(title, message, labels, COLOR_ACCENT_BLUE)
}

fn prompt_choice_styled(title: &str, message: &str, labels: &[&str], accent: u32) -> Option<usize> {
    unsafe {
        let class_name = to_wide("PS5winWakeChoicePrompt");
        register_dark_class(&class_name, Some(choice_prompt_wndproc));
        let instance = GetModuleHandleW(null_mut());

        let window_width = 480;
        // Generous per-line estimate plus padding, so word-wrapping a
        // slightly-too-long line never clips text instead of just adding
        // a little blank space below it.
        let line_count = message.lines().count().max(1) as i32;
        let label_height = line_count * 24 + 32;
        let window_height = label_height + 114;

        let wide_title = to_wide(title);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide_title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            window_width,
            window_height,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return None;
        }
        apply_dark_titlebar(hwnd);
        center_window(hwnd, window_width, window_height);
        let font = create_dialog_font();

        let wide_message = to_wide(message);
        let label_hwnd = CreateWindowExW(
            0,
            to_wide("STATIC").as_ptr(),
            wide_message.as_ptr(),
            WS_CHILD | WS_VISIBLE | SS_LEFT,
            18,
            18,
            window_width - 52,
            label_height,
            hwnd,
            null_mut(),
            instance,
            null_mut(),
        );
        apply_dialog_font(label_hwnd, font);

        let button_width = 150i32;
        let spacing = 14i32;
        let count = labels.len() as i32;
        let total_width = count * button_width + (count - 1) * spacing;
        let start_x = ((window_width - 16) - total_width) / 2;
        let button_y = label_height + 30;
        for (index, label) in labels.iter().enumerate() {
            let x = start_x + (index as i32) * (button_width + spacing);
            let style = WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | (BS_OWNERDRAW as u32)
                | if index == 0 {
                    BS_DEFPUSHBUTTON as u32
                } else {
                    0
                };
            let btn = CreateWindowExW(
                0,
                to_wide("BUTTON").as_ptr(),
                to_wide(label).as_ptr(),
                style,
                x,
                button_y,
                button_width,
                32,
                hwnd,
                (ID_CHOICE_BASE + index as i32) as *mut c_void,
                instance,
                null_mut(),
            );
            apply_dialog_font(btn, font);
        }

        let state = Box::new(ChoicePromptState {
            selected: None,
            font,
            accent,
        });
        let state_ptr = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

        ShowWindow(hwnd, SW_SHOW);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let state = Box::from_raw(state_ptr);
        state.selected
    }
}

/// Shows a message with a single button labelled with what it does (e.g.
/// "Continue") instead of a generic OK.
pub fn prompt_continue(title: &str, message: &str, button_label: &str) {
    prompt_choice(title, message, &[button_label]);
}
