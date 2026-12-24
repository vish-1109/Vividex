//! Desktop idle and system sleep inhibition during active media playback.
//!
//! Uses runtime-loaded `libdbus-1.so.3` (zero extra crate dependencies) to:
//! 1. Call `org.freedesktop.ScreenSaver.Inhibit` on the session bus (blocks DPMS/idle lock on Niri, KDE, XFCE).
//! 2. Call `org.freedesktop.login1.Manager.Inhibit("idle:sleep", ..., "block")` on the system bus (blocks systemd suspend).

#![allow(unsafe_code)]

#[cfg(unix)]
mod unix_dbus {
    use std::ffi::{c_void, CString};
    use std::os::raw::c_char;
    use std::sync::OnceLock;

    const DBUS_BUS_SESSION: i32 = 0;
    const DBUS_BUS_SYSTEM: i32 = 1;
    const DBUS_TYPE_UINT32: i32 = b'u' as i32;
    const DBUS_TYPE_STRING: i32 = b's' as i32;
    const DBUS_TYPE_UNIX_FD: i32 = b'h' as i32;
    const DBUS_TYPE_INVALID: i32 = 0;

    #[repr(C)]
    struct DBusError {
        _opaque: [u64; 4],
    }

    impl Default for DBusError {
        fn default() -> Self {
            Self { _opaque: [0; 4] }
        }
    }

    #[repr(C)]
    struct DBusMessageIter {
        _opaque: [usize; 16],
    }

    impl Default for DBusMessageIter {
        fn default() -> Self {
            Self { _opaque: [0; 16] }
        }
    }

    struct LibDbus {
        _handle: *mut c_void,
        bus_get: unsafe extern "C" fn(i32, *mut DBusError) -> *mut c_void,
        error_init: unsafe extern "C" fn(*mut DBusError),
        error_free: unsafe extern "C" fn(*mut DBusError),
        new_method_call: unsafe extern "C" fn(*const c_char, *const c_char, *const c_char, *const c_char) -> *mut c_void,
        iter_init_append: unsafe extern "C" fn(*mut c_void, *mut DBusMessageIter),
        iter_append_basic: unsafe extern "C" fn(*mut DBusMessageIter, i32, *const c_void) -> i32,
        send_with_reply_and_block: unsafe extern "C" fn(*mut c_void, *mut c_void, i32, *mut DBusError) -> *mut c_void,
        iter_init: unsafe extern "C" fn(*mut c_void, *mut DBusMessageIter) -> i32,
        iter_get_arg_type: unsafe extern "C" fn(*mut DBusMessageIter) -> i32,
        iter_get_basic: unsafe extern "C" fn(*mut DBusMessageIter, *mut c_void),
        message_unref: unsafe extern "C" fn(*mut c_void),
    }

    unsafe impl Send for LibDbus {}
    unsafe impl Sync for LibDbus {}

    fn load_sym<T>(handle: *mut c_void, name: &[u8]) -> Option<T> {
        let ptr = unsafe { libc::dlsym(handle, name.as_ptr() as *const c_char) };
        if ptr.is_null() {
            None
        } else {
            Some(unsafe { std::mem::transmute_copy(&ptr) })
        }
    }

