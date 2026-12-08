//! libmpv 的 C 接口，只声明用到的部分。对应 `client.h`、`render.h` 和 `render_d3d11.h`。

use std::ffi::{c_char, c_double, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use libloading::Library;

use crate::error::PlayerError;

pub(super) const RENDER_API_TYPE: c_int = 1;
pub(super) const RENDER_BLOCK_FOR_TIME: c_int = 12;
pub(super) const RENDER_SKIP: c_int = 13;
pub(super) const RENDER_D3D11_INIT: c_int = 21;
pub(super) const RENDER_D3D11_TARGET: c_int = 22;
pub(super) const UPDATE_FRAME: u64 = 1;

pub(super) const FORMAT_STRING: c_int = 1;
pub(super) const FORMAT_FLAG: c_int = 3;
pub(super) const FORMAT_INT64: c_int = 4;

pub(super) const EVENT_NONE: c_int = 0;
pub(super) const EVENT_SHUTDOWN: c_int = 1;
pub(super) const EVENT_COMMAND_REPLY: c_int = 5;
pub(super) const EVENT_END_FILE: c_int = 7;
pub(super) const EVENT_PLAYBACK_RESTART: c_int = 21;
pub(super) const EVENT_PROPERTY_CHANGE: c_int = 22;

pub(super) const END_FILE_EOF: c_int = 0;
pub(super) const END_FILE_ERROR: c_int = 4;

const LIBRARY_NAME: &str = "libmpv-2.dll";

pub(super) type Callback = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
pub(super) struct RenderParam {
    pub(super) kind: c_int,
    pub(super) data: *mut c_void,
}

#[repr(C)]
pub(super) struct Event {
    pub(super) id: c_int,
    pub(super) error: c_int,
    pub(super) reply_userdata: u64,
    pub(super) data: *mut c_void,
}

#[repr(C)]
pub(super) struct EndFile {
    pub(super) reason: c_int,
    pub(super) error: c_int,
}

#[repr(C)]
pub(super) struct Property {
    pub(super) name: *const c_char,
    pub(super) format: c_int,
    pub(super) data: *mut c_void,
}

macro_rules! declare_api {
    ($($name:ident: $signature:ty),+ $(,)?) => {
        /// 已加载的 libmpv 函数表。
        pub(super) struct Api {
            $(pub(super) $name: $signature,)+
            // 函数指针只在库加载期间有效
            _library: Library,
        }

        impl Api {
            fn from_library(library: Library) -> Result<Self, libloading::Error> {
                $(
                    let symbol = concat!(stringify!($name), "\0").as_bytes();
                    // SAFETY: 签名与 libmpv 头文件一致，库和函数指针保存在同一个结构体里。
                    let $name = *unsafe { library.get::<$signature>(symbol) }?;
                )+

                Ok(Self { $($name,)+ _library: library })
            }
        }
    };
}

declare_api! {
    mpv_create: unsafe extern "C" fn() -> *mut c_void,
    mpv_initialize: unsafe extern "C" fn(*mut c_void) -> c_int,
    mpv_terminate_destroy: unsafe extern "C" fn(*mut c_void),
    mpv_error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    mpv_set_option_string: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int,
    mpv_command_async: unsafe extern "C" fn(*mut c_void, u64, *const *const c_char) -> c_int,
    mpv_observe_property: unsafe extern "C" fn(*mut c_void, u64, *const c_char, c_int) -> c_int,
    mpv_wait_event: unsafe extern "C" fn(*mut c_void, c_double) -> *const Event,
    mpv_set_wakeup_callback: unsafe extern "C" fn(*mut c_void, Option<Callback>, *mut c_void),
    mpv_render_context_create: unsafe extern "C" fn(*mut *mut c_void, *mut c_void, *mut RenderParam) -> c_int,
    mpv_render_context_set_update_callback: unsafe extern "C" fn(*mut c_void, Option<Callback>, *mut c_void),
    mpv_render_context_update: unsafe extern "C" fn(*mut c_void) -> u64,
    mpv_render_context_render: unsafe extern "C" fn(*mut c_void, *mut RenderParam) -> c_int,
    mpv_render_context_free: unsafe extern "C" fn(*mut c_void),
}

impl Api {
    /// 取得函数表，第一次调用时加载 libmpv，之后一直保留到进程结束。
    pub(super) fn get() -> Result<&'static Self, PlayerError> {
        static API: OnceLock<Api> = OnceLock::new();

        if let Some(api) = API.get() {
            return Ok(api);
        }

        let path = library_path();
        // SAFETY: 只从程序目录或仓库的 vendor 目录加载随程序分发的 libmpv。
        let library = unsafe { Library::new(&path) };
        let api = library
            .and_then(Self::from_library)
            .map_err(|source| PlayerError::Library { path, source })?;

        Ok(API.get_or_init(|| api))
    }
}

fn library_path() -> PathBuf {
    let beside_program = std::env::current_exe().map_or_else(
        |_| PathBuf::from(LIBRARY_NAME),
        |program| program.with_file_name(LIBRARY_NAME),
    );

    // 开发时编译输出可能不在仓库里，所以再看一次 vendor 目录；发布版只认程序目录
    if cfg!(debug_assertions) && !beside_program.exists() {
        return Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../vendor/mpv")
            .join(LIBRARY_NAME);
    }

    beside_program
}
