import { expect, open, test } from "nsh/test";
import { Studio } from "huige-native";
import { fromSize, ratios, resolveSize, sizeIssue, swapSize, tiers } from "./src/gptResolution";
import { placeReference } from "./src/references";
import { decodeSize, placement } from "./src/CanvasPreview";

test("dragged originals honor the requested slot and preserve send order", () => {
  const a = { slot: 1, id: "a", title: "first.png" };
  const b = { slot: 0, id: "b", title: "second.png" };
  const pair = placeReference(placeReference([], a), b);
  expect(pair.map(x => x.id).join()).toBe("b,a");
  const swapped = placeReference(pair, { ...a, slot: 0 });
  expect(swapped.map(x => x.id).join()).toBe("a,b");
  expect(swapped[1].slot).toBe(1);
  const moved = placeReference(swapped, { ...b, slot: 2 });
  expect(moved.map(x => x.slot).join()).toBe("0,2");
  const replaced = placeReference(swapped, { ...a, id: "c" });
  expect(replaced.map(x => x.id).join()).toBe("a,c");
});

test("original canvas fits, anchors zoom, clamps drags and resets", () => {
  const view = { width: 800, height: 600 };
  const image = decodeSize({ width: 1600, height: 900 });
  expect(image.width).toBe(1600);
  expect(decodeSize({ width: 20000, height: 20000 }).width).toBe(4096);
  expect(decodeSize({ width: 20000, height: 200 }).width).toBe(8192);
  const focus = { x: 120, y: -80 };
  const p = placement(view, image, 200, { x: 0, y: 0 }, 2, focus);
  expect(p.scale).toBe(1);
  expect(p.x).toBe(-120);
  expect(p.y).toBe(80);
  expect(placement(view, image, 200, { x: 500, y: 0 }).x).toBe(400);
  const fit = placement(view, image, 100, p);
  expect(fit.scale).toBe(0.5);
  expect(fit.x).toBe(0);
  expect(fit.y).toBe(0);
});

test("approved assistant edits share GUI revisions and targeted undo",async()=>{
  const studio=Studio.scratch();
  const first=await studio.snapshot();
  const applied=await studio.approveAgent({expectedVersion:first.version,positive:"runtime-test"},undefined);
  expect((await studio.changes(first.version))?.origin).toBe("agent");
  expect(applied.negative).toBe(first.negative);
  const reverted=await studio.undo(applied.version,applied.undoVersion!);
  expect(reverted.positive).toBe(first.positive);
  const manual=await studio.patch({expectedVersion:reverted.version,positive:"manual"});
  const undo=await studio.approveAgent({expectedVersion:manual.version},manual.undoVersion!);
  expect(undo.positive).toBe(first.positive);
  expect((await studio.changes(manual.version))?.origin).toBe("agent");
});
import { change, edit, openEditor, receive, resolve, saved } from "./src/editor";
import { estimateCostDetails, getBackendRules, parsePromptTokens, parseWeightInput, updatePromptTokenWeight } from "./src/novelai";

import { offerSummary, freezeEdit, needsGenerationReview, retainPrompt, type LiveOptions } from "./src/liveGeneration";

test("switching away from saved text does not create a draft or clear other edits", () => {
  const cache = new Map<string, {positive:string; negative:string}>();
  const unsaved = new Set<string>();
  const savedText = {positive:"1.30::artist:ciloranko::, fog", negative:"low quality"};
  retainPrompt(cache, unsaved, "nai", true, savedText);
  retainPrompt(cache, unsaved, "gpt", false, {positive:"", negative:""});
  expect(cache.get("nai")).toEqual(savedText);
  expect(unsaved.size).toBe(0);
  retainPrompt(cache, unsaved, "gpt", false, {positive:"draft", negative:""});
  retainPrompt(cache, unsaved, "nai", true, savedText);
  expect([...unsaved]).toEqual(["gpt"]);
});

const initial = openEditor({ version: "9007199254740993", positive: "a", negative: "b" });

test("disjoint edits preserve the other field and exact revision", () => {
  const local = edit(initial, "positive", "mine");
  const remote = receive(local, { version: "9007199254740994", positive: "a", negative: "new" });
  expect(remote.text).toEqual({ positive: "mine", negative: "new" });
  expect(change(remote)).toEqual({ expectedVersion: "9007199254740994", positive: "mine" });
});

test("conflicts survive reconnect, require an explicit decision and allow clearing a field", () => {
  const mine = edit(initial, "positive", "");
  const remote = { version: "2", positive: "different", negative: "b" };
  const conflict = receive(mine, remote, true);
  expect(change(conflict)).toBe(null);
  expect(receive(conflict, remote).conflicts).toEqual(["positive"]);
  expect(change(resolve(conflict, "positive", "mine"))).toEqual({ expectedVersion: "2", positive: "" });
  expect(resolve(conflict, "positive", "theirs").text.positive).toBe("different");
});

