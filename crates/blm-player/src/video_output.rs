//! 把 mpv 的画面通过共享纹理交给 Rune, 像素不经过 CPU
//!
//! 几张纹理轮流使用; Rune 读完一张后推进 `released`, 在那之前不能再写它

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use rune::NativeSurface;
use rune::native_surface::windows::{SharedTexture, adapter_luid};
use windows::Win32::Foundation::{CloseHandle, GENERIC_ALL, HANDLE, LUID, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_FENCE_FLAG, D3D11_FENCE_FLAG_NONE,
    D3D11_FENCE_FLAG_SHARED, D3D11_RESOURCE_MISC_SHARED, D3D11_RESOURCE_MISC_SHARED_NTHANDLE,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Fence, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIResource1;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{HSTRING, Interface, PCWSTR};

use crate::device::Device;
use crate::error::{PlayerError, graphics_error};
use crate::mpv::Mpv;

/// 一张在显示, 一张等待显示, 一张正在写
const TEXTURE_COUNT: usize = 3;

/// 等待显卡画完一帧的时限, 单位是毫秒
const RENDER_TIMEOUT_MS: u32 = 500;

/// 等待 Rune 选定显卡的时限
const ADAPTER_TIMEOUT: Duration = Duration::from_secs(5);

/// 检查 Rune 是否已经选定显卡的间隔
const ADAPTER_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// 共享名在整个系统里有效, 用序号保证同一进程内不重复
static NEXT_NAME: AtomicU64 = AtomicU64::new(0);

/// 一个播放器的画面输出
pub(crate) struct VideoOutput {
    /// 画面的像素大小
    size: (u32, u32),

    /// 轮流使用的纹理
    textures: Vec<OutputTexture>,

    /// 最近一帧的编号, 从 1 开始
    frame: u64,

    /// 显卡画完一帧后推进
    rendered: ID3D11Fence,

    /// `rendered` 到达指定编号时触发
    rendered_event: OwnedHandle,

    /// Rune 读完一帧后推进
    released: ID3D11Fence,

    /// `released` 的共享名
    released_name: String,

    /// 保持 `released` 的共享名有效
    _released_handle: OwnedHandle,

    /// 创建纹理使用的设备
    device: Arc<Device>,
}

impl VideoOutput {
    /// 在 Rune 正在使用的显卡上创建输出, `size` 是画面的像素大小
    ///
    /// 会等待窗口就绪
    pub(crate) fn new(size: (u32, u32)) -> Result<Self, PlayerError> {
        let device = Device::shared(wait_for_adapter()?)?;

        let rendered = create_fence(&device, D3D11_FENCE_FLAG_NONE)?;
        // SAFETY: 不使用安全属性和名字, 返回的句柄由 OwnedHandle 关闭
        let rendered_event = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }
            .map(OwnedHandle)
            .map_err(graphics_error("创建渲染完成事件"))?;

        let released = create_fence(&device, D3D11_FENCE_FLAG_SHARED)?;
        let released_name = unique_name();
        // SAFETY: 栅栏创建时允许共享, 返回的句柄由 OwnedHandle 关闭
        let released_handle = unsafe {
            released.CreateSharedHandle(None, GENERIC_ALL.0, &HSTRING::from(&released_name))
        }
        .map(OwnedHandle)
        .map_err(graphics_error("共享栅栏"))?;

        let textures = create_textures(&device, size)?;

        Ok(Self {
            size,
            textures,
            frame: 0,
            rendered,
            rendered_event,
            released,
            released_name,
            _released_handle: released_handle,
            device,
        })
    }

    /// 画面使用的显卡设备
    pub(crate) fn device(&self) -> &Arc<Device> {
        &self.device
    }

    /// 换成新的像素大小, 之后的画面按新大小渲染
    pub(crate) fn resize(&mut self, size: (u32, u32)) -> Result<(), PlayerError> {
        if self.size == size {
            return Ok(());
        }

        self.textures = create_textures(&self.device, size)?;
        self.size = size;

        Ok(())
    }

    /// 渲染当前画面并交给 `surface`
    ///
    /// 所有纹理都在使用时返回 `false`
    pub(crate) fn present(
        &mut self,
        mpv: &Mpv,
        surface: &NativeSurface,
    ) -> Result<bool, PlayerError> {
        // SAFETY: 栅栏有效, 只读取当前值
        let released = unsafe { self.released.GetCompletedValue() };
        // 设备丢失时 D3D 固定返回最大值
        if released == u64::MAX {
            return Err(PlayerError::Device("设备已重置".to_owned()));
        }

        let Some(index) = self
            .textures
            .iter()
            .position(|texture| texture.last_frame <= released)
        else {
            return Ok(false);
        };

        self.frame += 1;
        // 渲染和提交栅栏放在同一把设备锁内, 避免多路并播时栅栏包含其他路的渲染命令
        let guard = self.device.lock();
        mpv.render_locked(&self.textures[index].texture, &guard)?;
        self.signal_rendered(&guard)?;
        drop(guard);
        self.wait_until_rendered()?;

        let texture = &mut self.textures[index];
        texture.last_frame = self.frame;
        let shared = SharedTexture::named(&texture.name, self.size.0, self.size.1)
            .release_fence(&self.released_name, self.frame);
        surface
            .push_shared(shared, self.frame)
            .map_err(PlayerError::Device)?;

        Ok(true)
    }

    /// 在设备锁内标记本帧渲染完成并提交已排队的命令
    fn signal_rendered(&self, _guard: &MutexGuard<'_, ()>) -> Result<(), PlayerError> {
        let context = self.device.context();

        // SAFETY: 栅栏和上下文属于同一设备, mpv 已经把渲染提交到这个上下文
        unsafe { context.Signal(&self.rendered, self.frame) }
            .map_err(graphics_error("标记渲染完成"))?;
        // SAFETY: 事件句柄有效, 并且比这次等待活得久
        unsafe {
            self.rendered
                .SetEventOnCompletion(self.frame, self.rendered_event.0)
        }
        .map_err(graphics_error("等待渲染完成"))?;
        // SAFETY: 没有前置条件, 让已排队的命令开始执行
        unsafe { context.Flush() };

        Ok(())
    }

    /// Rune 要求提交时纹理已经写完, 它不会等待我们的栅栏
    fn wait_until_rendered(&self) -> Result<(), PlayerError> {
        // SAFETY: 事件句柄有效
        let result = unsafe { WaitForSingleObject(self.rendered_event.0, RENDER_TIMEOUT_MS) };
        if result != WAIT_OBJECT_0 {
            return Err(PlayerError::Device("渲染超时".to_owned()));
        }

        Ok(())
    }
}

