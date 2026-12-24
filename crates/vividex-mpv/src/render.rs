//! OpenGL Render Context management for libmpv embedded in eframe Glow.

use crate::ffi::*;
use std::ffi::c_void;
use std::os::raw::c_char;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

// Type signature for dynamic lookup of eglGetProcAddress / glXGetProcAddress
#[cfg(unix)]
type GetProcAddressFn = unsafe extern "C" fn(*const c_char) -> *mut c_void;

/// Universal OpenGL function pointer resolver for Linux (EGL, GLX) and Windows (WGL).
#[cfg(unix)]
unsafe extern "C" fn get_proc_address_resolver(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    if name.is_null() {
        return ptr::null_mut();
    }

    // 1. Try eglGetProcAddress
    static EGL_RESOLVER: std::sync::OnceLock<Option<GetProcAddressFn>> = std::sync::OnceLock::new();
    let egl_fn = EGL_RESOLVER.get_or_init(|| {
        let handle = libc::dlopen(b"libEGL.so.1\0".as_ptr() as *const _, libc::RTLD_LAZY | libc::RTLD_LOCAL);
        if !handle.is_null() {
            let sym = libc::dlsym(handle, b"eglGetProcAddress\0".as_ptr() as *const _);
            if !sym.is_null() {
                return Some(std::mem::transmute(sym));
            }
        }
        None
    });
    if let Some(f) = egl_fn {
        let addr = f(name);
        if !addr.is_null() {
            return addr;
        }
    }

    // 2. Try glXGetProcAddressARB
    static GLX_RESOLVER: std::sync::OnceLock<Option<GetProcAddressFn>> = std::sync::OnceLock::new();
    let glx_fn = GLX_RESOLVER.get_or_init(|| {
        let handle = libc::dlopen(b"libGL.so.1\0".as_ptr() as *const _, libc::RTLD_LAZY | libc::RTLD_LOCAL);
        if !handle.is_null() {
            let sym = libc::dlsym(handle, b"glXGetProcAddressARB\0".as_ptr() as *const _);
            if !sym.is_null() {
                return Some(std::mem::transmute(sym));
            }
        }
        None
    });
    if let Some(f) = glx_fn {
        let addr = f(name);
        if !addr.is_null() {
            return addr;
        }
    }

    // 3. Fall back to standard dlsym lookup across loaded libraries
    let addr = libc::dlsym(libc::RTLD_DEFAULT, name);
    if !addr.is_null() {
        return addr;
    }

    ptr::null_mut()
}

/// Windows WGL OpenGL function pointer resolver (`opengl32.dll`).
#[cfg(target_os = "windows")]
unsafe extern "C" fn get_proc_address_resolver(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    if name.is_null() {
        return ptr::null_mut();
    }
    extern "system" {
        fn wglGetProcAddress(lpsz_proc: *const c_char) -> *mut c_void;
        fn GetModuleHandleA(lp_module_name: *const c_char) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *mut c_void;
    }
    let addr = wglGetProcAddress(name);
    // OpenGL 1.1 core symbols return NULL or sentinel values (1, 2, 3, -1) from wglGetProcAddress
    let val = addr as isize;
    if val != 0 && val != 1 && val != 2 && val != 3 && val != -1 {
        return addr;
    }
    let opengl = GetModuleHandleA(b"opengl32.dll\0".as_ptr() as *const c_char);
    if !opengl.is_null() {
        return GetProcAddress(opengl, name);
    }
    ptr::null_mut()
}

pub type RenderWakeCallback = Arc<dyn Fn() + Send + Sync>;

struct UpdateNotifier {
    needs_repaint: Arc<AtomicBool>,
    on_update: RenderWakeCallback,
}

/// Trampoline called by libmpv when a new video frame is ready to render.
unsafe extern "C" fn on_mpv_render_update(cb_ctx: *mut c_void) {
    if !cb_ctx.is_null() {
        let notifier = &*(cb_ctx as *const UpdateNotifier);
        notifier.needs_repaint.store(true, Ordering::Release);
        (notifier.on_update)();
    }
}

pub struct MpvRenderContext {
    render_ctx: *mut mpv_render_context,
    _notifier: Box<UpdateNotifier>,
}

unsafe impl Send for MpvRenderContext {}
unsafe impl Sync for MpvRenderContext {}

impl MpvRenderContext {
    /// Creates the mpv OpenGL render context.
    ///
    /// # Safety
    /// Must be invoked on the thread where the OpenGL context is current!
    pub unsafe fn new(
        mpv_handle: *mut mpv_handle,
        on_update: RenderWakeCallback,
        repaint_flag: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let mut gl_params = mpv_opengl_init_params {
            get_proc_address: Some(get_proc_address_resolver),
            get_proc_address_ctx: ptr::null_mut(),
        };

        let mut params = [
            mpv_render_param {
                type_: MPV_RENDER_PARAM_API_TYPE,
                data: MPV_RENDER_API_TYPE_OPENGL.as_ptr() as *mut c_void,
            },
            mpv_render_param {
                type_: MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                data: ptr::from_mut(&mut gl_params).cast::<c_void>(),
            },
            mpv_render_param {
                type_: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];

        let mut render_ctx: *mut mpv_render_context = ptr::null_mut();
        let res = mpv_render_context_create(&mut render_ctx, mpv_handle, params.as_mut_ptr());
        if res < 0 || render_ctx.is_null() {
            return Err(format!("mpv_render_context_create failed with code {}", res));
        }

        let notifier = Box::new(UpdateNotifier {
            needs_repaint: Arc::clone(&repaint_flag),
            on_update,
        });

        let ctx_ptr = ptr::from_ref::<UpdateNotifier>(&*notifier) as *mut c_void;
        mpv_render_context_set_update_callback(render_ctx, Some(on_mpv_render_update), ctx_ptr);

        Ok(Self {
            render_ctx,
            _notifier: notifier,
        })
    }

    /// Renders the video frame into the bound OpenGL framebuffer.
    /// If no new frame is decoded, the previous frame is automatically redrawn by mpv.
    ///
    /// # Safety
    /// Must be called with the OpenGL context current and appropriate viewport configured.
    pub unsafe fn render(&self, fbo: i32, width: i32, height: i32) {
        if self.render_ctx.is_null() {
            return;
        }

        // Keep internal state updated
        let _ = mpv_render_context_update(self.render_ctx);

        let mut gl_fbo = mpv_opengl_fbo {
            fbo,
            w: width,
            h: height,
            internal_format: 0,
        };

        let mut flip_y: i32 = 1;

        let mut params = [
            mpv_render_param {
                type_: MPV_RENDER_PARAM_OPENGL_FBO,
                data: ptr::from_mut(&mut gl_fbo).cast::<c_void>(),
            },
            mpv_render_param {
                type_: MPV_RENDER_PARAM_FLIP_Y,
                data: ptr::from_mut(&mut flip_y).cast::<c_void>(),
            },
            mpv_render_param {
                type_: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];

        mpv_render_context_render(self.render_ctx, params.as_mut_ptr());
    }

    /// Informs mpv that the rendered frame has been swapped to the display.
    pub unsafe fn report_swap(&self) {
        if !self.render_ctx.is_null() {
            mpv_render_context_report_swap(self.render_ctx);
        }
    }
}

impl Drop for MpvRenderContext {
    fn drop(&mut self) {
        if !self.render_ctx.is_null() {
            unsafe {
                mpv_render_context_set_update_callback(self.render_ctx, None, ptr::null_mut());
                mpv_render_context_free(self.render_ctx);
            }
            self.render_ctx = ptr::null_mut();
        }
    }
}