test("a late save acknowledgment never replaces a newer keystroke", () => {
  const ack = saved(initial, { version: "3", positive: "typed then reverted", negative: "b" });
  expect(change(ack)).toEqual({ expectedVersion: "3", positive: "a" });
});

test("3-gateway rules, Langbai points, and prompt token weight roundtrip stay aligned", () => {
  const langbaiV5Med = getBackendRules("langbai", "v5_full", "medium", "t2i");
  expect(langbaiV5Med.maxSamples).toBe(1);
  expect(langbaiV5Med.maxSteps).toBe(14);
  expect(langbaiV5Med.allowPreciseRef).toBe(false);
  expect(langbaiV5Med.allowVibe).toBe(false);

  const yesV5 = getBackendRules("yesnai", "v5_full", "high", "t2i");
  expect(yesV5.maxSamples).toBe(1);
  expect(yesV5.maxSteps).toBe(28);
  expect(yesV5.allowEdits).toBe(false);

  const cost = estimateCostDetails({
    gateway: "langbai", model: "v5_full", effort: "high", op: "t2i", ratio: "832x1216",
    steps: 28, samples: 1, refMode: "precise", preciseCount: 2, vibeCount: 0,
  });
  expect(cost.text).toBe("Langbai 约 155 点");

  const mixed=parsePromptTokens(" 🎨， 0.80::Artist:雪山🌄::, 手绘");
  expect(mixed[1].label).toBe("雪山🌄");
  expect(mixed[1].raw).toBe("0.80::Artist:雪山🌄::");
  expect(mixed[2].core).toBe("手绘");
  expect(updatePromptTokenWeight("🎨， 0.70::artist:雪::",1,0.95)).toBe("🎨， 0.95::artist:雪::");
  const tokens = parsePromptTokens("1.15::artist:ask_(askzy)::, 1girl");
  expect(tokens[0].isArtist).toBe(true);
  expect(tokens[0].label).toBe("ask_(askzy)");
  expect(updatePromptTokenWeight("1.15::artist:ask_(askzy)::, 1girl", 1, 1.25)).toBe("1.15::artist:ask_(askzy)::, 1.25::1girl::");
});

test("weight changes preserve adjacent text and accept hundredths and signed values", () => {
  const raw = " 1.234::sky::，  artist:a,\n  artist:a  , fog";
  const changed = updatePromptTokenWeight(raw, 2, 0.71);
  expect(changed).toBe(" 1.234::sky::，  artist:a,\n  0.71::artist:a::  , fog");
  expect(updatePromptTokenWeight(changed, 2, 1)).toBe(raw);
  for (const weight of [-3, -0.37, 0, 0.01, 0.49, 0.99, 1.01, 1.81, 2, 2.65, 3]) {
    expect(parsePromptTokens(updatePromptTokenWeight(raw, 1, weight))[1].weight).toBe(weight);
  }
  expect(updatePromptTokenWeight(raw, 1, NaN)).toBe(raw);
  expect(parseWeightInput(" .73 ")).toBe(0.73);
  expect(parseWeightInput("-1.04")).toBe(-1.04);
  for (const invalid of ["", "-", "1.234", "1x", "3.01", "-4", "NaN"]) {
    expect(parseWeightInput(invalid)).toBe(null);
  }
});

test("artist weight popover steps, drags, accepts exact values and resets", async () => {
  const app = await open("./tests/Harness.tsx", { width: 1240, height: 760, platform: "windows" });
  await app.waitUntil(() => app.enabled("positive"));
  await app.clear("positive");
  await app.type("positive", "0.70::artist:ciloranko::, fog");
  await app.press("label:调整词条 ciloranko 权重");
  await app.press("label:增加权重 0.01");
  expect(app.value("positive")).toBe("0.71::artist:ciloranko::, fog");
  await app.drag("label:提示词权重", { x: 160 });
  expect(app.value("positive")).toBe("2.00::artist:ciloranko::, fog");
  // Reverse immediately on the same control, then keep dragging after autosave.
  await app.drag("label:提示词权重", { x: -135 });
  const low = Number(app.value("weight-value"));
  expect(low > 0 && low < 1).toBe(true);
  expect(app.value("positive")).toBe(`${low.toFixed(2)}::artist:ciloranko::, fog`);
  await app.wait(500);
  await app.drag("label:提示词权重", { x: 180 });
  expect(app.value("positive")).toBe("2.00::artist:ciloranko::, fog");
  await app.clear("weight-value");
  await app.type("weight-value", "3.01");
  await app.submit("weight-value");
  expect(app.value("weight-value")).toBe("2.00");
  expect(app.value("positive")).toBe("2.00::artist:ciloranko::, fog");
  await app.clear("weight-value");
  await app.type("weight-value", "0.43");
  await app.submit("weight-value");
  expect(app.value("positive")).toBe("0.43::artist:ciloranko::, fog");
  await app.press("label:设为 1.00 倍");
  expect(app.value("positive")).toBe("artist:ciloranko, fog");
});

