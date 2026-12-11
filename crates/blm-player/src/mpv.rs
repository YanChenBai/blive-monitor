//! 一个 libmpv 实例的安全封装
//!
//! 只在播放线程里使用, 所以只调用头文件标明可以在渲染线程调用的接口, 否则可能死锁

mod ffi;

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::{self, NonNull};
use std::sync::{Arc, MutexGuard};
use std::thread::Thread;

use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::core::Interface;

use self::ffi::{Api, RenderParam};
use crate::device::Device;
use crate::error::PlayerError;

/// 播放线程关心的 libmpv 事件
pub(crate) enum MpvEvent {
    /// 开始或恢复播放
    PlaybackStarted,

    /// 内容放完, 或者直播的连接断开
    Finished,

    /// 命令失败, 或者内容无法播放
    Failed(PlayerError),

    /// 是否因为等待数据而停住
    Buffering(bool),

    /// 视频的显示宽度
    Width(i64),

    /// 视频的显示高度
    Height(i64),

    /// 来不及显示而丢掉的画面总数
    OutputDrops(i64),

    /// 来不及解码而丢掉的画面总数
    DecoderDrops(i64),

    /// 正在使用的硬件解码方式
    HardwareDecoder(Option<String>),
}

/// 一个 libmpv 实例和它的 D3D11 渲染器
pub(crate) struct Mpv {
    /// libmpv 的函数表
    api: &'static Api,

    /// 播放器实例
    client: NonNull<c_void>,

    /// 渲染器, 创建成功之前为空
    renderer: Option<NonNull<c_void>>,
    // libmpv 的回调会读这个地址, 所以放在堆上, 销毁实例之后才释放
    /// 播放线程, 有事件或画面时唤醒它
    waker: Box<Thread>,

    /// 渲染使用的显卡设备
    device: Arc<Device>,
}

impl Mpv {
    /// 创建实例
    ///
    /// 有新事件或新画面时唤醒 `thread`
    pub(crate) fn new(
        device: Arc<Device>,
        thread: Thread,
        options: &[(&str, &str)],
    ) -> Result<Self, PlayerError> {
        let api = Api::get()?;
        // SAFETY: 没有参数和前置条件, 返回的实例由当前结构体独占
        let client =
            NonNull::new(unsafe { (api.mpv_create)() }).ok_or_else(|| PlayerError::Mpv {
                action: "创建播放器",
                message: "内存不足".to_owned(),
            })?;
        let mut mpv = Self {
            api,
            client,
            renderer: None,
            waker: Box::new(thread),
            device,
        };

        for (name, value) in options {
            mpv.set_option(name, value)?;
        }

        // SAFETY: 实例有效, 选项已经设置完, 只初始化一次
        let status = unsafe { (api.mpv_initialize)(client.as_ptr()) };
        mpv.check("初始化播放器", status)?;

        mpv.create_renderer()?;
        mpv.observe_properties()?;
        mpv.install_callbacks();

        Ok(mpv)
    }

    /// 异步执行命令, 执行失败时通过事件返回
    pub(crate) fn command(&self, arguments: &[&str]) -> Result<(), PlayerError> {
        let arguments = arguments
            .iter()
            .map(|text| CString::new(*text))
            .collect::<Result<Vec<_>, _>>()?;
        let pointers: Vec<_> = arguments
            .iter()
            .map(|text| text.as_ptr())
            .chain([ptr::null()])
            .collect();

        // SAFETY: 数组以空指针结尾, libmpv 在返回前复制所有参数
        let status =
            unsafe { (self.api.mpv_command_async)(self.client.as_ptr(), 0, pointers.as_ptr()) };

        self.check("执行播放命令", status)
    }

    /// 取出下一个事件, 没有时立即返回 `None`
    pub(crate) fn next_event(&self) -> Option<MpvEvent> {
        loop {
            // SAFETY: 只有播放线程读事件; 超时为 0 时允许在渲染线程调用
            let event = unsafe { (self.api.mpv_wait_event)(self.client.as_ptr(), 0.0) };
            // SAFETY: 返回值不会是空指针, 在下一次读取之前有效
            let event = unsafe { &*event };

            if event.id == ffi::EVENT_NONE {
                return None;
            }

            if let Some(event) = self.convert_event(event) {
                return Some(event);
            }
        }
    }

    /// 是否有新画面需要渲染
    ///
    /// 每次被唤醒后都要调用
    pub(crate) fn has_new_frame(&self) -> bool {
        self.renderer.is_some_and(|renderer| {
            // SAFETY: 渲染器有效, 且只在播放线程使用
            let flags = unsafe { (self.api.mpv_render_context_update)(renderer.as_ptr()) };

            flags & ffi::UPDATE_FRAME != 0
        })
    }

