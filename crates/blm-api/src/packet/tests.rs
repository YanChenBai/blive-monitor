use std::io::Write;

use flate2::{Compression, write::ZlibEncoder};

use super::*;

/// 构造指定版本和操作码的包
fn frame(version: u16, operation: u32, body: &[u8]) -> Vec<u8> {
    let mut packet = encode(operation, body).unwrap();
    packet[6..8].copy_from_slice(&version.to_be_bytes());
    packet
}

#[test]
fn plain_packet_delivers_body() {
    let packet = frame(0, 5, b"{}");
    let mut bodies = Vec::new();
    decode(&packet, |_, body| bodies.push(body.to_vec())).unwrap();
    assert_eq!(bodies, [b"{}"]);
}

#[test]
fn zlib_packet_delivers_multiple_nested_packets() {
    let plain = [frame(0, 5, b"a"), frame(1, 5, b"b")].concat();
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&plain).unwrap();
    let packet = frame(2, 5, &encoder.finish().unwrap());
    let mut bodies = Vec::new();
    decode(&packet, |_, body| bodies.extend_from_slice(body)).unwrap();
    assert_eq!(bodies, b"ab");
}

#[test]
fn brotli_packet_delivers_nested_packet() {
    let plain = frame(0, 5, b"hello");
    let mut compressed = Vec::new();
    brotli::BrotliCompress(
        &mut plain.as_slice(),
        &mut compressed,
        &brotli::enc::BrotliEncoderParams::default(),
    )
    .unwrap();
    let packet = frame(3, 5, &compressed);
    let mut bodies = Vec::new();
    decode(&packet, |_, body| bodies.extend_from_slice(body)).unwrap();
    assert_eq!(bodies, b"hello");
}

#[test]
fn rejects_packet_length_smaller_than_header() {
    let mut packet = frame(0, 5, b"");
    packet[..4].copy_from_slice(&15_u32.to_be_bytes());
    assert!(decode(&packet, |_, _| {}).is_err());
}

#[test]
fn rejects_truncated_packet() {
    let mut packet = frame(0, 5, b"hello");
    packet.pop();
    assert!(decode(&packet, |_, _| {}).is_err());
}

#[test]
fn rejects_oversized_declared_length() {
    let mut packet = frame(0, 5, b"");
    packet[..4].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(decode(&packet, |_, _| {}).is_err());
}

/// 很小的压缩包解压后可能极大, 到上限就停止
#[test]
fn rejects_decompressed_data_over_limit() {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&vec![0; MAX_BYTES + 1]).unwrap();
    let packet = frame(2, 5, &encoder.finish().unwrap());
    assert!(decode(&packet, |_, _| {}).is_err());
}