test("native GUI autosave → offline Agent reads → prompt refresh in right glass inspector", async () => {
  const app = await open("./tests/Harness.tsx", { width: 1240, height: 760, platform: "windows" });
  await app.waitUntil(() => app.enabled("negative"));
  const positive = app.layout("positive-panel")!;
  const negative = app.layout("negative-panel")!;
  // Both prompt cards stack vertically inside the single right-hand Liquid Glass inspector.
  expect(positive.x > 600 && positive.y < negative.y).toBe(true);
  await app.type("negative", "雾");
  await app.waitUntil(() => app.value("positive") === "雪山");
  expect(app.value("negative")).toBe("雾");
  expect(app.enabled("label:撤销最近的提示词修改")).toBe(true);
});

test("headless IME marks block refresh and workspace tabs stay guarded", async () => {
  const app = await open("./tests/Harness.tsx", { width: 820, height: 760, platform: "windows" });
  await app.waitUntil(() => app.enabled("negative"));
  expect(app.layout("positive-panel")!.y < app.layout("negative-panel")!.y).toBe(true);
  const value = app.value("positive");
  await app.compose("positive", "xue");
  await app.wait(460);
  expect(app.enabled("label:漫画")).toBe(false);
  expect(app.value("positive")).toBe(value);
  await app.compose("positive", "");
  expect(app.enabled("label:漫画")).toBe(true);
});

test("explicit sample command uses the saved manual revision, never a composing or dirty edit", async () => {
  const app = await open("./tests/Harness.tsx", { width: 1240, height: 760, platform: "windows" });
  await app.waitUntil(() => app.enabled("negative"));
  expect(app.shows("text:离线测试 · 退出清空")).toBe(true);
  expect(app.enabled("label:套用参数")).toBe(true);
  await app.type("negative", "雾");
  await app.waitUntil(() => app.value("positive") === "雪山");
  expect(app.shows("label:离线测试色卡 · v2")).toBe(false);
  await app.compose("positive", "mu");
  expect(app.enabled("label:生成测试色卡")).toBe(false);
  await app.keyboard.press("mod+shift+g");
  await app.compose("positive", "");
  await app.type("positive", "暮色");
  expect(app.enabled("label:生成测试色卡")).toBe(false);
  await app.keyboard.press("mod+shift+g");
  await app.waitUntil(() => app.enabled("label:生成测试色卡"));
  expect(app.shows("label:离线测试色卡 · v2")).toBe(false);
  await app.keyboard.press("mod+shift+g");
  await app.waitFor("label:离线测试色卡 · v3");
  const preview = app.layout("output-preview")!;
  expect(!preview.hidden && preview.width > 0 && preview.height > 0).toBe(true);
  expect(app.shows("text:此图无可套用参数")).toBe(true);
  expect(app.enabled("label:套用参数")).toBe(false);
  expect(app.value("positive")).toBe("雪山暮色");
  expect(app.value("negative")).toBe("雾");
  expect(app.enabled("label:撤销最近的提示词修改")).toBe(true);
  await app.press("label:属性");
  await app.waitFor("label:套用此图参数到工作台");
  expect(app.enabled("label:套用此图参数到工作台")).toBe(false);
  expect(app.shows("text:39481024")).toBe(false);
});

