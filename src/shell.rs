//! The two questions only Explorer can answer, asked through raw COM.
use crate::win::{HWND, POINT};
use std::ffi::c_void;
use std::ptr::null_mut;

type Com = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct VARIANT {
    vt: u16,
    reserved: [u16; 3],
    data: [usize; 2],
}
const EMPTY: VARIANT = VARIANT { vt: 0, reserved: [0; 3], data: [0; 2] };

#[repr(C)]
struct GUID(u32, u16, u16, [u8; 8]);

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, model: u32) -> i32;
    fn CoCreateInstance(class: *const GUID, outer: Com, context: u32, iid: *const GUID, out: *mut Com) -> i32;
}
#[link(name = "oleaut32")]
extern "system" {
    fn SysFreeString(s: *mut u16);
    fn VariantClear(v: *mut VARIANT) -> i32;
}
#[link(name = "oleacc")]
extern "system" {
    fn AccessibleObjectFromPoint(p: POINT, object: *mut Com, child: *mut VARIANT) -> i32;
}

/// Function number `index` in a COM object's method table.
unsafe fn method(object: Com, index: usize) -> *const c_void {
    *(*(object as *const *const *const c_void)).add(index)
}

unsafe fn release(object: Com) {
    let f: unsafe extern "system" fn(Com) -> u32 = std::mem::transmute(method(object, 2));
    f(object);
}

pub unsafe fn init() {
    CoInitializeEx(null_mut(), 2);
}

/// True when the point is on the file list itself, not on a file or a column header.
pub unsafe fn on_background(p: POINT) -> bool {
    let (mut object, mut child) = (null_mut(), EMPTY);
    if AccessibleObjectFromPoint(p, &mut object, &mut child) < 0 || object.is_null() {
        return false;
    }
    let get_role: unsafe extern "system" fn(Com, VARIANT, *mut VARIANT) -> i32 =
        std::mem::transmute(method(object, 13));
    let mut role = EMPTY;
    let ok = get_role(object, child, &mut role) >= 0;
    let kind = role.data[0] as u32;
    let result = ok && role.vt == 3 && (kind == 0x21 || kind == 0x0A); // list or client area
    VariantClear(&mut role);
    VariantClear(&mut child);
    release(object);
    result
}

/// The folder shown by an Explorer window. None for places such as "This PC".
pub unsafe fn folder_of(window: HWND) -> Option<String> {
    let class = GUID(0x9BA05972, 0xF6A8, 0x11CF, [0xA4, 0x42, 0x00, 0xA0, 0xC9, 0x0A, 0x8F, 0x39]);
    let shell_windows = GUID(0x85CB6900, 0x4D95, 0x11CF, [0x96, 0x0C, 0x00, 0x80, 0xC7, 0xF4, 0xEE, 0x85]);
    let browser_id = GUID(0xD30C1661, 0xCDAF, 0x11D0, [0x8A, 0x3E, 0x00, 0xC0, 0x4F, 0xC9, 0xE2, 0x6E]);

    let mut list = null_mut();
    if CoCreateInstance(&class, null_mut(), 23, &shell_windows, &mut list) < 0 {
        return None;
    }
    let count_of: unsafe extern "system" fn(Com, *mut i32) -> i32 = std::mem::transmute(method(list, 7));
    let item: unsafe extern "system" fn(Com, VARIANT, *mut Com) -> i32 = std::mem::transmute(method(list, 8));
    let mut count = 0;
    count_of(list, &mut count);
    let mut found = None;
    for i in 0..count {
        let index = VARIANT { vt: 3, reserved: [0; 3], data: [i as usize, 0] };
        let mut dispatch = null_mut();
        if item(list, index, &mut dispatch) != 0 || dispatch.is_null() {
            continue;
        }
        let query: unsafe extern "system" fn(Com, *const GUID, *mut Com) -> i32 =
            std::mem::transmute(method(dispatch, 0));
        let mut browser = null_mut();
        if query(dispatch, &browser_id, &mut browser) >= 0 && !browser.is_null() {
            let hwnd: unsafe extern "system" fn(Com, *mut isize) -> i32 = std::mem::transmute(method(browser, 37));
            let mut handle = 0;
            hwnd(browser, &mut handle);
            if handle == window as isize {
                let url_of: unsafe extern "system" fn(Com, *mut *mut u16) -> i32 =
                    std::mem::transmute(method(browser, 30));
                let mut url = null_mut();
                url_of(browser, &mut url);
                if !url.is_null() {
                    let len = *(url as *const u32).sub(1) as usize / 2;
                    found = to_path(&String::from_utf16_lossy(std::slice::from_raw_parts(url, len)));
                    SysFreeString(url);
                }
            }
            release(browser);
        }
        release(dispatch);
        if found.is_some() {
            break;
        }
    }
    release(list);
    found
}

/// "file:///B:/My%20files" becomes "B:\My files".
fn to_path(url: &str) -> Option<String> {
    let rest = url.strip_prefix("file:")?;
    let rest = match rest.strip_prefix("///") {
        Some(local) => local.to_string(),
        None => rest.to_string(), // network share: //server/folder
    };
    let bytes = rest.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| rest.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(b) => (out.push(b), i += 3),
            None => (out.push(bytes[i]), i += 1),
        };
    }
    Some(String::from_utf8_lossy(&out).replace('/', "\\"))
}
