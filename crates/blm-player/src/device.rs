//! 所有播放器共用的 D3D11 设备
//!
//! 驱动给每个设备开十几个线程并占用几十 MB 内存, 所以 12 路不能各建一个; 代价是渲染要排队, 见 [`Device::lock`]

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use windows::Win32::Foundation::{HMODULE, LUID};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
    ID3D11Device5, ID3D11DeviceContext4, ID3D11Multithread,
};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter, IDXGIFactory4};
use windows::core::Interface;

use crate::error::{PlayerError, graphics_error};

/// 最后一个播放器释放后设备也释放, 下次再重新创建
static SHARED: Mutex<Weak<Device>> = Mutex::new(Weak::new());

/// 一个 D3D11 设备, 以及创建栅栏和提交命令要用的新版接口
pub(crate) struct Device {
    /// 立即执行命令的上下文
    context: ID3D11DeviceContext4,

    /// 创建栅栏的接口
    fences: ID3D11Device5,

    /// 交给 libmpv 的基础接口
    raw: ID3D11Device,

    /// 所在显卡的标识
    adapter: LUID,

    /// 见 [`Device::lock`]
    render_lock: Mutex<()>,
}

impl Device {
    /// 取得指定显卡上的共用设备, 没有或者已经失效时创建
    pub(crate) fn shared(adapter: LUID) -> Result<Arc<Self>, PlayerError> {
        let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(device) = shared.upgrade()
            && device.adapter == adapter
            && device.is_working()
        {
            return Ok(device);
        }

        let device = Arc::new(Self::new(adapter)?);
        *shared = Arc::downgrade(&device);

        Ok(device)
    }

    /// 渲染和提交期间独占设备
    ///
    /// mpv 会改动设备的渲染状态并且不恢复, 两路交替执行会互相破坏画面; 不要在持有时等待显卡
    pub(crate) fn lock(&self) -> MutexGuard<'_, ()> {
        self.render_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// 交给 libmpv 的基础接口
    pub(crate) fn raw(&self) -> &ID3D11Device {
        &self.raw
    }

    /// 立即执行命令的上下文, 使用时要持有 [`Self::lock`]
    pub(crate) fn context(&self) -> &ID3D11DeviceContext4 {
        &self.context
    }

    /// 创建栅栏的接口
    pub(crate) fn fences(&self) -> &ID3D11Device5 {
        &self.fences
    }

    /// 在指定显卡上创建设备
    fn new(luid: LUID) -> Result<Self, PlayerError> {
        // SAFETY: 没有前置条件
        let factory: IDXGIFactory4 =
            unsafe { CreateDXGIFactory1() }.map_err(graphics_error("查找显卡"))?;
        // SAFETY: 显卡不存在时返回错误
        let adapter: IDXGIAdapter =
            unsafe { factory.EnumAdapterByLuid(luid) }.map_err(graphics_error("查找显卡"))?;

        // 驱动默认再多开约 20 个线程来加速复杂场景, 这里只画视频, 用不上
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT
            | D3D11_CREATE_DEVICE_VIDEO_SUPPORT
            | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
        let mut device = None;
        let mut context = None;
        // SAFETY: 指定了显卡, 所以驱动类型必须是 UNKNOWN; 输出指针在调用期间有效
        unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                flags,
                None,
                D3D11_SDK_VERSION,
                Some(&raw mut device),
                None,
                Some(&raw mut context),
            )
        }
        .map_err(graphics_error("创建显卡设备"))?;

        let missing = || PlayerError::Device("没有返回设备".to_owned());
        let raw: ID3D11Device = device.ok_or_else(missing)?;
        let context = context.ok_or_else(missing)?;

        // 解码线程和渲染线程同时使用这个设备
        let multithread: ID3D11Multithread =
            raw.cast().map_err(graphics_error("开启多线程保护"))?;
        // SAFETY: 设备创建时没有声明只用于单线程; 返回值是之前的状态, 不需要
        let _ = unsafe { multithread.SetMultithreadProtected(true) };

        Ok(Self {
            context: context.cast().map_err(graphics_error("取得栅栏接口"))?,
            fences: raw.cast().map_err(graphics_error("取得栅栏接口"))?,
            raw,
            adapter: luid,
            render_lock: Mutex::new(()),
        })
    }

    /// 设备是否还能使用, 驱动更新或重置后会失效
    fn is_working(&self) -> bool {
        // SAFETY: 只查询设备状态
        unsafe { self.raw.GetDeviceRemovedReason() }.is_ok()
    }
}