const optionFixture: LiveOptions = {
  provider:"novelai", model:"nai-diffusion-4-5-full", expectedVersion:"9007199254740993",
  positive:"雪山", negative:"watermark", size:"1024x1024", quality:"high", aspectRatio:"3:2",
  imageSize:"2K", outputFormat:"webp", steps:28,guidance:5.5,seed:"0",sampler:"k_euler_ancestral",
  noiseSchedule:"karras",characters:[],assets:[],
};
test("GPT resolution presets, history, follow and wire sizes respect provider limits", () => {
  for (const ratio of ratios) for (const tier of tiers) {
    const output = resolveSize({ ...fromSize(), ratio, tier });
    expect(sizeIssue(output.size)).toBe("");
    expect(resolveSize(fromSize(output.size)).size).toBe(output.size);
    const [w,h] = output.size.split("x").map(Number);
    const [a,b] = ratio.split(":").map(Number);
    expect(w*b).toBe(h*a);
  }
  const follow = { ...fromSize(), mode: "跟随参考图" as const, tier: "超清" as const };
  expect(resolveSize(follow).size).toBe("");
  expect(resolveSize(follow,{width:400,height:100}).size).toBe("");
  const landscape = {width:1600,height:900};
  expect(resolveSize(follow,landscape).size).toBe("3840x2160");
  expect(resolveSize(swapSize(follow),landscape).size).toBe("2160x3840");
  for (const width of [400,500,832,900,1216,3000,3599,3600]) {
    const result = resolveSize(follow,{width,height:1200});
    expect(result.error).toBe("");
    const [w,h] = result.size.split("x").map(Number);
    expect(Math.abs(w/h*1200/width-1)<0.015).toBe(true);
  }
  for (const size of ["0x0","1024x","1025x1024","512x512","4096x2048","3840x3840","3840x1024"]) {
    expect(!!sizeIssue(size)).toBe(true);
  }
  const opt = {...optionFixture,provider:"gpt_image" as const,model:"gpt-image-2.6-flare"};
  const edit = freezeEdit({...opt,size:"3840x2160",assets:["ref"]},"hi");
  expect(edit.width).toBe(3840);
  expect(edit.height).toBe(2160);
  expect(edit.inputAssetIds).toEqual(["ref"]);
  expect(freezeEdit({...opt,size:"auto"},"auto").width).toBe(undefined);
  let blocked = false;
  try { freezeEdit({...opt,size:"1920x1080"},"invalid"); } catch { blocked = true; }
  expect(blocked).toBe(true);
});

test("GPT custom dimensions validate, swap and follow without implicit canvas inputs",async()=>{
  const app=await open("./tests/InspectorHarness.tsx",{width:1240,height:840,platform:"windows"});
  await app.waitUntil(()=>app.enabled("label:GPT Image"));
  await app.press("label:GPT Image");
  await app.press("label:参数");
  await app.press("label:16:9");
  await app.press("label:超清");
  await app.waitFor("text:输出 3840×2160 px");
  await app.press("label:自定义");
  await app.clear("gpt-width");
  await app.type("gpt-width","2049");
  expect(app.value("gpt-width")).toBe("2049");
  await app.waitFor("text:宽和高都须为 16 的倍数");
  await app.clear("gpt-width");
  await app.type("gpt-width","2048");
  expect(app.value("gpt-width")).toBe("2048");
  expect(app.value("gpt-height")).toBe("2160");
  await app.waitFor("text:输出 2048×2160 px");
  await app.press("label:互换宽高");
  expect(app.value("gpt-width")).toBe("2160");
  expect(app.value("gpt-height")).toBe("2048");
  await app.waitFor("text:输出 2160×2048 px");
  await app.press("label:跟随参考图");
  await app.waitFor("text:请先添加参考图");
  await app.press("label:自定义");
  await app.clear("gpt-height");
  await app.type("gpt-height","1440");
  await app.waitFor("text:输出 2160×1440 px");
});

test("agent image review cannot inherit manual automatic sending", () => {
  expect(needsGenerationReview(true, false)).toBe(true);
  expect(needsGenerationReview(true, true)).toBe(true);
  expect(needsGenerationReview(false, false)).toBe(false);
  expect(needsGenerationReview(false, undefined)).toBe(true);
});

test("image request freeze sends only the explicitly selected service's wire fields", () => {
  const nai=freezeEdit(optionFixture,"op-1");
  expect(nai.seed).toBe(0);
  expect(nai.quality).toBe(undefined);
  expect(nai.inputAssetIds).toBe(undefined);
  const gpt=freezeEdit({...optionFixture,provider:"gpt_image",model:"gpt-image-2.6-flare"},"op-2");
  expect(gpt.positive).toBe("雪山");
  expect(gpt.negative).toBe(undefined);
  expect(gpt.guidance).toBe(undefined);
  expect(gpt.seed).toBe(undefined);
  expect(gpt.outputFormat).toBe("webp");
  const assets=["image-7"];
  const google=freezeEdit({...optionFixture,provider:"gemini",model:"gemini-2.5-flash-image",assets},"op-3");
  assets.push("image-8");
  expect(google.inputAssetIds).toEqual(["image-7"]);
  expect(google.imageSize).toBe(undefined);
  expect(google.aspectRatio).toBe("3:2");
  expect(google.outputFormat).toBe(undefined);
  expect(google.width).toBe(undefined);
});
test("manual image confirmation is opt-in and survives settings reopen",async()=>{
  const app=await open("./tests/InspectorHarness.tsx",{width:1240,height:860,platform:"windows"});
  await app.waitFor("positive");
  await app.press("label:设置");
  await app.press("label:生成与存储");
  await app.waitFor("data-destination");
  await app.press("label:生成前确认");
  await app.waitFor("text:已开启生成前确认");
  await app.press("label:返回工作台");
  await app.waitFor("label:核对并生成");
  await app.press("label:设置");
  await app.press("label:生成与存储");
  await app.waitFor("data-destination");
  await app.press("label:生成前确认");
  await app.waitFor("text:已开启一键生成");
  await app.press("label:返回工作台");
  await app.waitFor("label:生成图像");
});