    /// 在已持有共用设备锁的前提下把当前画面画到 `texture`, 避免与后续栅栏信号之间被其他路插队
    pub(crate) fn render_locked(
        &self,
        texture: &ID3D11Texture2D,
        _guard: &MutexGuard<'_, ()>,
    ) -> Result<(), PlayerError> {
        // `mpv_d3d11_fbo` 只有一个指针字段, 所以直接传这个指针的地址
        let target = texture.as_raw();

        self.render_with_locked(param(ffi::RENDER_D3D11_TARGET, &target))
    }

    /// 丢掉当前画面但保持播放进度, 没有空闲纹理时使用
    pub(crate) fn skip_frame(&self) -> Result<(), PlayerError> {
        let skip: c_int = 1;
        let _guard = self.device.lock();

        self.render_with_locked(param(ffi::RENDER_SKIP, &skip))
    }

    /// 在调用方持有共用设备锁时执行一次渲染, `target` 决定画到哪里或跳过
    fn render_with_locked(&self, target: RenderParam) -> Result<(), PlayerError> {
        let Some(renderer) = self.renderer else {
            return Ok(());
        };

        // 默认会在渲染时等到该显示的时间, 那样会一直占着共用的设备
        let should_block: c_int = 0;
        let mut params = [
            target,
            param(ffi::RENDER_BLOCK_FOR_TIME, &should_block),
            end_of_params(),
        ];

        // SAFETY: 渲染器有效且只在播放线程使用, 调用方已持有共用设备锁, 参数以 0 结尾并在调用期间有效
        let status =
            unsafe { (self.api.mpv_render_context_render)(renderer.as_ptr(), params.as_mut_ptr()) };

        self.check("渲染画面", status)
    }

    /// 设置初始化之前的选项
    fn set_option(&self, name: &str, value: &str) -> Result<(), PlayerError> {
        let name = CString::new(name)?;
        let value = CString::new(value)?;

        // SAFETY: 两个参数都是有效的 C 字符串, libmpv 在返回前复制
        let status = unsafe {
            (self.api.mpv_set_option_string)(self.client.as_ptr(), name.as_ptr(), value.as_ptr())
        };

        self.check("设置播放器选项", status)
    }

    /// 创建使用 D3D11 的渲染器
    fn create_renderer(&mut self) -> Result<(), PlayerError> {
        // `mpv_d3d11_init_params` 只有一个指针字段, 所以直接传这个指针的地址
        let device = self.device.raw().as_raw();
        let mut params = [
            RenderParam {
                kind: ffi::RENDER_API_TYPE,
                data: c"d3d11".as_ptr().cast_mut().cast(),
            },
            param(ffi::RENDER_D3D11_INIT, &device),
            end_of_params(),
        ];
        let mut renderer = ptr::null_mut();

        let guard = self.device.lock();
        // SAFETY: 实例已初始化, 参数以 0 结尾并在调用期间有效; libmpv 自己持有设备的引用
        let status = unsafe {
            (self.api.mpv_render_context_create)(
                &raw mut renderer,
                self.client.as_ptr(),
                params.as_mut_ptr(),
            )
        };
        drop(guard);
        self.check("创建渲染器", status)?;
        self.renderer = NonNull::new(renderer);

        Ok(())
    }

    /// 监听需要的属性, 变化时产生事件
    fn observe_properties(&self) -> Result<(), PlayerError> {
        let properties = [
            (c"paused-for-cache", ffi::FORMAT_FLAG),
            (c"dwidth", ffi::FORMAT_INT64),
            (c"dheight", ffi::FORMAT_INT64),
            (c"frame-drop-count", ffi::FORMAT_INT64),
            (c"decoder-frame-drop-count", ffi::FORMAT_INT64),
            (c"hwdec-current", ffi::FORMAT_STRING),
        ];

        for (name, format) in properties {
            // SAFETY: 实例有效, 名字是静态 C 字符串
            let status = unsafe {
                (self.api.mpv_observe_property)(self.client.as_ptr(), 0, name.as_ptr(), format)
            };
            self.check("监听播放状态", status)?;
        }

        Ok(())
    }

    /// 让 libmpv 有新事件或画面时唤醒播放线程
    fn install_callbacks(&self) {
        let context = ptr::from_ref::<Thread>(&self.waker).cast_mut().cast();

        // SAFETY: `context` 指向堆上的 `Thread`, 销毁实例之后才释放
        unsafe {
            (self.api.mpv_set_wakeup_callback)(self.client.as_ptr(), Some(wake_thread), context);
        }

        if let Some(renderer) = self.renderer {
            // SAFETY: 同上, 释放渲染器之后不再有回调
            unsafe {
                (self.api.mpv_render_context_set_update_callback)(
                    renderer.as_ptr(),
                    Some(wake_thread),
                    context,
                );
            }
        }
    }