    fn dbus() -> Option<&'static LibDbus> {
        static LIB: OnceLock<Option<LibDbus>> = OnceLock::new();
        LIB.get_or_init(|| unsafe {
            let handle = libc::dlopen(
                b"libdbus-1.so.3\0".as_ptr() as *const c_char,
                libc::RTLD_LAZY | libc::RTLD_LOCAL,
            );
            if handle.is_null() {
                return None;
            }
            Some(LibDbus {
                _handle: handle,
                bus_get: load_sym(handle, b"dbus_bus_get\0")?,
                error_init: load_sym(handle, b"dbus_error_init\0")?,
                error_free: load_sym(handle, b"dbus_error_free\0")?,
                new_method_call: load_sym(handle, b"dbus_message_new_method_call\0")?,
                iter_init_append: load_sym(handle, b"dbus_message_iter_init_append\0")?,
                iter_append_basic: load_sym(handle, b"dbus_message_iter_append_basic\0")?,
                send_with_reply_and_block: load_sym(handle, b"dbus_connection_send_with_reply_and_block\0")?,
                iter_init: load_sym(handle, b"dbus_message_iter_init\0")?,
                iter_get_arg_type: load_sym(handle, b"dbus_message_iter_get_arg_type\0")?,
                iter_get_basic: load_sym(handle, b"dbus_message_iter_get_basic\0")?,
                message_unref: load_sym(handle, b"dbus_message_unref\0")?,
            })
        })
        .as_ref()
    }

    unsafe fn call_dbus<F>(
        api: &LibDbus,
        bus_type: i32,
        dest: &str,
        path: &str,
        iface: &str,
        method: &str,
        args: &[(&str, i32)],
        cookie_arg: Option<u32>,
        read_reply: F,
    ) -> bool
    where
        F: FnOnce(&LibDbus, *mut DBusMessageIter) -> bool,
    {
        let mut err = DBusError::default();
        (api.error_init)(&mut err);
        let conn = (api.bus_get)(bus_type, &mut err);
        if conn.is_null() {
            (api.error_free)(&mut err);
            return false;
        }

        let (Ok(c_dest), Ok(c_path), Ok(c_iface), Ok(c_method)) = (
            CString::new(dest),
            CString::new(path),
            CString::new(iface),
            CString::new(method),
        ) else {
            return false;
        };

        let msg = (api.new_method_call)(
            c_dest.as_ptr(),
            c_path.as_ptr(),
            c_iface.as_ptr(),
            c_method.as_ptr(),
        );
        if msg.is_null() {
            return false;
        }

        let mut iter = DBusMessageIter::default();
        (api.iter_init_append)(msg, &mut iter);

        let c_strings: Vec<CString> = args
            .iter()
            .filter_map(|(s, _)| CString::new(*s).ok())
            .collect();
        if c_strings.len() != args.len() {
            (api.message_unref)(msg);
            return false;
        }
        for (c_s, (_, ty)) in c_strings.iter().zip(args.iter()) {
            let ptr = c_s.as_ptr();
            (api.iter_append_basic)(&mut iter, *ty, std::ptr::from_ref(&ptr).cast::<c_void>());
        }
        if let Some(cookie) = cookie_arg {
            (api.iter_append_basic)(&mut iter, DBUS_TYPE_UINT32, std::ptr::from_ref(&cookie).cast::<c_void>());
        }

        let reply = (api.send_with_reply_and_block)(conn, msg, 250, &mut err);
        (api.message_unref)(msg);
        (api.error_free)(&mut err);
        if reply.is_null() {
            return false;
        }

        let mut reply_iter = DBusMessageIter::default();
        let ok = if (api.iter_init)(reply, &mut reply_iter) != 0 {
            read_reply(api, &mut reply_iter)
        } else {
            false
        };
        (api.message_unref)(reply);
        ok
    }

    pub struct Inner {
        pub screensaver_cookie: Option<(String, u32)>,
        pub logind_fd: Option<i32>,
    }

    impl Inner {
        pub fn new() -> Self {
            Self {
                screensaver_cookie: None,
                logind_fd: None,
            }
        }

        pub fn acquire(&mut self) {
            let Some(api) = dbus() else { return };

            if self.screensaver_cookie.is_none() {
                for path in ["/org/freedesktop/ScreenSaver", "/ScreenSaver"] {
                    let mut cookie: u32 = 0;
                    let ok = unsafe {
                        call_dbus(
                            api,
                            DBUS_BUS_SESSION,
                            "org.freedesktop.ScreenSaver",
                            path,
                            "org.freedesktop.ScreenSaver",
                            "Inhibit",
                            &[("Vividex", DBUS_TYPE_STRING), ("Playing media", DBUS_TYPE_STRING)],
                            None,
                            |a, it| {
                                if (a.iter_get_arg_type)(it) == DBUS_TYPE_UINT32 {
                                    (a.iter_get_basic)(it, std::ptr::from_mut(&mut cookie).cast::<c_void>());
                                    true
                                } else {
                                    false
                                }
                            },
                        )
                    };
                    if ok {
                        self.screensaver_cookie = Some((path.to_string(), cookie));
                        break;
                    }
                }
            }

            if self.logind_fd.is_none() {
                let mut fd: i32 = -1;
                let ok = unsafe {
                    call_dbus(
                        api,
                        DBUS_BUS_SYSTEM,
                        "org.freedesktop.login1",
                        "/org/freedesktop/login1",
                        "org.freedesktop.login1.Manager",
                        "Inhibit",
                        &[
                            ("idle:sleep", DBUS_TYPE_STRING),
                            ("Vividex", DBUS_TYPE_STRING),
                            ("Playing media", DBUS_TYPE_STRING),
                            ("block", DBUS_TYPE_STRING),
                        ],
                        None,
                        |a, it| {
                            if (a.iter_get_arg_type)(it) == DBUS_TYPE_UNIX_FD {
                                (a.iter_get_basic)(it, std::ptr::from_mut(&mut fd).cast::<c_void>());
                                fd >= 0
                            } else {
                                false
                            }
                        },
                    )
                };
                if ok && fd >= 0 {
                    self.logind_fd = Some(fd);
                }
            }
        }

        pub fn release(&mut self) {
            if let Some((path, cookie)) = self.screensaver_cookie.take() {
                if let Some(api) = dbus() {
                    unsafe {
                        let _ = call_dbus(
                            api,
                            DBUS_BUS_SESSION,
                            "org.freedesktop.ScreenSaver",
                            &path,
                            "org.freedesktop.ScreenSaver",
                            "UnInhibit",
                            &[],
                            Some(cookie),
                            |_, it| (api.iter_get_arg_type)(it) == DBUS_TYPE_INVALID,
                        );
                    }
                }
            }

            if let Some(fd) = self.logind_fd.take() {
                unsafe { libc::close(fd) };
            }
        }
    }
}

pub struct SleepInhibitor {
    active: bool,
    #[cfg(unix)]
    inner: unix_dbus::Inner,
}

impl SleepInhibitor {
    pub fn new() -> Self {
        Self {
            active: false,
            #[cfg(unix)]
            inner: unix_dbus::Inner::new(),
        }
    }

    pub fn set_active(&mut self, active: bool) {
        if self.active == active {
            return;
        }
        self.active = active;
        #[cfg(unix)]
        {
            if active {
                self.inner.acquire();
            } else {
                self.inner.release();
            }
        }
    }
}

impl Default for SleepInhibitor {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for SleepInhibitor {
    fn drop(&mut self) {
        self.set_active(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inhibitor_toggle_does_not_panic() {
        let mut inh = SleepInhibitor::new();
        inh.set_active(true);
        #[cfg(unix)]
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some()
            && std::path::Path::new("/run/dbus/system_bus_socket").exists()
        {
            assert!(
                inh.inner.screensaver_cookie.is_some() || inh.inner.logind_fd.is_some(),
                "expected at least one live D-Bus inhibitor to succeed"
            );
        }
        inh.set_active(true);
        inh.set_active(false);
        #[cfg(unix)]
        {
            assert!(inh.inner.screensaver_cookie.is_none());
            assert!(inh.inner.logind_fd.is_none());
        }
        inh.set_active(false);
    }
}
