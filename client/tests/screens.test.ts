import assert from "node:assert/strict";
import { test } from "node:test";
import {
  hitTest,
  hitTestInside,
  layoutFocus,
  layoutMultiDisplays,
  layoutStage,
  layoutTiles,
  placeDisplays,
  type Rect,
} from "../src/lib/screens.ts";

const d = (x: number, y: number, width: number, height: number) => ({ x, y, width, height });

test("显示器按对方桌面上的位置摆，原点挪到左上角；位置对不上（重叠）时排成一排", () => {
  // 副屏在主屏左边、往下错开一点（桌面坐标可以是负的）
  assert.deepEqual(placeDisplays([d(0, 0, 1920, 1080), d(-1280, 200, 1280, 1024)]), [
    { x: 1280, y: 0, w: 1920, h: 1080 },
    { x: 0, y: 200, w: 1280, h: 1024 },
  ]);
  // 上下摆的
  assert.deepEqual(placeDisplays([d(0, 0, 2560, 1440), d(320, -1080, 1920, 1080)]), [
    { x: 0, y: 1080, w: 2560, h: 1440 },
    { x: 320, y: 0, w: 1920, h: 1080 },
  ]);
  // 重叠（例如对方报的坐标和大小不是一种单位）：从左到右一排
  assert.deepEqual(placeDisplays([d(0, 0, 2880, 1800), d(1440, 0, 1920, 1080)]), [
    { x: 0, y: 0, w: 2880, h: 1800 },
    { x: 2880, y: 0, w: 1920, h: 1080 },
  ]);
});

test("摆好的几块整体等比缩放进显示区域，边对齐到整数设备像素、相邻的正好接上", () => {
  const placed = placeDisplays([d(0, 0, 1920, 1080), d(1920, 0, 1920, 1080), d(3840, 0, 1920, 1080)]);
  const { tiles, w, h, scale } = layoutTiles(placed, { w: 2000, h: 1000 });
  assert.equal(scale, 2000 / 5760);
  assert.equal(w, 2000);
  assert.equal(h, Math.round(1080 * scale));
  // 每一块的右边就是下一块的左边：不留缝、不重叠
  assert.equal(tiles[0].x + tiles[0].w, tiles[1].x);
  assert.equal(tiles[1].x + tiles[1].w, tiles[2].x);
  assert.equal(tiles[2].x + tiles[2].w, w);
  for (const t of tiles) assert.ok(Number.isInteger(t.x) && Number.isInteger(t.w));
  // 原始大小：对方的一个像素一个设备像素
  const native = layoutTiles(placed, null);
  assert.deepEqual([native.w, native.h, native.scale], [5760, 1080, 1]);
  assert.deepEqual(native.tiles[1], { x: 1920, y: 0, w: 1920, h: 1080 });
  assert.deepEqual(layoutTiles([], { w: 10, h: 10 }).tiles, []);
});

test("本地放大：整体按倍数放大，每一块的边按放大后的位置取整、相邻的仍然正好接上；有显示区域时不看倍数", () => {
  // 边放大后落在半个像素上（1367 × 2.5 = 3417.5，769 × 2.5 = 1922.5）：左右两块各自取整也不能留缝
  const placed = placeDisplays([d(0, 0, 1367, 769), d(1367, 101, 1921, 1081)]);
  const zoomed = layoutTiles(placed, null, 2.5);
  assert.equal(zoomed.scale, 2.5);
  assert.deepEqual([zoomed.w, zoomed.h], [8220, 2955]);
  assert.deepEqual(zoomed.tiles, [
    { x: 0, y: 0, w: 3418, h: 1923 },
    { x: 3418, y: 253, w: 4802, h: 2702 },
  ]);
  // 1 倍和不给倍数一样
  assert.deepEqual(layoutTiles(placed, null, 1), layoutTiles(placed, null));
  // 有显示区域：按显示区域缩放，不看倍数
  assert.equal(layoutTiles(placed, { w: 1000, h: 1000 }, 3).scale, 1000 / 3288);
});

test("指针落在哪一路画面上：里面就是它，缝里、外面时找最近的一块，坐标夹在 0..1", () => {
  const rects = [
    { left: 0, top: 0, width: 100, height: 100 },
    { left: 100, top: 50, width: 50, height: 50 },
  ];
  assert.deepEqual(hitTest(rects, 50, 50), { index: 0, x: 0.5, y: 0.5 });
  assert.deepEqual(hitTest(rects, 125, 75), { index: 1, x: 0.5, y: 0.5 });
  // 第二块上面的空白：离第二块的上边最近
  assert.deepEqual(hitTest(rects, 145, 10), { index: 1, x: 0.9, y: 0 });
  // 外面：最近的那一块的边上
  assert.deepEqual(hitTest(rects, -20, 120), { index: 0, x: 0, y: 1 });
  assert.equal(hitTest([], 0, 0), null);
});

function hasOverlap(tiles: Rect[]): boolean {
  for (let i = 0; i < tiles.length; i++) {
    for (let j = i + 1; j < tiles.length; j++) {
      const a = tiles[i];
      const b = tiles[j];
      if (a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h) return true;
    }
  }
  return false;
}

function insideArea(tiles: Rect[], w: number, h: number): boolean {
  return tiles.every(
    (t) =>
      Number.isInteger(t.x)
      && Number.isInteger(t.y)
      && Number.isInteger(t.w)
      && Number.isInteger(t.h)
      && t.w >= 1
      && t.h >= 1
      && t.x >= 0
      && t.y >= 0
      && t.x + t.w <= w
      && t.y + t.h <= h,
  );
}

