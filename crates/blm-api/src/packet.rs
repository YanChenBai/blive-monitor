//! 直播弹幕的二进制包
//!
//! 包头 16 字节, 依次是总长度, 包头长度, 版本, 操作和序号, 都是大端序; 一条消息里可以连着放多个包, 压缩包解开后里面还是包

use std::io::Read;

use flate2::read::ZlibDecoder;

use crate::error::ApiError;

/// 单条消息和解压后数据的上限, 避免异常数据占满内存
pub(crate) const MAX_BYTES: usize = 8 * 1024 * 1024;

/// 操作码: 客户端心跳
pub(crate) const HEARTBEAT: u32 = 2;

/// 固定的 16 字节心跳包, 避免每次心跳重新分配
pub(crate) const HEARTBEAT_PACKET: [u8; HEADER_LENGTH] = [
    0,
    0,
    0,
    HEADER_LENGTH as u8,
    0,
    HEADER_LENGTH as u8,
    0,
    VERSION_PLAIN as u8,
    0,
    0,
    0,
    HEARTBEAT as u8,
    0,
    0,
    0,
    1,
];

/// 操作码: 服务器推送的事件
pub(crate) const EVENT: u32 = 5;

/// 操作码: 客户端认证
pub(crate) const AUTHENTICATE: u32 = 7;

/// 操作码: 服务器对认证的答复
pub(crate) const AUTHENTICATED: u32 = 8;

/// 包头的长度
const HEADER_LENGTH: usize = 16;

/// Brotli 解压缓冲区的大小
const BROTLI_BUFFER: usize = 4096;

/// 包头版本: 正文没有压缩, 不包含事件
const VERSION_PLAIN: u16 = 1;

/// 包头版本: 正文用 zlib 压缩, 里面是多个包
const VERSION_ZLIB: u16 = 2;

/// 包头版本: 正文用 Brotli 压缩, 里面是多个包
const VERSION_BROTLI: u16 = 3;

/// 复用解压缓冲时的常规容量上限, 超过后在单帧结束时收缩
const RETAINED_BUFFER_CAP: usize = 256 * 1024;

/// 打包一条不压缩的消息
pub(crate) fn encode(operation: u32, body: &[u8]) -> Result<Vec<u8>, ApiError> {
    let length = u32::try_from(HEADER_LENGTH + body.len())
        .map_err(|_| ApiError::Protocol("要发送的弹幕包太大"))?;

    let mut packet = Vec::with_capacity(HEADER_LENGTH + body.len());
    packet.extend(length.to_be_bytes());
    packet.extend((HEADER_LENGTH as u16).to_be_bytes());
    packet.extend(VERSION_PLAIN.to_be_bytes());
    packet.extend(operation.to_be_bytes());
    packet.extend(1_u32.to_be_bytes());
    packet.extend(body);

    Ok(packet)
}

/// 依次取出消息里的每个包, 交给 `deliver` 处理操作和正文
#[cfg(test)]
pub(crate) fn decode(data: &[u8], deliver: impl FnMut(u32, &[u8])) -> Result<(), ApiError> {
    let mut buffer = Vec::new();
    decode_with(data, &mut buffer, deliver)
}

/// 依次取出消息里的每个包, 复用 `buffer` 存放解压后的内容
pub(crate) fn decode_with(
    data: &[u8],
    buffer: &mut Vec<u8>,
    mut deliver: impl FnMut(u32, &[u8]),
) -> Result<(), ApiError> {
    for_each_packet(data, |version, operation, body| {
        if !decompress_into(version, body, buffer)? {
            deliver(operation, body);
            return Ok(());
        }

        // 压缩包里不会再有压缩包, 遇到时当作坏数据, 避免无限展开
        let result = for_each_packet(buffer, |version, operation, body| {
            if matches!(version, VERSION_ZLIB | VERSION_BROTLI) {
                return Err(ApiError::Protocol("弹幕包重复压缩"));
            }

            deliver(operation, body);
            Ok(())
        });

        // 避免偶发超大帧让复用缓冲区长期占用过多内存
        if buffer.capacity() > RETAINED_BUFFER_CAP {
            buffer.clear();
            buffer.shrink_to(RETAINED_BUFFER_CAP);
        }

        result
    })
}

/// 依次读取连在一起的包, 交给 `handle` 处理版本, 操作码和正文
fn for_each_packet(
    mut data: &[u8],
    mut handle: impl FnMut(u16, u32, &[u8]) -> Result<(), ApiError>,
) -> Result<(), ApiError> {
    while !data.is_empty() {
        let header = data
            .first_chunk::<HEADER_LENGTH>()
            .ok_or(ApiError::Protocol("弹幕包头不完整"))?;
        let [l0, l1, l2, l3, h0, h1, v0, v1, o0, o1, o2, o3, ..] = *header;
        let length = u32::from_be_bytes([l0, l1, l2, l3]) as usize;
        let header_length = usize::from(u16::from_be_bytes([h0, h1]));

        if header_length < HEADER_LENGTH {
            return Err(ApiError::Protocol("弹幕包头的长度不对"));
        }

        let body = data
            .get(header_length..length)
            .ok_or(ApiError::Protocol("弹幕包的长度不对"))?;
        handle(
            u16::from_be_bytes([v0, v1]),
            u32::from_be_bytes([o0, o1, o2, o3]),
            body,
        )?;

        data = &data[length..];
    }

    Ok(())
}

/// 没有压缩时返回 `false`, 解压后内容写入 `buffer`
fn decompress_into(version: u16, body: &[u8], buffer: &mut Vec<u8>) -> Result<bool, ApiError> {
    match version {
        VERSION_ZLIB => {
            read_limited(ZlibDecoder::new(body), body.len(), buffer)?;
            Ok(true)
        }
        VERSION_BROTLI => {
            read_limited(
                brotli::Decompressor::new(body, BROTLI_BUFFER),
                body.len(),
                buffer,
            )?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// 读完解压后的数据到 `buffer`, 超过 [`MAX_BYTES`] 时返回错误
fn read_limited(
    reader: impl Read,
    compressed_len: usize,
    buffer: &mut Vec<u8>,
) -> Result<(), ApiError> {
    buffer.clear();
    let estimated = compressed_len.saturating_mul(4).min(RETAINED_BUFFER_CAP);
    if buffer.capacity() < estimated {
        buffer.reserve(estimated);
    }

    // 多读一个字节, 用来区分刚好到上限和超过上限
    reader
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(buffer)
        .map_err(|_| ApiError::Protocol("弹幕包解压失败"))?;

    if buffer.len() > MAX_BYTES {
        return Err(ApiError::Protocol("弹幕包解压后太大"));
    }

    Ok(())
}

#[cfg(test)]
mod tests;
