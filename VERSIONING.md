# AirHand fork 版本

本项目固定使用 `0.4.1-sun.N`。每项合并的修改递增一次 N，同一修改在所有平台、重编译和验收时沿用同一编号。

- `0.4.1-sun.1` 修复连接 Windows 时的黑屏。
- `0.4.1-sun.2` 修复剪贴板，包括重复复制同一路径和在 Mac 访达粘贴远端文件。

用 `node .github/scripts/set-version.mjs 0.4.1-sun.N` 同步清单和锁文件，将 N 替换为本次修改的编号。发布标签使用 `v0.4.1-sun.N`。