test("幕前调度：左侧放其余显示器缩略图、右侧放主舞台，互不重叠且主屏远大于平铺", () => {
  const placed = placeDisplays([d(0, 0, 1920, 1080), d(1920, 0, 1920, 1080), d(3840, 0, 1920, 1080)]);
  const area = { w: 1920, h: 1080 };
  const tiled = layoutTiles(placed, area);
  const stage = layoutStage(placed, area, 1);

  assert.equal(stage.active, 1);
  assert.ok(stage.dividerX !== null && stage.dividerX > 0);
  assert.equal(hasOverlap(stage.tiles), false);
  assert.equal(insideArea(stage.tiles, area.w, area.h), true);
  // 主舞台在分割线右侧，其余缩略图在分割线左侧且垂直排列
  assert.ok(stage.tiles[1].x > stage.dividerX);
  assert.ok(stage.tiles[0].x + stage.tiles[0].w < stage.dividerX);
  assert.ok(stage.tiles[2].x + stage.tiles[2].w < stage.dividerX);
  assert.ok(stage.tiles[0].y + stage.tiles[0].h < stage.tiles[2].y);
  // 主舞台面积显著大于平铺模式下单屏面积
  assert.ok(stage.tiles[1].w * stage.tiles[1].h > tiled.tiles[1].w * tiled.tiles[1].h * 3);
});

test("焦点放大：双屏左右 / 上下、三屏横排、四屏 2×2 均互不重叠且按相对方向挤到角落", () => {
  const area = { w: 1920, h: 1080 };

  // 双屏左右：焦点在左，右屏挤到右下角；焦点在右，左屏挤到左下角
  const dualH = placeDisplays([d(0, 0, 1920, 1080), d(1920, 0, 1920, 1080)]);
  const focusL = layoutFocus(dualH, area, 0);
  assert.equal(hasOverlap(focusL.tiles), false);
  assert.equal(insideArea(focusL.tiles, area.w, area.h), true);
  assert.ok(focusL.tiles[0].w > focusL.tiles[1].w * 3);
  assert.ok(focusL.tiles[1].x > focusL.tiles[0].x + focusL.tiles[0].w);
  assert.ok(focusL.tiles[1].y > area.h / 2);

  const focusR = layoutFocus(dualH, area, 1);
  assert.equal(hasOverlap(focusR.tiles), false);
  assert.equal(insideArea(focusR.tiles, area.w, area.h), true);
  assert.ok(focusR.tiles[0].x + focusR.tiles[0].w < focusR.tiles[1].x);

  // 双屏上下：焦点在下，上屏挤到顶部边缘
  const dualV = placeDisplays([d(0, 0, 1920, 1080), d(0, 1080, 1920, 1080)]);
  const focusBottom = layoutFocus(dualV, area, 1);
  assert.equal(hasOverlap(focusBottom.tiles), false);
  assert.equal(insideArea(focusBottom.tiles, area.w, area.h), true);
  assert.ok(focusBottom.tiles[0].y + focusBottom.tiles[0].h < focusBottom.tiles[1].y);

  // 三屏横排：焦点在中间，左屏挤到左角，右屏挤到右角
  const triple = placeDisplays([d(0, 0, 1920, 1080), d(1920, 0, 1920, 1080), d(3840, 0, 1920, 1080)]);
  const focusMid = layoutFocus(triple, area, 1);
  assert.equal(hasOverlap(focusMid.tiles), false);
  assert.equal(insideArea(focusMid.tiles, area.w, area.h), true);
  assert.ok(focusMid.tiles[0].x + focusMid.tiles[0].w < focusMid.tiles[1].x);
  assert.ok(focusMid.tiles[2].x > focusMid.tiles[1].x + focusMid.tiles[1].w);

  // 四屏 2×2：任意一屏为焦点，其余三屏互不重叠且位于各自相对方位
  const quad = placeDisplays([
    d(0, 0, 1920, 1080),
    d(1920, 0, 1920, 1080),
    d(0, 1080, 1920, 1080),
    d(1920, 1080, 1920, 1080),
  ]);
  for (let active = 0; active < 4; active++) {
    const q = layoutFocus(quad, area, active);
    assert.equal(hasOverlap(q.tiles), false, `2×2 active=${active} 不能重叠`);
    assert.equal(insideArea(q.tiles, area.w, area.h), true, `2×2 active=${active} 需在窗口内`);
  }
  const q0 = layoutFocus(quad, area, 0);
  // 左上为焦点：右上在顶右、右下在底右、左下在底左
  assert.ok(q0.tiles[1].y < q0.tiles[3].y);
  assert.ok(q0.tiles[2].x < q0.tiles[3].x);
  assert.ok(q0.tiles[2].y > q0.tiles[0].y + q0.tiles[0].h);
});

test("hitTestInside 只在矩形内部命中，空白黑边返回 null；原始大小下新布局自动退回平铺", () => {
  const rects = [
    { left: 10, top: 20, width: 100, height: 50 },
    { left: 200, top: 20, width: 300, height: 200 },
  ];
  assert.deepEqual(hitTestInside(rects, 60, 45), { index: 0, x: 0.5, y: 0.5 });
  assert.equal(hitTestInside(rects, 150, 45), null);
  assert.equal(hitTestInside(rects, 5, 5), null);

  const placed = placeDisplays([d(0, 0, 1920, 1080), d(1920, 0, 1920, 1080)]);
  const nativeStage = layoutMultiDisplays("stage", placed, null, 0, 2);
  assert.equal(nativeStage.active, -1);
  assert.equal(nativeStage.w, 7680);
});
