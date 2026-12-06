export const MODIFIER_KEYS = ["Meta", "Alt", "Control"] as const;
export type Modifier = typeof MODIFIER_KEYS[number];
export type ModifierMap = Record<Modifier, Modifier>;
export const DEFAULT_MODIFIERS: ModifierMap = { Meta: "Meta", Alt: "Alt", Control: "Control" };

export function readModifiers(): ModifierMap {
  const result = { ...DEFAULT_MODIFIERS };
  try {
    const native = (globalThis as { __AIRHAND_WINDOWS_MODIFIERS__?: ModifierMap }).__AIRHAND_WINDOWS_MODIFIERS__;
    const saved = native ?? JSON.parse(globalThis.localStorage?.getItem("airhand.windowsModifiers") ?? "null");
    for (const key of MODIFIER_KEYS) {
      if (MODIFIER_KEYS.includes(saved?.[key])) result[key] = saved[key];
    }
  } catch { /* Storage can be disabled. */ }
  return result;
}
