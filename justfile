set shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

# 列出开发命令。
default:
    @just --list

# 启动客户端。
run:
    cargo run -j2 -p blm

# 格式化工作区。
fmt:
    cargo fmt --all

# 检查工作区格式。
fmt-check:
    cargo fmt --all --check

# 检查工作区的所有目标和特性。
clippy:
    cargo clippy -j2 --workspace --all-targets --all-features -- -D warnings

# 测试工作区。
test:
    cargo test -j2 --workspace

# 测试指定 crate，例如 just test-crate blm-layout。
test-crate $package:
    cargo test -j2 -p $env:package

# 依次运行提交前的检查。
check: fmt-check clippy test

# 打开组件示例。
gallery:
    cargo run -j2 -p blm-ui --example gallery

# 截取组件示例，场景可选 menu、modal、flyout 或 quality。
snap $output $scene="menu":
    cargo run -j2 -p blm-ui --example gallery -- --snap $env:output --settle --scene $env:scene
