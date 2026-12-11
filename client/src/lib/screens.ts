// 同时看对方的好几个显示器（多屏，见 airhand_proto::session 的"多屏"）时画面怎么摆：
// * tiled（平铺拼接，默认）：按对方的显示器在桌面上的位置排（鼠标从一块移到相邻的一块时，在这边也是从一块画面移到旁边那一块），
//   整体等比缩放到显示区域里，每一块的边对齐到整数设备像素、相邻的两块正好接上；
// * stage（幕前调度）：左侧垂直缩略图栏 + 右侧主舞台，点击左侧缩略图切换主舞台显示器；
// * focus（焦点放大）：鼠标移到哪块屏就将该屏放大占据主空间，其余屏幕按物理相对方向挤到对应边缘/角落。
// 每一路画面在自己那一块里和只看一个显示器时一样显示（fit.ts：差不多大时 1:1，否则等比缩放），
// 向被控端要的分辨率也按那一块的大小算（viewMaxShort）。
import type { DisplayInfo } from "./api";

export type MultiDisplayLayout = "tiled" | "stage" | "focus";
export const MULTI_DISPLAY_LAYOUTS: MultiDisplayLayout[] = ["tiled", "stage", "focus"];

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface MultiLayout {
  tiles: Rect[];
  w: number;
  h: number;
  scale: number;
  /** 幕前调度 / 焦点放大里的主屏下标（平铺模式为 -1） */
  active: number;
  /** 幕前调度模式下，侧栏与主舞台之间的分割线横坐标（设备像素），其余模式为 null */
  dividerX: number | null;
}

type Placed = Pick<DisplayInfo, "x" | "y" | "width" | "height">;

/** 两块有没有重叠（只碰到边不算） */
function overlaps(a: Rect, b: Rect): boolean {
  return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
}

/** 把宽高为 `srcW`×`srcH` 的画面按比例放进矩形框内并对齐整数设备像素，`alignX`/`alignY` 在 0..1 之间 */
function fitInBox(
  srcW: number,
  srcH: number,
  boxX: number,
  boxY: number,
  boxW: number,
  boxH: number,
  alignX = 0.5,
  alignY = 0.5,
): Rect {
  const safeW = Math.max(1, boxW);
  const safeH = Math.max(1, boxH);
  const s = Math.min(safeW / Math.max(1, srcW), safeH / Math.max(1, srcH));
  const w = Math.max(1, Math.min(safeW, Math.floor(srcW * s)));
  const h = Math.max(1, Math.min(safeH, Math.floor(srcH * s)));
  return {
    x: Math.round(boxX + (safeW - w) * alignX),
    y: Math.round(boxY + (safeH - h) * alignY),
    w,
    h,
  };
}

function clampActive(active: number, len: number): number {
  if (len <= 0) return 0;
  return active >= 0 && active < len ? active : 0;
}

/**
 * 几个显示器在桌面上怎么摆（对方的坐标，物理像素），原点挪到左上角。位置对不上（有重叠，例如对方报的坐标和大小
 * 不是一种单位）时从左到右排成一排、顶端对齐
 */
export function placeDisplays(ds: Placed[]): Rect[] {
  const rects = ds.map((d) => ({ x: d.x, y: d.y, w: Math.max(1, d.width), h: Math.max(1, d.height) }));
  const clash = rects.some((a, i) => rects.some((b, j) => j > i && overlaps(a, b)));
  if (clash) {
    let x = 0;
    return rects.map((r) => {
      const placed = { x, y: 0, w: r.w, h: r.h };
      x += r.w;
      return placed;
    });
  }
  const left = Math.min(...rects.map((r) => r.x));
  const top = Math.min(...rects.map((r) => r.y));
  return rects.map((r) => ({ x: r.x - left, y: r.y - top, w: r.w, h: r.h }));
}