    /// 转换成播放线程关心的事件, 其余返回 `None`
    fn convert_event(&self, event: &ffi::Event) -> Option<MpvEvent> {
        match event.id {
            ffi::EVENT_PLAYBACK_RESTART => Some(MpvEvent::PlaybackStarted),
            ffi::EVENT_SHUTDOWN => Some(MpvEvent::Finished),
            ffi::EVENT_COMMAND_REPLY => self
                .check("执行播放命令", event.error)
                .err()
                .map(MpvEvent::Failed),
            ffi::EVENT_END_FILE => {
                // SAFETY: 这个事件的 data 指向 `mpv_event_end_file`, 开头是两个 int
                let end = unsafe { &*event.data.cast::<ffi::EndFile>() };

                self.convert_end(end)
            }
            ffi::EVENT_PROPERTY_CHANGE => {
                // SAFETY: 这个事件的 data 指向 `mpv_event_property`
                let property = unsafe { &*event.data.cast::<ffi::Property>() };

                convert_property(property)
            }
            _ => None,
        }
    }

    /// 转换播放结束的原因
    fn convert_end(&self, end: &ffi::EndFile) -> Option<MpvEvent> {
        match end.reason {
            ffi::END_FILE_EOF => Some(MpvEvent::Finished),
            ffi::END_FILE_ERROR => self.check("播放", end.error).err().map(MpvEvent::Failed),
            // 换地址或主动停止时也会收到, 调用方已经知道
            _ => None,
        }
    }

    /// 把 libmpv 的错误码转成错误, `action` 说明正在做什么
    fn check(&self, action: &'static str, status: c_int) -> Result<(), PlayerError> {
        if status >= 0 {
            return Ok(());
        }

        // SAFETY: 任何错误码都会得到静态字符串
        let message = unsafe { (self.api.mpv_error_string)(status) };
        // SAFETY: 同上, 字符串以空字符结尾
        let message = unsafe { CStr::from_ptr(message) }
            .to_string_lossy()
            .into_owned();

        Err(PlayerError::Mpv { action, message })
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        // 渲染器必须先于实例释放, 否则 libmpv 会直接终止进程
        if let Some(renderer) = self.renderer.take() {
            let _guard = self.device.lock();
            // SAFETY: 渲染器有效, 之后不再使用
            unsafe { (self.api.mpv_render_context_free)(renderer.as_ptr()) };
        }

        // SAFETY: 实例有效, 之后不再使用; 返回后不会再有回调访问 `waker`
        unsafe { (self.api.mpv_terminate_destroy)(self.client.as_ptr()) };
    }
}

/// 创建渲染参数, 只在 `data` 有效期间可用
fn param<T>(kind: c_int, data: &T) -> RenderParam {
    RenderParam {
        kind,
        data: ptr::from_ref(data).cast_mut().cast(),
    }
}

/// 参数列表的结尾
fn end_of_params() -> RenderParam {
    RenderParam {
        kind: 0,
        data: ptr::null_mut(),
    }
}

/// libmpv 的回调, 只唤醒线程
///
/// # Safety
///
/// `context` 必须指向有效的 [`Thread`]
unsafe extern "C" fn wake_thread(context: *mut c_void) {
    // SAFETY: 注册时传入的是 `Mpv::waker` 的地址, 实例销毁前一直有效
    let thread = unsafe { &*context.cast::<Thread>() };

    thread.unpark();
}

/// 转换监听的属性
fn convert_property(property: &ffi::Property) -> Option<MpvEvent> {
    // SAFETY: 属性名是有效的 C 字符串, 在下一次读取事件之前有效
    let name = unsafe { CStr::from_ptr(property.name) };

    match name.to_bytes() {
        b"paused-for-cache" => read_flag(property).map(MpvEvent::Buffering),
        b"dwidth" => read_integer(property).map(MpvEvent::Width),
        b"dheight" => read_integer(property).map(MpvEvent::Height),
        b"frame-drop-count" => read_integer(property).map(MpvEvent::OutputDrops),
        b"decoder-frame-drop-count" => read_integer(property).map(MpvEvent::DecoderDrops),
        b"hwdec-current" => Some(MpvEvent::HardwareDecoder(read_text(property))),
        _ => None,
    }
}

/// 读取布尔值, 类型不符时返回 `None`
fn read_flag(property: &ffi::Property) -> Option<bool> {
    if property.format != ffi::FORMAT_FLAG {
        return None;
    }

    // SAFETY: 格式是 FLAG 时 data 指向一个 int
    Some(unsafe { *property.data.cast::<c_int>() } != 0)
}

/// 读取整数, 类型不符时返回 `None`
fn read_integer(property: &ffi::Property) -> Option<i64> {
    if property.format != ffi::FORMAT_INT64 {
        return None;
    }

    // SAFETY: 格式是 INT64 时 data 指向一个 i64
    Some(unsafe { *property.data.cast::<i64>() })
}

/// 读取并复制字符串, 类型不符时返回 `None`
fn read_text(property: &ffi::Property) -> Option<String> {
    if property.format != ffi::FORMAT_STRING {
        return None;
    }

    // SAFETY: 格式是 STRING 时 data 指向一个字符串指针
    let text = unsafe { *property.data.cast::<*const c_char>() };
    // SAFETY: 字符串以空字符结尾, 在下一次读取事件之前有效
    let text = unsafe { CStr::from_ptr(text) };

    Some(text.to_string_lossy().into_owned())
}