import {scopeRanks,searchWorks,weights,total,type Entry,type Call} from "./src/activity";
test("indexed style search respects visibility, unique works and repeated weights",()=>{
  const artist=(name:string,weight:number)=>({name,weight,raw:name});
  const entries:Entry[]=[
    [artist("chen bin",0.8),artist("ciloranko",0.7),artist("chen bin",1)],
    [artist("ciloranko",1),artist("chen bin",0.8)]
  ].map((artists,i)=>({call:{artists} as Call,work:{id:String(i),mark:null}}));
  const rows=scopeRanks([["chen bin",[0,1]],["ciloranko",[0,1]]],null);
  expect(searchWorks(entries,rows,null,"c").length).toBe(2);
  const mask=new Uint8Array([0,1]);
  expect(scopeRanks(rows,mask)[0][1][0]).toBe(1);
  expect(searchWorks(entries,rows,mask,"chen")[0].work.id).toBe("1");
  expect(searchWorks(entries,rows,null,"absent").length).toBe(0);
  expect(weights(entries,"chen bin")[0][1]).toBe(2);
  expect(total(["9999999999999999","1"])).toBe("10000000000000000");
});

test("activity center has no invented data, supports dates and returns to the original tab",async()=>{
  const app=await open("./tests/InspectorHarness.tsx",{width:1000,height:680,platform:"windows"});
  await app.waitFor("positive");
  await app.press("label:参数");
  await app.press("label:调用中心");
  await app.waitFor("text:暂无生图记录");
  await app.press("label:画风统计");
  await app.waitFor("text:没有符合条件的作品");
  await app.press("label:组合");
  await app.type("artist-query","chen");
  await app.keyboard.press("backspace");
  expect(app.value("artist-query")).toBe("che");
  await app.press("label:近 7 天");
  await app.press("label:费用分析");
  await app.waitFor("text:暂无费用记录");
  await app.press("label:Agent 记录");
  await app.press("label:自定义");
  await app.waitFor("label:开始日期");
  await app.press("label:返回工作台");
  await app.waitFor("text:Steps");
});

test("image confirmation compares the same destination and reservation on dispatch", () => {
  for (const label of ["NovelAI 官方", "novelai 中转 · https://relay.invalid/native"]) {
    const offer = {label, message:"预留 20 积分"};
    const confirmed = offerSummary(offer);
    expect(confirmed).toBe(label + " · 预留 20 积分");
    expect(offerSummary({...offer})).toBe(confirmed);
    expect(offerSummary({...offer,label:"other"}) === confirmed).toBe(false);
    expect(offerSummary({...offer,message:"预留 30 积分"}) === confirmed).toBe(false);
  }
});

test("unsupported NAI references and malformed seeds stop before submission", () => {
  for (const options of [{...optionFixture,assets:["image-7"]},{...optionFixture,seed:"1.8"},{...optionFixture,seed:"4294967296"}]) {
    let blocked=false;
    try {freezeEdit(options,"unused");} catch {blocked=true;}
    expect(blocked).toBe(true);
  }
});

test("compact Flow keeps drafts and recovery reachable without idle controls", async () => {
  const app = await open("./tests/InspectorHarness.tsx", { width: 980, height: 588, platform: "windows" });
  await app.waitUntil(() => app.enabled("label:Nano Banana"));
  await app.press("label:Nano Banana");
  await app.waitFor("flow-start");
  await app.waitFor("label:从图库选图");
  expect(app.shows("label:加入当前画布图片")).toBe(false);
  expect(app.shows("label:适应窗口")).toBe(false);
  expect(app.shows("label:检查本地待保存项")).toBe(false);
  await app.type("model-draft-positive", "silver reeds");
  await app.press("label:属性");
  await app.waitFor("label:检查本地待保存项");
  await app.press("label:检查本地待保存项");
  await app.waitFor("text:没有待恢复的暂存原图");
  expect(app.value("model-draft-positive")).toBe("silver reeds");
  await app.press("label:属性");
  await app.press("label:GPT Image");
  await app.waitFor("flow-start");
  expect(app.shows("label:生成图像")).toBe(true);
  await app.press("label:Nano Banana");
  expect(app.value("model-draft-positive")).toBe("silver reeds");
});