/**
 * 摆好的几块（`placed`，对方的像素）放进 `area`（设备像素；null = 原始大小：对方的一个像素是 `zoom` 个设备像素，1 就是 1:1，大于 1 是本地放大）里：
 * 整体等比缩放，每一块的边按缩放后的位置四舍五入到整数设备像素，相邻的两块正好接上、不留缝也不重叠。
 * 返回每一块（相对整体的左上角，设备像素）、整体的大小和缩放比例
 */
export function layoutTiles(placed: Rect[], area: { w: number; h: number } | null, zoom = 1): { tiles: Rect[]; w: number; h: number; scale: number } {
  if (placed.length === 0) return { tiles: [], w: 0, h: 0, scale: 1 };
  const bw = Math.max(...placed.map((r) => r.x + r.w));
  const bh = Math.max(...placed.map((r) => r.y + r.h));
  const scale = area && area.w > 0 && area.h > 0 ? Math.min(area.w / bw, area.h / bh) : zoom;
  const at = (v: number) => Math.round(v * scale);
  const tiles = placed.map((r) => {
    const x = at(r.x);
    const y = at(r.y);
    return { x, y, w: Math.max(1, at(r.x + r.w) - x), h: Math.max(1, at(r.y + r.h) - y) };
  });
  return { tiles, w: Math.max(1, at(bw)), h: Math.max(1, at(bh)), scale };
}

/**
 * 幕前调度（类 macOS Stage Manager）：左侧垂直缩略图栏 + 右侧主舞台。
 * `placed` 至少 2 块且 `area` 有效时生效；否则退回 `layoutTiles`
 */
export function layoutStage(
  placed: Rect[],
  area: { w: number; h: number } | null,
  active = 0,
  dpr = 1,
): MultiLayout {
  if (placed.length < 2 || !area || area.w <= 0 || area.h <= 0) {
    const base = layoutTiles(placed, area);
    return { ...base, active: -1, dividerX: null };
  }
  const vw = Math.max(1, Math.floor(area.w));
  const vh = Math.max(1, Math.floor(area.h));
  const act = clampActive(active, placed.length);
  const pad = Math.round(Math.min(Math.max(Math.min(vw, vh) * 0.014, 8 * dpr), 18 * dpr));
  const gap = Math.round(Math.min(Math.max(Math.min(vw, vh) * 0.012, 8 * dpr), 16 * dpr));
  const railW = Math.round(Math.min(Math.max(vw * 0.16, 124 * dpr), Math.min(240 * dpr, vw * 0.28)));
  const mainX = Math.min(vw - 1, pad + railW + gap);
  const mainW = Math.max(1, vw - mainX - pad);
  const mainH = Math.max(1, vh - pad * 2);

  const tiles: Rect[] = new Array(placed.length);
  const activeRect = placed[act];
  tiles[act] = fitInBox(activeRect.w, activeRect.h, mainX, pad, mainW, mainH, 0.5, 0.5);

  const others: number[] = [];
  for (let i = 0; i < placed.length; i++) {
    if (i !== act) others.push(i);
  }
  const count = others.length;
  const availH = Math.max(1, vh - pad * 2 - gap * Math.max(0, count - 1));
  const maxSlotH = Math.max(1, Math.floor(availH / count));
  const fitted = others.map((idx) => ({
    idx,
    r: fitInBox(placed[idx].w, placed[idx].h, pad, 0, railW, maxSlotH, 0.5, 0.5),
  }));
  const stackH = fitted.reduce((sum, item) => sum + item.r.h, 0) + gap * Math.max(0, count - 1);
  let curY = Math.max(pad, Math.round((vh - stackH) / 2));
  for (const item of fitted) {
    tiles[item.idx] = { x: item.r.x, y: curY, w: item.r.w, h: item.r.h };
    curY += item.r.h + gap;
  }

  return {
    tiles,
    w: vw,
    h: vh,
    scale: tiles[act].w / Math.max(1, activeRect.w),
    active: act,
    dividerX: Math.round(pad + railW + gap / 2),
  };
}

