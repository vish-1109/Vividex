//! OpenGL Render Context management for libmpv embedded in eframe Glow.

use crate::mpv::ffi::*;
use std::ffi::c_void;
use std::os::raw::c_char;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

// Type signature for dynamic lookup of eglGetProcAddress / glXGetProcAddress
type GetProcAddressFn = unsafe extern "C" fn(*const c_char) -> *mut c_void;

/// Universal OpenGL function pointer resolver for Linux (EGL, GLX) and Windows (WGL).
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

struct UpdateNotifier {
    needs_repaint: Arc<AtomicBool>,
    egui_ctx: eframe::egui::Context,
}

/// Trampoline called by libmpv when a new video frame is ready to render.
unsafe extern "C" fn on_mpv_render_update(cb_ctx: *mut c_void) {
    if !cb_ctx.is_null() {
        let notifier = &*(cb_ctx as *const UpdateNotifier);
        notifier.needs_repaint.store(true, Ordering::Release);
        notifier.egui_ctx.request_repaint();
    }
}

pub struct MpvRenderContext {
    render_ctx: *mut mpv_render_context,
    needs_repaint: Arc<AtomicBool>,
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
        egui_ctx: eframe::egui::Context,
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
                data: &mut gl_params as *mut _ as *mut c_void,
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

        let needs_repaint = Arc::new(AtomicBool::new(false));
        let notifier = Box::new(UpdateNotifier {
            needs_repaint: Arc::clone(&needs_repaint),
            egui_ctx,
        });

        let ctx_ptr = &*notifier as *const UpdateNotifier as *mut c_void;
        mpv_render_context_set_update_callback(render_ctx, Some(on_mpv_render_update), ctx_ptr);

        Ok(Self {
            render_ctx,
            needs_repaint,
            _notifier: notifier,
        })
    }

    /// Check if mpv has signaled that a new video frame is available.
    pub fn check_and_clear_repaint(&self) -> bool {
        self.needs_repaint.swap(false, Ordering::AcqRel)
    }

    /// Renders the video frame into the bound OpenGL framebuffer.
    /// Returns true if a new frame was actually presented and should be swapped.
    ///
    /// # Safety
    /// Must be called with the OpenGL context current and appropriate viewport configured.
    pub unsafe fn render(&self, fbo: i32, width: i32, height: i32) -> bool {
        if self.render_ctx.is_null() {
            return false;
        }

        // Check if mpv has a new frame ready
        let flags = mpv_render_context_update(self.render_ctx);
        if (flags & MPV_RENDER_UPDATE_FRAME) == 0 {
            return false;
        }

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
                data: &mut gl_fbo as *mut _ as *mut c_void,
            },
            mpv_render_param {
                type_: MPV_RENDER_PARAM_FLIP_Y,
                data: &mut flip_y as *mut _ as *mut c_void,
            },
            mpv_render_param {
                type_: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];

        mpv_render_context_render(self.render_ctx, params.as_mut_ptr());
        true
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
