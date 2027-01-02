# AirHand fork 版本

上游 0.6.0 的 fork 版本使用 `0.6.0-sun.N`。每项合并的修改递增一次 N，同一修改在所有平台、重编译和验收时沿用同一编号。

- `0.4.1-sun.1` 修复连接 Windows 时的黑屏。
- `0.4.1-sun.2` 修复剪贴板，包括重复复制同一路径和在 Mac 访达粘贴远端文件。
- `0.4.1-sun.3` Mac 完整接收文件后静默结束。
- `0.4.1-sun.4` 桌面控制端按设备记住防窥开关。
- `0.4.1-sun.5` Mac 控制 Windows 时可分别映射 Command、Option 和 Control。
- `0.4.1-sun.6` Mac 控制端按指针位置接管和释放系统快捷键。
- `0.4.1-sun.7` 桌面端将 Windows 修饰键映射写入本地配置，重启后恢复。

- `0.4.1-sun.8` Windows 控制 Mac 时按设备保存三个修饰键的映射，Windows 控制窗口按指针位置转发系统快捷键。 全屏悬浮工具栏移除阴影，避免收起后遮住远程画面顶部。
- `0.4.1-sun.9` 修复 Windows 控制端间歇性漏接 Win 键。原生键盘钩子使用独立消息线程，切回画布时恢复快捷键接管。

- `0.4.3-sun.9` 合并上游 0.4.3，保留 fork 的 Windows 快捷键和剪贴板修复。

- `0.4.3-sun.10` Windows 和 Mac 控制端支持调节滚轮速度，Windows 控制 Mac 默认开启反转和平滑滚动。桌面端本地构建默认从 AssassinJY/airhand 检查更新。

- `0.4.3-sun.11` 「同时显示所有显示器」新增幕前调度（左侧缩略图栏 + 右侧主舞台）与焦点放大（鼠标悬停放大主屏、其余按相对方向挤到角落）两种多屏布局。
- `0.4.3-sun.12` 修复幕前调度模式下无法将窗口拖入侧栏缩略图跨屏摆放的问题，并增加拖放目标高亮。
- `0.4.3-sun.13` 修复幕前调度和焦点放大中按住缩略图移动时向远端误发鼠标按下的问题。

- `0.4.3-sun.14` 至 `0.4.3-sun.17` 为 Windows 快捷键本机验证版本。
- `0.4.3-sun.18` Windows 控制端在远程会话期间共用键盘钩子，按画面焦点和指针位置接管、释放物理按键，检测到快捷键漏接时按需恢复。移除临时诊断统计。

- `0.4.4-sun.19` 合并上游 v0.4.4。Windows 快捷键采集与 USB/IP 输入共用键位表，仅观看会话不启用键盘钩子。保留多屏布局、修饰键映射、滚轮和防窥偏好。

- `0.4.5-sun.20` 合并上游 v0.4.5。保留原生快捷键接管、按设备防窥偏好、多屏布局和无阴影工具栏，采用上游按 GPU 枚举编码器、扩展屏和四边停靠。串行激活 Windows 硬件编码器，降低 Intel 驱动并发访问冲突风险。

- `0.5.4-sun.21` 合并上游 v0.5.4，引入 macOS Metal 渲染、AV1 真彩色和远程应用。保留原生快捷键、双向修饰键映射、多屏布局、滚轮设置、访达文件粘贴和 Windows 编码器保护。旧设备防窥偏好迁移至上游字段。

- `0.5.7-sun.22` 合并上游 v0.5.7，引入 RIV 混合与无损传输、已保存设备在线状态和代理更新支持。保留 fork 的快捷键、多屏布局、剪贴板和 Windows 编码器保护。

- `0.5.7-sun.23` 调整 fork 的发包规则，Android 需要长期签名密钥，macOS 只构建 Apple 芯片包。
- `0.6.0-sun.24` 合并上游 v0.6.0，采用 GPUI 原生桌面端，支持局域网直连、多中转和标签页终端。移植双向修饰键映射、多屏布局保存、按设备防窥、访达粘贴和 Windows 编码器保护。另回移上游终端和键盘输入修复 [#474](https://github.com/sqlpxc/airhand/pull/474)、[#480](https://github.com/sqlpxc/airhand/pull/480)、[#483](https://github.com/sqlpxc/airhand/pull/483) 及 Windows 管理员启动修复 [#466](https://github.com/sqlpxc/airhand/pull/466)。

`sun.24` 是首轮候选，使用官方原生应用标识，旧版 Mac 需要手动切换。这个版本未公开发布。

- `0.6.0-sun.25` 补齐候选版的覆盖升级，macOS 沿用旧版应用标识和固定证书，桌面导入可识别的旧版主机与控制端凭据。恢复滚轮调速、Windows 控制 Mac 时的反向和平滑滚动，以及多屏缩略图的跨屏拖放。旧 WebView 的滚轮设置需在原生端重新设定。Android 发布流程核对 APK 签名，已用临时调试密钥签名的历史 APK 仍需原签名密钥才能直接覆盖。
- 2027-01-02，kit 已升级至官方 `0.6.0`，原数据库的 4 条绑定、证书和密钥保留。隔离中转上的同代客户端各通过 3 轮双路数据传输，kit 主机侧经实际 UDP 发布端口完成旧、新版本的固定证书握手。Mac 到 kit 的私网 UDP 路径仍待恢复。

`sun.25` 的 Windows x64、macOS arm64 和 Android 安装包均由 GitHub Actions 构建。macOS 与 Android 签名验证通过，三个安装包经过 SHA-256 校验。macOS 的签名步骤可通过 `sign-macos` 复用已编译的 arm64 DMG。旧版 Mac 更新器完成了旧应用副本的隔离替换。Windows 的 DPAPI 配置迁移、普通桌面用户更新器测试和 NSIS 模拟安装通过。[候选构建](https://github.com/AssassinJY/airhand/actions/runs/53296064618) · [macOS 签名](https://github.com/AssassinJY/airhand/actions/runs/53301505245)

Android 从 `sun.25` 建立长期签名，发布流程比较 APK 签名与仓库配置的证书指纹。使用历史临时签名 APK 的设备需在备份后完成一次性迁移。

2027-01-02，用户确认迁移验收通过后，将 `sun.25` 的已校验草稿发布为最新正式版。公开更新接口可查到该版本，三个下载地址均已验证，GitHub 提供的 SHA-256 与验收产物一致。[正式发布](https://github.com/AssassinJY/airhand/releases/tag/v0.6.0-sun.25)

用 `node .github/scripts/set-version.mjs 0.6.0-sun.N` 同步清单和锁文件。推送 `v0.6.0-sun.N` 会构建 Windows x64、macOS arm64 和 Android 安装包，齐备后上传到 GitHub Release 草稿。手动运行默认只上传 Actions 构建产物。迁移验收后，可发布已核对的草稿，或在对应标签上选择 `publish-stable` 执行完整发布流程。