/// 一张可以共享给 Rune 的纹理
struct OutputTexture {
    /// 纹理本身
    texture: ID3D11Texture2D,

    /// 在系统里的共享名
    name: String,

    /// 最近一次写入的帧编号, Rune 读完它之前不能再写
    last_frame: u64,

    /// 保持共享名有效
    _handle: OwnedHandle,
}

/// 丢弃时关闭的系统句柄
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: 句柄由当前对象独占, 只关闭一次
        if let Err(error) = unsafe { CloseHandle(self.0) } {
            tracing::warn!("关闭句柄失败：{error}");
        }
    }
}

/// Rune 在后台创建显卡设备, 窗口的 `on_ready` 触发时可能还没好, 而且没有就绪通知
fn wait_for_adapter() -> Result<LUID, PlayerError> {
    let deadline = Instant::now() + ADAPTER_TIMEOUT;

    loop {
        if let Some((high, low)) = adapter_luid() {
            return Ok(LUID {
                LowPart: low,
                HighPart: high,
            });
        }
        if Instant::now() >= deadline {
            return Err(PlayerError::Device("窗口没有创建显卡设备".to_owned()));
        }

        thread::sleep(ADAPTER_POLL_INTERVAL);
    }
}

/// 创建一组大小相同的纹理
fn create_textures(device: &Device, size: (u32, u32)) -> Result<Vec<OutputTexture>, PlayerError> {
    (0..TEXTURE_COUNT)
        .map(|_| create_texture(device, size))
        .collect()
}

/// 创建一张纹理并共享
fn create_texture(
    device: &Device,
    (width, height): (u32, u32),
) -> Result<OutputTexture, PlayerError> {
    let bind_flags = D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0;
    let misc_flags = D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0;
    let description = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind_flags.cast_unsigned(),
        CPUAccessFlags: 0,
        MiscFlags: misc_flags.cast_unsigned(),
    };

    let mut texture = None;
    // SAFETY: 描述完整, 输出指针在调用期间有效
    unsafe {
        device
            .raw()
            .CreateTexture2D(&raw const description, None, Some(&raw mut texture))
    }
    .map_err(graphics_error("创建画面纹理"))?;
    let texture = texture.ok_or_else(|| PlayerError::Device("没有返回纹理".to_owned()))?;

    let name = unique_name();
    let resource: IDXGIResource1 = texture.cast().map_err(graphics_error("共享画面纹理"))?;
    // SAFETY: 纹理创建时允许共享, 返回的句柄由 OwnedHandle 关闭
    let handle = unsafe { resource.CreateSharedHandle(None, GENERIC_ALL.0, &HSTRING::from(&name)) }
        .map(OwnedHandle)
        .map_err(graphics_error("共享画面纹理"))?;

    Ok(OutputTexture {
        texture,
        name,
        last_frame: 0,
        _handle: handle,
    })
}

/// 创建从 0 开始的栅栏
fn create_fence(device: &Device, flags: D3D11_FENCE_FLAG) -> Result<ID3D11Fence, PlayerError> {
    let mut fence = None;
    // SAFETY: 输出指针在调用期间有效
    unsafe { device.fences().CreateFence(0, flags, &raw mut fence) }
        .map_err(graphics_error("创建栅栏"))?;

    fence.ok_or_else(|| PlayerError::Device("没有返回栅栏".to_owned()))
}

/// 系统范围内不重复的共享名
fn unique_name() -> String {
    let number = NEXT_NAME.fetch_add(1, Ordering::Relaxed);

    format!("blm-player-{}-{number}", std::process::id())
}
