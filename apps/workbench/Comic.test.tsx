import { expect, open, test } from "nsh/test";

test("empty comic studio → create a persistent shot, edit note and bubble with keyboard", async () => {
  const app = await open("./tests/ComicHarness.tsx", {width:1100,height:700,platform:"windows"});
  await app.waitUntil(() => app.enabled("label:+ 分镜"));
  await app.keyboard.press("mod+shift+n");
  await app.waitUntil(() => app.shows("text:第 1 幕 · 分镜 1 · 对白布局"));
  await app.type("comic-note","黄线后等车");
  await app.waitUntil(() => app.enabled("label:保存备注"));
  await app.keyboard.press("mod+s");
  await app.waitUntil(() => app.enabled("label:+ 分镜"));
  expect(app.value("comic-note")).toBe("黄线后等车");
  await app.type("label:新气泡对白","到站了。");
  await app.keyboard.press("mod+s");
  await app.waitUntil(() => app.shows("text:到站了。"));
  const y = app.layout("text:到站了。")!.y;
  await app.press("label:上移");
  await app.waitUntil(() => app.layout("text:到站了。")!.y < y);
  await app.press("label:撤销这次漫画修改");
  await app.waitUntil(() => app.layout("text:到站了。")!.y === y);
  await app.keyboard.press("mod+shift+n");
  await app.waitUntil(() => app.shows("text:第 1 幕 · 分镜 2 · 对白布局"));
  expect(app.value("comic-note")).toBe("");
  expect(app.shows("text:到站了。")).toBe(false);
});

test("comic canvas and inspector remain reachable at minimum and narrow viewport widths", async () => {
  const app = await open("./tests/ComicHarness.tsx", {width:620,height:560,platform:"windows"});
  await app.waitUntil(() => app.shows("text:尚无分镜，点击「+ 分镜」开始创作"));
  await app.keyboard.press("mod+shift+n");
  await app.waitUntil(() => app.shows("text:第 1 幕 · 分镜 1 · 对白布局"));
  const inViewport = () => {
    const frame = app.layout("comic-workspace")!;
    const center = app.layout("comic-center")!;
    const inspector = app.layout("comic-inspector")!;
    return center.width >= 120 && inspector.x + inspector.width <= frame.x + frame.width;
  };
  expect(inViewport()).toBe(true);
  await app.setViewport(390,720);
  await app.waitUntil(inViewport);
  expect(app.shows("text:第 1 幕 · 分镜 1 · 对白布局")).toBe(true);
});
