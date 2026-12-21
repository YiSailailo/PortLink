# PortLink

在两台 Windows 电脑之间映射 TCP 端口。B 端指定允许访问的本机端口，A 端通过配对码连接，使用本机地址访问 B 的服务。支持多条映射，无需自建 VPS。

**[下载 Windows x64 版](https://github.com/YiSailailo/PortLink/releases/latest)** · [查看所有版本](https://github.com/YiSailailo/PortLink/releases)

| 发布文件 | 说明 |
| --- | --- |
| `PortLink-Rust.exe` | 推荐版本，带实时流量、往返延迟和连接路径显示。界面使用系统字体和 OpenGL。 |
| `PortLink.exe` | 旧版 Python / Tk 界面，已打包 Python 运行环境。 |
| `SHA256SUMS.txt` | 两个程序的 SHA-256 校验值。 |

只需将选好的 EXE 复制到两台电脑并运行。两版共用 PL1 配对协议，可混合使用。下载后可用 PowerShell 的 `Get-FileHash .\PortLink-Rust.exe -Algorithm SHA256` 对照校验值。

![PortLink 2.0 接收端界面](docs/PortLink-preview.png)

## 从旧版切换

先停止要升级的那一端的旧连接。更换 B 端程序时需要生成新的配对码。更换 A 时先把旧 A 断开，确保 B 空闲，本地端口未被占用。两端都不要同时运行新旧版占用同一端口。切回旧版的步骤相同。

Rust 版窗口上方显示当前路径和往返延迟。箭头数字是本机通过 TCP 映射的上行和下行速度，按约一秒的采样间隔计算，不包括握手、加密开销和其他应用流量。

## 开始

1. 把 EXE 复制到 B。确认 B 上的目标服务已启动，能从 B 自己的 `127.0.0.1:8080` 访问。端口号取决于目标软件，可以在它的设置、启动日志或本机访问网址里查到。
2. B 选择「B 共享端」，填 `8080`，点击「开始共享」。可用逗号列出多个允许访问的 TCP 端口，例如 `8080,3000`。
3. 等配对码就绪，点击「复制配对码」。通过可信渠道传给 A。若显示暂未接通中继，异地使用时建议等待中继就绪后再复制。
4. A 选择「A 接收端」，粘贴完整配对码，点击「连接 B」。选 B 服务端口 `8080`，A 本地端口填 `18080`，点击「添加映射」。可以继续添加其他映射。
5. 在 A 上使用原服务对应的客户端连接 `127.0.0.1:18080`。如果 B 是 HTTP 网页，在 A 的浏览器打开 `http://127.0.0.1:18080/`。
6. 在 A 的规则行右侧点「复制」或「停止」。停止共享或关闭 B 窗口会断开全部连接并使配对码失效。需要更改 B 允许的端口时，停止后重新共享，再用新码配对。

## 使用边界

- 只转发 TCP。A 仅在本机回环地址监听，B 仅连接本机回环地址上明确列出的端口。没有开放路由器端口、修改防火墙或注册系统服务的步骤。
- 配对码内含设备地址信息和随机访问凭证，持码者在共享期间可访问列出的服务。同一时间只接受一台 A。仅接受自己设备生成的配对码，保留原服务的身份验证。不要公开配对码或截图，使用后可清除剪贴板历史。
- 采用 iroh 的加密连接，尝试直连，必要时使用第三方公共中继。公共中继面向开发和测试，连通性和带宽没有保证。参见 [iroh 官方说明](https://docs.iroh.computer/add-a-relay)。
- 「监听中」仅表示 A 的本地端口已打开。直到 A 的应用实际连接才会访问 B 的服务。若 B 上的服务只监听其他 IP，或没有程序使用该端口，映射无法提供服务。A 端口冲突时可换个本地端口。
- 会话和映射仅保存在内存中。断开后需要重新连接并添加规则。两端需保持在线。

## 构建 Rust 版

使用 Rust stable 的 Windows x64 MSVC 工具链、Visual Studio C++ 生成工具和 Windows SDK。在项目根目录用 PowerShell 构建正式版。

```powershell
cargo build --manifest-path rust\Cargo.toml --locked --release
New-Item -ItemType Directory -Force -Path dist | Out-Null
Copy-Item -LiteralPath rust\target\release\portlink.exe -Destination dist\PortLink-Rust.exe
```

### 本地验证

开发检查版本包含仅绑定回环地址的测试入口，正式版不启用此功能。互通检查还需要下方旧版的 Python 环境。运行检查后重新构建正式版再分发。

```powershell
cargo build --manifest-path rust\Cargo.toml --locked --release --features local-check
.\rust\target\release\portlink.exe --test-ui
.\.venv\Scripts\python.exe -B rust\check_interop.py rust\target\release\portlink.exe
```

## 构建旧版 Python 程序

在已安装 Python 3.13 x64 和 Tk 的 Windows 上，进入项目目录执行以下 PowerShell 命令。

```powershell
python -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
.\.venv\Scripts\python.exe -m PyInstaller --noconfirm --clean --onefile --windowed --collect-binaries iroh --copy-metadata iroh --name PortLink PortLink.py
```
