use std::{
    ffi::{CStr, CString},
    sync::Mutex,
};

pub(crate) use inner::root::run_bloaty;

pub(crate) static DATA: Mutex<Option<(CString, CString)>> = Mutex::new(None);

/// # Safety
///
/// You must hold some form of lock for this to be safe to call.
pub(crate) unsafe fn set_callback() -> Result<(), i32> {
    // SAFETY: Caller has guaranteed that a lock is held
    let res = unsafe { inner::root::register_callback(Some(callback)) };
    if res == 0 { Ok(()) } else { Err(res) }
}
unsafe extern "C" fn callback(out: *const libc::c_char, err: *const libc::c_char) -> i32 {
    if out.is_null() || err.is_null() {
        return 2;
    }
    // SAFETY: `out` is non-null and points to allocated memory that is null-terminated, and does not need to be valid for long as we call `to_owned()`.
    let out = unsafe { CStr::from_ptr(out) }.to_owned();
    // let addr = unsafe { extract_string(err) };
    // SAFETY: `err` is non-null and points to allocated memory that is null-terminated, and does not need to be valid for long as we call `to_owned()`.
    let err = unsafe { CStr::from_ptr(err) }.to_owned();
    if let Ok(mut m) = DATA.lock() {
        *m = Some((out, err));
        0
    } else {
        1
    }
}

#[allow(non_upper_case_globals)]
#[allow(non_camel_case_types)]
#[allow(non_snake_case)]
#[allow(dead_code)]
mod inner {
    // Not used for clippy.
    // Used when testing with the feature "test-ffi".
    // Used for the real build.
    #[cfg(not(any(clippy, all(test, not(feature = "test-ffi")))))]
    include!(concat!(env!("OUT_DIR"), "/basic_bindings.rs"));

    // Used as a shim for clippy to prevent false positives.
    // Used as a shim when testing without the "test-ffi" feature to prevent failing tests.
    #[cfg(any(clippy, all(test, not(feature = "test-ffi"))))]
    pub(crate) mod root {
        pub(crate) mod std {
            pub(crate) struct string {}
        }

        #[allow(clippy::similar_names, unused_variables, clippy::unimplemented)]
        pub(crate) unsafe fn run_bloaty(
            argc: ::std::os::raw::c_int,
            argv: *mut *mut ::std::os::raw::c_char,
        ) -> ::std::os::raw::c_int {
            unimplemented!()
        }

        #[allow(unused_variables, clippy::unimplemented)]
        pub(crate) unsafe fn register_callback(callback: rust_callback) -> i32 {
            unimplemented!()
        }
        pub(crate) type rust_callback = ::std::option::Option<
            unsafe extern "C" fn(out: *const libc::c_char, err: *const libc::c_char) -> i32,
        >;
    }
}