test("Flow restores properties after leaving the Banana layer editor", async () => {
  const app = await open("./tests/InspectorHarness.tsx", { width: 980, height: 588, platform: "windows" });
  await app.waitUntil(() => app.enabled("label:Nano Banana"));
  await app.press("label:Nano Banana");
  await app.press("label:属性");
  await app.waitFor("text:图像属性");
  await app.press("label:Banana 3 分层编辑");
  await app.waitFor("label:返回插画");
  expect(app.shows("text:图像属性")).toBe(false);
  await app.press("label:返回插画");
  await app.waitFor("text:图像属性");
  await app.press("label:GPT Image");
  expect(app.shows("label:Banana 3 分层编辑")).toBe(false);
});

test("parameter popover stays open across model and size changes in Flow composer", async () => {
  const app = await open("./tests/InspectorHarness.tsx", { width: 1240, height: 860, platform: "windows" });
  await app.waitUntil(() => app.enabled("label:Nano Banana"));
  await app.press("label:Nano Banana");
  await app.waitFor("flow-composer");
  await app.press("label:参数");
  await app.press("label:gemini-nano-banana-3");
  await app.waitFor("label:4K");
  await app.press("label:4K");
  await app.press("label:16:9");
  expect(app.shows("text:官方模型 ID")).toBe(true);
  await app.press("label:gemini-2.5-flash-image");
  expect(app.shows("text:画幅比例")).toBe(true);
  expect(app.shows("label:4K")).toBe(false);
  await app.press("label:GPT Image");
  await app.waitFor("text:输出格式");
  await app.waitFor("model-draft-positive");
});

test("NovelAI Steps accepts reverse drags from both ends and retains per-model values", async () => {
  const app = await open("./tests/InspectorHarness.tsx", {width:1240, height:860, platform:"windows"});
  await app.waitUntil(() => app.enabled("label:Nano Banana"));
  await app.press("label:参数");
  const steps = "label:Steps";
  await app.waitFor(steps);
  expect(app.shows("text:28")).toBe(true);
  await app.drag(steps, {x:320});
  expect(app.shows("text:50")).toBe(true);
  await app.drag(steps, {x:-320});
  expect(app.shows("text:1")).toBe(true);
  const left = app.layout(steps)!.x;
  await app.drag(steps, {x:110});
  const middle = app.layout(steps)!.x;
  expect(middle > left + 100 && middle < left + 120).toBe(true);
  await app.press("label:nai-diffusion-4-5-curated");
  expect(app.shows("text:28")).toBe(true);
  await app.press("label:nai-diffusion-4-5-full");
  expect(app.layout(steps)!.x).toBe(middle);
});

test("theme modal and standalone API settings are strictly separated and persist encrypted config", async () => {
  const app = await open("./tests/InspectorHarness.tsx", {width:1240, height:820, platform:"windows"});
  await app.waitUntil(() => app.enabled("label:Nano Banana"));

  // Theme modal only manages appearance, never API settings.
  await app.press("label:主题");
  await app.waitFor("text:外观与主题");
  expect(app.shows("text:57色 · 薰衣草")).toBe(true);
  expect(app.shows("text:API Key")).toBe(false);
  expect(app.shows("text:NovelAI 渠道资料")).toBe(false);
  await app.press("label:关闭");

  // Select Nano Banana, then open standalone Settings page — defaults to Nano Banana without changing workspace state.
  await app.press("label:Nano Banana");
  await app.press("label:设置");
  await app.waitFor("text:配置设置");
  await app.waitFor("text:generativelanguage.googleapis.com");
  expect(app.shows("text:界面主题")).toBe(false);
  expect(app.shows("text:NovelAI 渠道资料")).toBe(false);

  // Switch across providers and save NovelAI credentials + account + budget in isolated scratch storage.
  await app.press("label:配置 NovelAI");
  await app.waitFor("text:image.novelai.net");
  await app.type("api-key-input", "pst-test-secret-key-12345");
  await app.type("api-account-input", "acct-test");
  await app.type("api-max-cost-input", "20");
  await app.type("api-budget-input", "500");
  await app.press("label:保存配置");
  await app.waitFor("text:已保存 NovelAI 配置（即时生效）");
  expect(app.value("api-key-input")).toBe("");
  expect(app.shows("text:已本机加密保存（DPAPI）") || app.shows("text:已暂存当前会话内存")).toBe(true);

  // Switch to GPT Image and Chat API tabs.
  await app.press("label:配置 GPT Image");
  await app.waitFor("text:api.openai.com");
  await app.press("label:配置对话模型 API");
  await app.waitFor("text:OpenAI 兼容 HTTPS Chat Completions 接口");
  await app.type("chat-base-url-input", "https://api.openai.com/v1");
  await app.type("chat-model-input", "gpt-4.1-mini");
  await app.type("chat-key-input", "sk-test-chat-key-67890");
  await app.press("label:保存配置");
  await app.waitFor("text:已保存对话模型配置（不会自动联网）");
  expect(app.value("chat-key-input")).toBe("");

  // Close settings, return to Nano Banana draft unchanged, reopen and verify NovelAI config persisted and can be cleared.
  await app.press("label:返回工作台");
  await app.waitFor("model-draft-positive");
  await app.press("label:设置");
  await app.press("label:配置 NovelAI");
  await app.waitFor("text:image.novelai.net");
  expect(app.value("api-account-input")).toBe("acct-test");
  expect(app.value("api-max-cost-input")).toBe("20");
  expect(app.value("api-budget-input")).toBe("500");
  await app.press("label:清除本机保存");
  await app.waitFor("text:已清除 NovelAI 本机保存的配置与密钥");
  expect(app.value("api-account-input")).toBe("");
});

