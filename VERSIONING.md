# AirHand fork 版本

本项目固定使用 `0.4.1-sun.N`。每项合并的修改递增一次 N，同一修改在所有平台、重编译和验收时沿用同一编号。

- `0.4.1-sun.1` 修复连接 Windows 时的黑屏。
- `0.4.1-sun.2` 修复剪贴板，包括重复复制同一路径和在 Mac 访达粘贴远端文件。
- `0.4.1-sun.3` Mac 完整接收文件后静默结束。
- `0.4.1-sun.4` 桌面控制端按设备记住防窥开关。
- `0.4.1-sun.5` Mac 控制 Windows 时可分别映射 Command、Option 和 Control。
- `0.4.1-sun.6` Mac 控制端按指针位置接管和释放系统快捷键。
- `0.4.1-sun.7` 桌面端将 Windows 修饰键映射写入本地配置，重启后恢复。

- `0.4.1-sun.8` Windows 控制 Mac 时按设备保存三个修饰键的映射，Windows 控制窗口按指针位置转发系统快捷键。

用 `node .github/scripts/set-version.mjs 0.4.1-sun.N` 同步清单和锁文件，将 N 替换为本次修改的编号。发布标签使用 `v0.4.1-sun.N`。
