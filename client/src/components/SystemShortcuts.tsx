import { useLayoutEffect } from "react";
import { pageFullscreen } from "../lib/keyboard-lock";
import { fullscreenKeyboardCodes } from "../lib/platform";
import type { RemoteSession } from "../lib/session";

/** 仅为可操作的画面绑定全屏锁。窗口模式由桌面端原生钩子按指针位置接管。 */
export function SystemShortcuts({ s, screen }: { s: RemoteSession; screen: HTMLElement }) {
  const mode = s.canCaptureKeyboard ? "fullscreen" : "local";
  useLayoutEffect(() => pageFullscreen(screen.ownerDocument).bind(screen, mode, undefined, fullscreenKeyboardCodes), [screen, mode]);
  return null;
}