test("API drafts stay with each service and saving refreshes the workbench", async () => {
  const app = await open("./tests/InspectorHarness.tsx", {width:1240, height:860, platform:"windows"});
  await app.waitUntil(() => app.enabled("label:Nano Banana"));
  await app.press("label:设置");
  await app.waitFor("api-account-input");
  await app.type("api-account-input", "fixture");
  await app.type("api-max-cost-input", "25");
  await app.type("api-budget-input", "100");
  await app.type("api-key-input", "temporary-test-key");
  await app.press("label:配置 GPT Image");
  expect(app.value("api-key-input")).toBe("");
  const previousBudget = app.value("api-budget-input");
  await app.clear("api-budget-input");
  await app.type("api-budget-input", "900");
  await app.press("label:配置对话模型 API");
  await app.type("chat-model-input", "test-model");
  await app.press("label:配置 GPT Image");
  expect(app.value("api-budget-input")).toBe("900");
  await app.press("label:配置对话模型 API");
  expect(app.value("chat-model-input")).toBe("test-model");
  await app.press("label:配置 NovelAI");
  expect(app.value("api-key-input")).toBe("");
  expect(app.value("api-account-input")).toBe("fixture");
  expect(app.value("api-max-cost-input")).toBe("25");
  expect(app.value("api-budget-input")).toBe("100");
  await app.type("api-key-input", "pst-synthetic-test-key-123");
  await app.press("label:保存配置");
  await app.waitFor("text:已保存 NovelAI 配置（即时生效）");
  await app.press("label:返回工作台");
  await app.waitFor("positive");
  expect(app.shows("label:去设置")).toBe(false);
  await app.press("label:设置");
  await app.waitFor("api-account-input");
  expect(app.value("api-account-input")).toBe("fixture");
  await app.press("label:配置 GPT Image");
  expect(app.value("api-budget-input")).toBe(previousBudget);
});

test("API settings navigation and input stay reachable in a narrow window", async () => {
  const app = await open("./tests/InspectorHarness.tsx", {width:620, height:560, platform:"windows"});
  await app.waitUntil(() => app.enabled("label:Nano Banana"));
  await app.press("label:设置");
  await app.waitFor("api-account-input");
  await app.press("label:配置 Nano Banana");
  await app.waitFor("text:generativelanguage.googleapis.com");
  const input = app.layout("api-key-input")!;
  expect(input.width > 180 && input.x + input.width <= 620).toBe(true);
  await app.press("label:配置对话模型 API");
  await app.waitFor("chat-base-url-input");
  await app.press("label:返回工作台");
  await app.waitFor("positive");
});

test("read-only API checks page, filter, clear stale results and fill chat drafts", async () => {
  const app = await open("./tests/ApiProbeHarness.tsx",{width:1200,height:820,platform:"windows"});
  await app.waitUntil(() => app.enabled("label:测试连接"));
  await app.press("label:测试连接");
  await app.waitFor("text:连接成功 · 24 ms");
  await app.press("label:获取模型");
  await app.waitFor("text:gpt-image-2.6-flare");
  await app.press("label:下一页");
  await app.waitFor("text:last-model");
  await app.type("api-model-filter","flare");
  await app.waitFor("text:gpt-image-2.6-flare");
  expect(app.shows("text:last-model")).toBe(false);
  await app.type("image-base-url","https://relay.invalid");
  expect(app.shows("api-model-filter")).toBe(false);
  await app.press("label:配置对话模型 API");
  await app.press("label:获取模型");
  await app.waitFor("label:demo-chat");
  await app.press("label:demo-chat");
  expect(app.value("chat-model-input")).toBe("demo-chat");
  await app.type("chat-key-input","draft-only");
  await app.type("chat-base-url-input","https://chat.invalid");
  expect(app.value("chat-key-input")).toBe("");
});

