#![cfg(target_os = "linux")]

use std::sync::Once;

static SET_ERROR_HANDLER_ONCE: Once = Once::new();

// Once c variadics land with https://github.com/rust-lang/rust/issues/44930
// the c roundtrip shouldn't be necessary anymore.
// defined in alsa_error_handler.c
unsafe extern "C" {
    fn alsa_error_handler(
        file: *const ::std::os::raw::c_char,
        line: ::std::os::raw::c_int,
        function: *const ::std::os::raw::c_char,
        err: ::std::os::raw::c_int,
        fmt: *const ::std::os::raw::c_char,
        ...
    );
}

/**
# Safety
Must be called with a valid char pointer to a zero terminated string in message
*/
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_handle_alsa_error(
    message: *const ::std::os::raw::c_char,
    err: std::ffi::c_int,
) {
    let message_str = unsafe { std::ffi::CStr::from_ptr(message).to_string_lossy() };
    if err > 0 {
        let err_ptr = unsafe { alsa_sys::snd_strerror(err) };
        let err_str = unsafe { std::ffi::CStr::from_ptr(err_ptr).to_string_lossy() };
        // TODO: Are these really warns or errors? Info for all RN, needs better filtering.
        log::info!(target: "alsa", "{message_str} {err_str}");
    } else {
        log::info!(target: "alsa", "{message_str}");
    }
}

// set_error_handler is idempotent
pub fn set_error_handler() {
    SET_ERROR_HANDLER_ONCE.call_once(|| unsafe {
        alsa_sys::snd_lib_error_set_handler(Some(alsa_error_handler));
    });
}
