//! Minimal native Win32 dialogs for a double-click-friendly setup wizard.
//! No new GUI toolkit dependency: message boxes and a couple of small
//! hand-built windows with built-in EDIT/BUTTON controls, using only
//! `windows-sys` FFI bindings already used elsewhere in this crate.

use std::ffi::c_void;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::COLOR_WINDOW;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, GWLP_USERDATA, GetMessageW, GetWindowLongPtrW, GetWindowTextW, IDC_ARROW,
    LoadCursorW, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MESSAGEBOX_RESULT, MSG, MessageBoxW,
    PostQuitMessage, RegisterClassExW, SW_SHOW, SendMessageW, SetWindowLongPtrW, ShowWindow,
    TranslateMessage, WM_CLOSE, WM_COMMAND, WM_DESTROY, WNDCLASSEXW, WS_BORDER, WS_CHILD,
    WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE,
};

// Not re-exported by windows-sys; value per winuser.h (SS_LEFT = 0x00000000L).
const SS_LEFT: u32 = 0x0000_0000;

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Shows an OK-only informational message box.
pub fn message_box_info(title: &str, text: &str) {
    show_message(title, text, MB_OK | MB_ICONINFORMATION);
}

/// Shows an OK-only error message box.
pub fn message_box_error(title: &str, text: &str) {
    show_message(title, text, MB_OK | MB_ICONERROR);
}

fn show_message(title: &str, text: &str, flags: u32) -> MESSAGEBOX_RESULT {
    let wide_text = to_wide(text);
    let wide_title = to_wide(title);
    unsafe { MessageBoxW(null_mut(), wide_text.as_ptr(), wide_title.as_ptr(), flags) }
}

const ID_EDIT: i32 = 1001;
const ID_OK: i32 = 1002;
const ID_CANCEL: i32 = 1003;

struct TextPromptState {
    edit_hwnd: HWND,
    result: Option<String>,
}

unsafe extern "system" fn text_prompt_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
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
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Shows a small window with a label, a text box, and OK/Cancel. Returns
/// `Some(text)` if OK was clicked, `None` if cancelled or closed.
pub fn prompt_text(title: &str, label: &str) -> Option<String> {
    unsafe {
        let class_name = to_wide("PS5winWakeTextPrompt");
        let instance = GetModuleHandleW(null_mut());

        let wnd_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(text_prompt_wndproc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as _,
            lpszClassName: class_name.as_ptr(),
            ..std::mem::zeroed()
        };
        // Re-registering an already-registered class name fails harmlessly;
        // CreateWindowExW below still works off the first registration.
        RegisterClassExW(&wnd_class);

        let wide_title = to_wide(title);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide_title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            windows_sys::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT,
            windows_sys::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT,
            440,
            170,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return None;
        }

        let wide_label = to_wide(label);
        CreateWindowExW(
            0,
            to_wide("STATIC").as_ptr(),
            wide_label.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            12,
            12,
            400,
            40,
            hwnd,
            null_mut(),
            instance,
            null_mut(),
        );
        let edit_hwnd = CreateWindowExW(
            0,
            to_wide("EDIT").as_ptr(),
            to_wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP,
            12,
            56,
            400,
            24,
            hwnd,
            ID_EDIT as *mut c_void,
            instance,
            null_mut(),
        );
        CreateWindowExW(
            0,
            to_wide("BUTTON").as_ptr(),
            to_wide("Save").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_DEFPUSHBUTTON as u32),
            246,
            96,
            80,
            28,
            hwnd,
            ID_OK as *mut c_void,
            instance,
            null_mut(),
        );
        CreateWindowExW(
            0,
            to_wide("BUTTON").as_ptr(),
            to_wide("Cancel").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            332,
            96,
            80,
            28,
            hwnd,
            ID_CANCEL as *mut c_void,
            instance,
            null_mut(),
        );

        let state = Box::new(TextPromptState {
            edit_hwnd,
            result: None,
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
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Shows a window with one checkbox per entry in `options`, plus OK/Cancel.
/// Returns `Some(states)` (one bool per option, in order) if OK was
/// clicked, `None` if cancelled or closed.
pub fn prompt_checkboxes(title: &str, options: &[&str]) -> Option<Vec<bool>> {
    unsafe {
        let class_name = to_wide("PS5winWakeCheckboxPrompt");
        let instance = GetModuleHandleW(null_mut());

        let wnd_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(checkbox_prompt_wndproc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as _,
            lpszClassName: class_name.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wnd_class);

        let height = 60 + (options.len() as i32) * 28 + 50;
        let wide_title = to_wide(title);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide_title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            windows_sys::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT,
            windows_sys::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT,
            420,
            height,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return None;
        }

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
                370,
                24,
                hwnd,
                (ID_CHECKBOX_BASE + index as i32) as *mut c_void,
                instance,
                null_mut(),
            );
            checkbox_hwnds.push(checkbox_hwnd);
        }

        let button_y = 16 + (options.len() as i32) * 28 + 14;
        CreateWindowExW(
            0,
            to_wide("BUTTON").as_ptr(),
            to_wide("Create").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_DEFPUSHBUTTON as u32),
            226,
            button_y,
            80,
            28,
            hwnd,
            ID_CHECK_OK as *mut c_void,
            instance,
            null_mut(),
        );
        CreateWindowExW(
            0,
            to_wide("BUTTON").as_ptr(),
            to_wide("Skip").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            312,
            button_y,
            80,
            28,
            hwnd,
            ID_CHECK_CANCEL as *mut c_void,
            instance,
            null_mut(),
        );

        let state = Box::new(CheckboxPromptState { confirmed: false });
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
}

unsafe extern "system" fn choice_prompt_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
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
    unsafe {
        let class_name = to_wide("PS5winWakeChoicePrompt");
        let instance = GetModuleHandleW(null_mut());

        let wnd_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(choice_prompt_wndproc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as _,
            lpszClassName: class_name.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wnd_class);

        let window_width = 480;
        // Generous per-line estimate plus padding, so word-wrapping a
        // slightly-too-long line never clips text instead of just adding
        // a little blank space below it.
        let line_count = message.lines().count().max(1) as i32;
        let label_height = line_count * 22 + 30;
        let window_height = label_height + 110;

        let wide_title = to_wide(title);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide_title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            windows_sys::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT,
            windows_sys::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT,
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

        let wide_message = to_wide(message);
        CreateWindowExW(
            0,
            to_wide("STATIC").as_ptr(),
            wide_message.as_ptr(),
            WS_CHILD | WS_VISIBLE | SS_LEFT,
            16,
            16,
            window_width - 50,
            label_height,
            hwnd,
            null_mut(),
            instance,
            null_mut(),
        );

        let button_width = 150i32;
        let spacing = 14i32;
        let count = labels.len() as i32;
        let total_width = count * button_width + (count - 1) * spacing;
        let start_x = ((window_width - 16) - total_width) / 2;
        let button_y = label_height + 26;
        for (index, label) in labels.iter().enumerate() {
            let x = start_x + (index as i32) * (button_width + spacing);
            let style = WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | if index == 0 {
                    BS_DEFPUSHBUTTON as u32
                } else {
                    0
                };
            CreateWindowExW(
                0,
                to_wide("BUTTON").as_ptr(),
                to_wide(label).as_ptr(),
                style,
                x,
                button_y,
                button_width,
                30,
                hwnd,
                (ID_CHOICE_BASE + index as i32) as *mut c_void,
                instance,
                null_mut(),
            );
        }

        let state = Box::new(ChoicePromptState { selected: None });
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