test("relay drafts stay separate and changing destinations clears unsaved keys", async () => {
  const app = await open("./tests/InspectorHarness.tsx", {width:1240,height:860,platform:"windows"});
  await app.waitUntil(() => app.enabled("label:Nano Banana"));
  await app.press("label:设置");
  await app.waitFor("image-base-url");
  await app.type("api-key-input","synthetic-test-only");
  await app.type("image-base-url","https://relay.invalid");
  expect(app.value("api-key-input")).toBe("");
  await app.press("label:配置 Nano Banana");
  expect(app.value("image-base-url")).toBe("");
  await app.press("label:配置 NovelAI");
  expect(app.value("image-base-url")).toBe("https://relay.invalid");
});

test("detached illustration agent opens and Flow reference slots reject missing files", async () => {
  const app = await open("./tests/InspectorHarness.tsx", {width:1240,height:840,platform:"windows"});
  await app.waitUntil(() => app.enabled("label:Nano Banana"));
  await app.press("label:Nano Banana");
  await app.waitFor("flow-composer");
  await app.waitFor("reference-slot-0");
  expect(app.shows("reference-slot-1")).toBe(true);
  expect(app.enabled("label:选择图一")).toBe(true);
  expect(app.enabled("label:选择图二")).toBe(true);
  await app.dropFiles("reference-slot-0", ["file:///missing-huige-test-xyz.png"]);
  await app.waitFor("text:已添加 0 张，跳过 1 张。请检查数量、格式和大小。");
  await app.press("label:创作助手");
  await app.waitFor("agent-task");
  expect(app.shows("label:配置对话接口")).toBe(false);
  expect(app.shows("text:发送任务后，助手可读取当前提示词")).toBe(false);
  expect(app.layout("agent-composer")!.y > app.layout("agent-stream")!.y).toBe(true);
  await app.press("label:优化光影与氛围");
  expect(app.value("agent-task")).toBe("帮我优化当前画面的光影与氛围");
  await app.press("label:发送任务");
  await app.waitFor("text:尚未配置对话模型，请先在顶栏「设置」中配置");
  expect(app.value("agent-task")).toBe("帮我优化当前画面的光影与氛围");
  await app.clear("agent-task");
  await app.type("agent-task","建议几种光线");
  await app.press("label:返回工作栏");
  await app.waitFor("reference-slot-0");
  await app.press("label:创作助手");
  expect(app.value("agent-task")).toBe("建议几种光线");
  await app.press("label:新对话");
  expect(app.value("agent-task")).toBe("");
});

test("style presets appear on navigation and ignore interrupted searches", async () => {
  const app = await open("./tests/InspectorHarness.tsx", {width:1240, height:820, platform:"windows"});
  await app.waitUntil(() => app.enabled("label:Nano Banana"));
  const first = "artist:betanonbeet, artist:yoneyama mai";
  const older = "1.1::artist:au (d elete) ::, 0.6::artist:96yottea ::";
  await app.press("label:风格实验室");
  expect(app.shows("text:" + first)).toBe(true);
  await app.press("label:下一页");
  expect(app.shows("text:2::artist:ter (otokoter) ::, 1::artist:healthyman ::")).toBe(true);
  await app.press("label:上一页");
  expect(app.shows("text:" + first)).toBe(true);
  await app.press("label:NovelAI 4.5");
  expect(app.shows("text:" + older)).toBe(true);
  await app.press("label:全部");
  expect(app.shows("text:" + older)).toBe(true);
  await app.type("label:筛选", "no_match_fixture");
  await app.clear("label:筛选");
  await app.press("label:NovelAI 5");
  await app.wait(120);
  expect(app.shows("text:" + first)).toBe(true);
  await app.type("label:筛选", "no_match_fixture");
  await app.waitFor("text:没有匹配的内容");
  await app.clear("label:筛选");
  await app.press("label:刷新");
  expect(app.shows("text:" + first)).toBe(true);
  await app.press("label:套用到插画 >> nth=0");
  await app.waitFor("positive");
  expect(app.value("positive")!.includes(first)).toBe(true);
});

test("Banana layer workspace opens independently and rejects unconfigured calls", async () => {
  const app = await open("./tests/InspectorHarness.tsx", {width:1180,height:740,platform:"windows"});
  await app.waitUntil(() => app.enabled("label:Nano Banana"));
  await app.press("label:Nano Banana");
  await app.press("label:Banana 3 分层编辑");
  await app.waitFor("layer-drop");
  await app.waitUntil(()=>app.enabled("label:返回插画"));
  expect(app.enabled("label:自动拆层")).toBe(false);
  expect(app.enabled("label:编辑选中层")).toBe(false);
  await app.press("label:返回插画");
  await app.waitFor("model-draft-positive");
});