/**
 * 焦点放大（按相对方向挤到角落）：当前焦点屏占据窗口主体，其余屏幕按在对方桌面上的相对方位
 * 缩小并推到对应边缘/角落，彼此不重叠。
 */
export function layoutFocus(
  placed: Rect[],
  area: { w: number; h: number } | null,
  active = 0,
  dpr = 1,
): MultiLayout {
  if (placed.length < 2 || !area || area.w <= 0 || area.h <= 0) {
    const base = layoutTiles(placed, area);
    return { ...base, active: -1, dividerX: null };
  }
  const vw = Math.max(1, Math.floor(area.w));
  const vh = Math.max(1, Math.floor(area.h));
  const act = clampActive(active, placed.length);
  const f = placed[act];
  const fcx = f.x + f.w / 2;
  const fcy = f.y + f.h / 2;

  type SideItem = { idx: number; r: Rect; dx: number; dy: number };
  const buckets: { left: SideItem[]; right: SideItem[]; top: SideItem[]; bottom: SideItem[] } = {
    left: [],
    right: [],
    top: [],
    bottom: [],
  };

  for (let i = 0; i < placed.length; i++) {
    if (i === act) continue;
    const d = placed[i];
    const dcx = d.x + d.w / 2;
    const dcy = d.y + d.h / 2;
    const dx = (dcx - fcx) / Math.max(1, f.w);
    const dy = (dcy - fcy) / Math.max(1, f.h);
    const strictlyLeft = d.x + d.w <= f.x + 4;
    const strictlyRight = d.x >= f.x + f.w - 4;
    if (strictlyLeft || (Math.abs(dx) >= Math.abs(dy) && dx < 0)) {
      buckets.left.push({ idx: i, r: d, dx, dy });
    } else if (strictlyRight || (Math.abs(dx) >= Math.abs(dy) && dx > 0)) {
      buckets.right.push({ idx: i, r: d, dx, dy });
    } else if (dy < 0) {
      buckets.top.push({ idx: i, r: d, dx, dy });
    } else {
      buckets.bottom.push({ idx: i, r: d, dx, dy });
    }
  }

  const hasL = buckets.left.length > 0;
  const hasR = buckets.right.length > 0;
  const hasT = buckets.top.length > 0;
  const hasB = buckets.bottom.length > 0;

  const pad = Math.round(Math.min(Math.max(Math.min(vw, vh) * 0.012, 6 * dpr), 14 * dpr));
  const gap = Math.round(Math.min(Math.max(Math.min(vw, vh) * 0.01, 6 * dpr), 12 * dpr));
  const sideRatio = hasL && hasR ? 0.135 : 0.165;
  const tbRatio = hasT && hasB ? 0.165 : 0.195;

  const sideMin = (hasL && hasR ? 96 : 120) * dpr;
  const sideMax = Math.min((hasL && hasR ? 210 : 250) * dpr, vw * (hasL && hasR ? 0.2 : 0.25));
  const tbMin = (hasT && hasB ? 76 : 90) * dpr;
  const tbMax = Math.min((hasT && hasB ? 170 : 200) * dpr, vh * (hasT && hasB ? 0.22 : 0.26));

  const leftW = hasL ? Math.round(Math.min(Math.max(vw * sideRatio, sideMin), sideMax)) : 0;
  const rightW = hasR ? Math.round(Math.min(Math.max(vw * sideRatio, sideMin), sideMax)) : 0;
  const topH = hasT ? Math.round(Math.min(Math.max(vh * tbRatio, tbMin), tbMax)) : 0;
  const bottomH = hasB ? Math.round(Math.min(Math.max(vh * tbRatio, tbMin), tbMax)) : 0;

  const mainX = pad + (hasL ? leftW + gap : 0);
  const mainY = pad + (hasT ? topH + gap : 0);
  const mainW = Math.max(1, vw - mainX - pad - (hasR ? rightW + gap : 0));
  const mainH = Math.max(1, vh - mainY - pad - (hasB ? bottomH + gap : 0));

  const tiles: Rect[] = new Array(placed.length);
  tiles[act] = fitInBox(f.w, f.h, mainX, mainY, mainW, mainH, 0.5, 0.5);

  const placeSideColumn = (items: SideItem[], colX: number, colW: number, alignX: number) => {
    if (items.length === 0) return;
    items.sort((a, b) => (Math.abs(a.dy - b.dy) > 0.15 ? a.dy - b.dy : Math.abs(a.dx) - Math.abs(b.dx)));
    if (items.length === 1) {
      const it = items[0];
      // 偏上推顶角，偏下或平齐推底角（让出中上部主视线）
      const alignY = it.dy < -0.12 ? 0 : 1;
      tiles[it.idx] = fitInBox(it.r.w, it.r.h, colX, pad, colW, Math.max(1, vh - pad * 2), alignX, alignY);
      return;
    }
    const availH = Math.max(1, vh - pad * 2 - gap * (items.length - 1));
    const maxEachH = Math.max(1, Math.floor(availH / items.length));
    const fitted = items.map((it) => ({
      it,
      rect: fitInBox(it.r.w, it.r.h, colX, 0, colW, maxEachH, alignX, 0.5),
    }));
    // 同侧两块有明显上下差（如 2×2 四屏里的右上 + 右下）：分置上下两角
    if (items.length === 2 && items[1].dy - items[0].dy > 0.25) {
      tiles[fitted[0].it.idx] = { x: fitted[0].rect.x, y: pad, w: fitted[0].rect.w, h: fitted[0].rect.h };
      tiles[fitted[1].it.idx] = {
        x: fitted[1].rect.x,
        y: Math.max(pad + fitted[0].rect.h + gap, vh - pad - fitted[1].rect.h),
        w: fitted[1].rect.w,
        h: fitted[1].rect.h,
      };
      return;
    }
    const totalH = fitted.reduce((sum, x) => sum + x.rect.h, 0) + gap * (fitted.length - 1);
    const allUpper = items.every((it) => it.dy < -0.12);
    let curY = allUpper ? pad : Math.max(pad, vh - pad - totalH);
    for (const x of fitted) {
      tiles[x.it.idx] = { x: x.rect.x, y: curY, w: x.rect.w, h: x.rect.h };
      curY += x.rect.h + gap;
    }
  };

  // 上/下横带限制在 [mainX, mainX + mainW] 内，数学上保证永不与左/右侧带重叠
  const placeHorizontalBand = (items: SideItem[], rowY: number, rowH: number, alignY: number) => {
    if (items.length === 0) return;
    items.sort((a, b) => a.dx - b.dx);
    if (items.length === 1) {
      const it = items[0];
      let alignX: number;
      if (it.dx < -0.15) alignX = 0;
      else if (it.dx > 0.15) alignX = 1;
      else if (hasR && !hasL) alignX = 0;
      else if (hasL && !hasR) alignX = 1;
      else alignX = 1;
      tiles[it.idx] = fitInBox(it.r.w, it.r.h, mainX, rowY, mainW, rowH, alignX, alignY);
      return;
    }
    const availW = Math.max(1, mainW - gap * (items.length - 1));
    const maxEachW = Math.max(1, Math.floor(availW / items.length));
    const fitted = items.map((it) => ({
      it,
      rect: fitInBox(it.r.w, it.r.h, 0, rowY, maxEachW, rowH, 0.5, alignY),
    }));
    if (items.length === 2 && items[1].dx - items[0].dx > 0.25) {
      tiles[fitted[0].it.idx] = { x: mainX, y: fitted[0].rect.y, w: fitted[0].rect.w, h: fitted[0].rect.h };
      tiles[fitted[1].it.idx] = {
        x: Math.max(mainX + fitted[0].rect.w + gap, mainX + mainW - fitted[1].rect.w),
        y: fitted[1].rect.y,
        w: fitted[1].rect.w,
        h: fitted[1].rect.h,
      };
      return;
    }
    const totalW = fitted.reduce((sum, x) => sum + x.rect.w, 0) + gap * (fitted.length - 1);
    let curX = hasR && !hasL ? mainX : Math.max(mainX, mainX + mainW - totalW);
    for (const x of fitted) {
      tiles[x.it.idx] = { x: curX, y: x.rect.y, w: x.rect.w, h: x.rect.h };
      curX += x.rect.w + gap;
    }
  };

  placeSideColumn(buckets.left, pad, leftW, 0);
  placeSideColumn(buckets.right, vw - pad - rightW, rightW, 1);
  placeHorizontalBand(buckets.top, pad, topH, 0);
  placeHorizontalBand(buckets.bottom, vh - pad - bottomH, bottomH, 1);

  return {
    tiles,
    w: vw,
    h: vh,
    scale: tiles[act].w / Math.max(1, f.w),
    active: act,
    dividerX: null,
  };
}

