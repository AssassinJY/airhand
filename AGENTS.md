# AirHand 项目规则

## 修复前先查上游

- 先确认当前安装版本、源码基线和中转协议版本。拉取 `upstream/main`，对照最新正式版和预发布版，按故障涉及的文件检查提交，再查上游相关 Issue、已合并 PR 和未合并 PR。
- 对照相关变更的实际触发条件，例如系统、显卡、编码格式、帧率和锁屏状态。记录上游是否已解决当前场景，再决定采用上游补丁或在 fork 修复。

## Mac 控制 Windows 的调试流程

- 从 Mac 用已授权的 SSH 公钥登录 Windows。用 PowerShell 执行构建、采集日志和检查服务，用 SCP 拉回结果。需要真实 Windows 桌面时，用任务计划程序的交互式用户任务运行诊断程序，并核对进程的 Session ID。SSH 默认会话适合命令行和合成纹理测试。锁屏场景用正式 AirHand 系统服务验证。
- Mac 在当前已安装版本上开启 `AIRHAND_LOG=debug,quinn=warn,quinn_proto=warn`，由 `launchctl` 启动并将 stderr 写入 `~/Library/Logs/AirhandDebug/` 下的独立文件。启动后确认新进程确实在写日志。Windows 用管理员权限的 DebugView 采集 Win32 和 Global Win32 输出。需提高服务日志级别时，在 AirHand 服务注册表项的 `Environment` 多字符串值里加入 `AIRHAND_LOG=debug`，保留已有变量，再重启服务。
- 用同一会话的会话 ID 或校验码对齐双端记录。每次保留连接时间、锁屏状态、会话建立、采集开始、编码器创建、首个关键帧和后续帧。Mac 的 VideoToolbox 系统日志可补充解码器创建时间。协议探针收到关键帧的时间和 GUI 实际呈现的时间分别报告。
- 真机对照每轮只改一个变量。优先固定同一台 Windows、同一显示器、编码格式、分辨率、帧率和码率，再对比输入路径。分别验证解锁桌面和锁屏重连。合成纹理测试可隔离编码器初始化，真实桌面采集和重连另行验收。
- 卡顿时分开量同步系统调用和异步事件等待。进程仍卡住时，可采样诊断进程线程栈，结合源码确认阻塞路径。记录哪些结论来自现场栈，哪些仍需复现验证。

## 构建、更新与验收

- 从实际运行版本对应的源码做独立诊断构建，先在 Windows 真机验证，再提交到 fork。通过项目的版本脚本 `.github/scripts/set-version.mjs` 在构建目录设置发版版本。局部热修复先核对与现有中转兼容性。
- 双端更新前备份现有程序和本次涉及的服务设置。保留原配置、配对和设备列表。Windows 优先使用项目安装包升级，确认安装版本、AirHand 服务状态和所需环境变量。Mac 确认应用版本、签名及中转连接状态。
- 升级后用 Mac 协议探针复用已有配对身份和被控端公钥，连续重连，确认每次都收到首个关键帧及后续帧。需要验证黑屏观感时，再用图形控制台确认首帧渲染。结束后清理临时任务、诊断进程和临时日志环境变量。
- 原始日志、线程转储、控制码、配对码和私有中转配置留在本地，不提交到仓库。向外分享结果时保留时间、版本、阶段和错误，遮掉凭据与设备标识。

## 本机 Mac 覆盖升级

- 0.6 起通过 `cargo build --locked --release --manifest-path desktop/Cargo.toml` 和 `packaging/macos/build.sh` 构建，在覆盖前用钥匙串中固定的本地代码签名证书为原生应用签名并保留 entitlements。
- 覆盖前用 `codesign -d -r-` 核对 designated requirement，并用 `codesign --verify --deep --strict` 验证新包。0.5 的 `app.airhand.client` 和 0.6 的 `app.airhand.desktop` 是不同的应用身份，首次迁移由用户给新身份授权。

## Fork 版本

遵循仓库根目录 VERSIONING.md：整个项目使用 0.6.0-sun.N，同一修改的跨平台构建和验收沿用同一个 N。

- 通过 SSH 静默覆盖更新 Windows 后，按登录用户和 Session ID 检查普通 AirHand 托盘进程，并与 --service 和 --agent 区分。如果升级前托盘在运行，升级后应在同一交互用户会话恢复。用 Windows 文件复制 → Mac 访达 ⌘V 和双端文件哈希验收剪贴板。