/** 按指定多屏布局模式计算各块画面的位置与尺寸 */
export function layoutMultiDisplays(
  mode: MultiDisplayLayout,
  placed: Rect[],
  area: { w: number; h: number } | null,
  active = 0,
  zoom = 1,
  dpr = 1,
): MultiLayout {
  if (mode === "stage" && area && placed.length > 1) return layoutStage(placed, area, active, dpr);
  if (mode === "focus" && area && placed.length > 1) return layoutFocus(placed, area, active, dpr);
  const base = layoutTiles(placed, area, zoom);
  return { ...base, active: -1, dividerX: null };
}

/**
 * 仅在点 (`x`, `y`) 真正落在某块矩形内部时返回命中结果，否则返回 null。
 * 用于区分指针是否悬停在幕前调度侧栏或焦点放大角落缩略图上（空白黑边不误触发）
 */
export function hitTestInside(
  rects: { left: number; top: number; width: number; height: number }[],
  x: number,
  y: number,
): { index: number; x: number; y: number } | null {
  for (let i = 0; i < rects.length; i++) {
    const r = rects[i];
    if (r.width <= 0 || r.height <= 0) continue;
    if (x >= r.left && x <= r.left + r.width && y >= r.top && y <= r.top + r.height) {
      return {
        index: i,
        x: Math.min(1, Math.max(0, (x - r.left) / r.width)),
        y: Math.min(1, Math.max(0, (y - r.top) / r.height)),
      };
    }
  }
  return null;
}

/**
 * 在 `rects`（屏幕坐标）里找点 (`x`, `y`) 落在哪一块上：在哪一块里面就是哪一块，落在缝里、外面时找最近的一块。
 * 返回第几块和在那一块里的归一化坐标（0..1）；没有一块时为 null
 */
export function hitTest(
  rects: { left: number; top: number; width: number; height: number }[],
  x: number,
  y: number,
): { index: number; x: number; y: number } | null {
  let best = -1;
  let bestDist = Infinity;
  for (let i = 0; i < rects.length; i++) {
    const r = rects[i];
    const dx = Math.max(r.left - x, 0, x - (r.left + r.width));
    const dy = Math.max(r.top - y, 0, y - (r.top + r.height));
    const d = dx * dx + dy * dy;
    if (d < bestDist) {
      bestDist = d;
      best = i;
    }
  }
  if (best < 0) return null;
  const r = rects[best];
  const clamp = (v: number) => Math.min(1, Math.max(0, v));
  return {
    index: best,
    x: clamp((x - r.left) / Math.max(1, r.width)),
    y: clamp((y - r.top) / Math.max(1, r.height)),
  };
}
