import { cleanup, computed, effect, Image, keymap, Overlay, Scroll, signal, Text, untracked, View } from "nsh";
import { Button, Input } from "nsh/base";
import { Window } from "nsh/desktop";
import { Studio, type ApiSettingsSnapshot, type Card, type LiveImageEdit, type LiveImageHistory } from "huige-native";
import { placeReference, type Reference } from "./references";
import { fromSize, ratios, resolveSize, swapSize, tiers, type Resolution } from "./gptResolution";
import { createCanvasPreview } from "./CanvasPreview";
import compare from "../icons/compare.svg";
import gallery from "../icons/gallery.svg";
import undo from "../icons/undo.svg";
import {
  Action,
  CapsuleSlider,
  glassIslandStyle,
  hintTooltip,
  inputFieldStyle,
  IosSwitch,
  LAYOUT,
  panelStyle,
  row,
  sectionTitleStyle,
  Segmented,
  StatusBadge,
  THEMES,
  type ThemeId,
  type ThemePalette,
} from "./ui";
import { Catalog, type Section } from "./Shelf";
import { ArtSwatch, sampleWorks, type ArtVariant, type DemoArtwork } from "./sampleArtwork";
import { CallCenter } from "./CallCenter";
import { ApiSettings, type SettingsSection } from "./ApiSettings";
import { ComicWorkspace } from "./ComicWorkspace";
import { offerSummary, freezeEdit, needsGenerationReview, retainPrompt, liveModels, serviceNames, type Service } from "./liveGeneration";
import { Banana } from "./Banana";
import { session } from "./session";
import { type Field, fields } from "./editor";
import {
  appendPromptTag,
  deletePromptToken,
  estimateCostDetails,
  formatPromptToken,
  GATEWAY_PROFILES,
  getBackendRules,
  getEffectivePayloadSummary,
  isV5Model,
  MODEL_LABELS,
  parsePromptTokens,
  parseWeightInput,
  roundWeight,
  WEIGHT_LIMIT,
  WEIGHT_STEP,
  type AspectRatioId,
  type NovelAiEffort,
  type NovelAiGateway,
  type NovelAiModel,
  type NovelAiOperation,
  type RefKind,
  type RefMode,
} from "./novelai";

const labels = { positive: "正向提示词", negative: "负向提示词" };

type InspectorTab = "prompt" | "refs" | "params" | "props";


interface CharacterEntry {
  id: string;
  positive: string;
  negative: string;
  customPos: boolean;
  gx: number;
  gy: number;
}

interface PreciseRefEntry {
  id: string;
  name: string;
  variant: ArtVariant;
  kind: RefKind;
  strength: number;
  fidelity: number;
  preferSameOutfit: boolean;
  enabled: boolean;
}

interface VibeRefEntry {
  id: string;
  name: string;
  variant: ArtVariant;
  strength: number;
  infoExtracted: number;
  enabled: boolean;
}

const QUICK_TAGS = [
  { en: "backlighting", zh: "逆光", cat: "general" },
  { en: "wind lift", zh: "风吹衣摆", cat: "general" },
  { en: "artist:vofan", zh: "VOFAN（光影）", cat: "artist" },
  { en: "school cardigan", zh: "针织开衫", cat: "character" },
  { en: "dappled sunlight", zh: "斑驳阳光", cat: "general" },
  { en: "looking afar", zh: "远望", cat: "character" },
  { en: "rim light", zh: "轮廓光", cat: "general" },
  { en: "artist:wlop", zh: "WLOP（厚涂）", cat: "artist" },
] as const;

const DIRECTOR_TOOLS = [
  { title: "去背景", sub: "Remove BG" },
  { title: "提取线稿", sub: "Line Art" },
  { title: "转草图", sub: "Sketch" },
  { title: "智能上色", sub: "Colorize" },
  { title: "表情微调", sub: "Emotion" },
  { title: "去杂物", sub: "Declutter" },
] as const;

export function Workbench(props: { studio: Studio; sample?: boolean }) {
  const editor = session(props.studio);

  // Workspace & Chrome state
  const layersOpen=signal(false), layerBusy=signal(false);
  const section = signal<Section>("illustration");
  const themeId = signal<ThemeId>("apple");
  const inspectorTab = signal<InspectorTab>("prompt");
  const assistantOpen = signal(false);
  const themeOpen = signal(false);
  const centerOpen = signal(false);
  const settingsOpen = signal(false);
  const settingsSection = signal<SettingsSection>(props.sample ? "compat" : "novelai");
  const apiSnapshot = signal<ApiSettingsSnapshot | null>(null);
  const directorOpen = signal(false);
  const flowParamsOpen = signal(false);
  const foldedPreview = signal<Card | null>(null);
  const flowPropsOpen = signal(false);
  const compareOpen = signal(false);
  const image = signal<Card | null>(null);
  const canvas = createCanvasPreview(props.studio, () => image()?.assetId);
  const zoom = canvas.percent;
  const brief = signal("");
  const drafting = signal(false);
  const writerModel = signal<"novelai" | "anima">("novelai");
  const confirmClose = signal(false);
  const comicDirty = signal(false);
  const toast = signal("");

  const service = signal<Service>("novelai");
  const selectedModels = signal<Record<Service,string>>({novelai:liveModels.novelai[0], gpt_image:liveModels.gpt_image[0], gemini:liveModels.gemini[0]});
  const selectedModel = () => selectedModels()[service()];
  const boundModel = signal(selectedModel());
  const ephemeral = new Set<string>();
  const retained = new Map<string, {positive:string;negative:string}>();
  const localText = signal({positive:"",negative:""});
  const bindVersion = signal("");
  const resolution = signal(fromSize());
  // Keystrokes update the native fields and readout only. Rebuilding the
  // composer on each digit interrupts the input's focus and composition.
  const customWidth = signal("1024"), customHeight = signal("1024");
  function setResolution(p: Resolution) {
    customWidth.set(p.width);
    customHeight.set(p.height);
    resolution.set(p);
  }
  function currentResolution() {
    const p = resolution();
    return p.mode === "自定义" ? { ...p, width: customWidth(), height: customHeight() } : p;
  }
  const gptQuality = signal("auto");
  const gptFormat = signal("png");
  const googleAspect = signal("1:1");
  const googleSize = signal("auto");
  const selectedInputs = signal<Reference[]>([]);
  const followId = computed(() => service() === "gpt_image" && resolution().mode === "跟随参考图"
    ? selectedInputs()[0]?.id : undefined);
  const referenceSize = signal<{ id: string; size: { width: number; height: number } | null } | null>(null);
  effect(() => {
    const id = followId();
    referenceSize.set(null);
    if (!id) return;
    let active = true;
    void props.studio.canvasOriginal(id).then(({width, height}) => {
      if (active) referenceSize.set({ id, size: { width, height } });
    }).catch(() => { if (active) referenceSize.set({ id, size: null }); });
    return () => { active = false; };
  });
  const output = computed(() => {
    const id = followId(), ref = referenceSize();
    if (id && ref?.id !== id) return { size: "", error: "正在读取参考图尺寸…" };
    if (id && !ref?.size) return { size: "", error: "参考图不可用，请重新选图" };
    return resolveSize(currentResolution(), id ? ref?.size : null);
  });
  const review = signal<{request:LiveImageEdit; quote:string; inputs:string; scope:number}|null>(null);
  const generationNote = signal("");
  const recoveryId = signal("");
  const pendingSaves = signal<string[]>([]);
  const preparing = signal(false);
  let scope = 0;
  let serial = 0;
  const restorePending = signal(false);
  const history = signal<LiveImageHistory|null>(null);
  const historyNote = signal("");
  effect(() => {
    const id=image()?.assetId;
    history.set(null); historyNote.set("");
    if (!id || props.sample) return;
    let active=true;
    void props.studio.imageHistory(id).then(entry=>{
      if(active) {history.set(entry ?? null); historyNote.set(entry?"":"无已核实生成参数");}
    }).catch(()=>{if(active) historyNote.set("无法读取生成历史");});
    return ()=>{active=false;};
  });
  const bound = () => selectedModel() === boundModel() && !restorePending();
  const operationId = () => "gui-" + Date.now().toString(36) + "-" + (++serial).toString(36) + "-" + Math.random().toString(36).slice(2,12);

  const profileControls = new Map<string,ReturnType<typeof currentControls>>();
  function currentControls() {
    return {ratio:ratio(), cfg:cfg(),steps:steps(),seed:seed(),sampler:sampler(),noise:noiseSchedule(),
      people:characters().map(c=>({...c})),resolution:currentResolution(),quality:gptQuality(),format:gptFormat(),aspect:googleAspect(),pixels:googleSize()};
  }
  function selectProfile(s:Service, model:string) {
    if (running() || editing() || !editor.clean() || (service() === s && selectedModel() === model)) return;
    newSession();
    profileControls.set(selectedModel(),currentControls());
    const prefs=profileControls.get(model);
    if (s==="novelai") {ratio.set(prefs?.ratio ?? "832x1216");cfg.set(prefs?.cfg ?? 5);steps.set(prefs?.steps ?? 28);
      seed.set(prefs?.seed ?? "");sampler.set(prefs?.sampler ?? "Euler Ancestral");noiseSchedule.set(prefs?.noise ?? "karras");characters.set(prefs?.people ?? []);}
    else if(s==="gpt_image") {setResolution(prefs?.resolution ?? fromSize());gptQuality.set(prefs?.quality ?? "auto");gptFormat.set(prefs?.format ?? "png");}
    else {googleAspect.set(prefs?.aspect ?? "1:1");googleSize.set(prefs?.pixels ?? "auto");}
    const isBound = bound();
    retainPrompt(retained, ephemeral, selectedModel(), isBound, isBound ? editor.state()!.text : localText());
    localText.set({...(retained.get(model) ?? {positive:"",negative:""})});
    bindVersion.set(editor.state()!.head.version);
    restorePending.set(false); selectedModels.update(m=>({...m,[s]:model}));
    service.set(s);
    if (s === "novelai") {
      naiModel.set(model.includes("4-5") ? (model.endsWith("curated") ? "v45_curated":"v45_full") : (model.endsWith("curated") ? "v5_curated":"v5_full"));
    }
    selectedInputs.set([]); importNote.set(""); review.set(null); generationNote.set(""); scope++;
    activeToken.set(null); assistantOpen.set(false); offlineBriefOpen.set(false);
    if (inspectorTab() !== "params") inspectorTab.set("prompt");
  }

  function restoreHistory(h=history()) {
    if (!h || !editor.clean() || editing() || running()) return;
    newSession();
    const p=h.provider as Service;
    if (!Object.prototype.hasOwnProperty.call(liveModels,p) || !(liveModels[p] as readonly string[]).includes(h.model)) {
      generationNote.set("历史模型不在当前已支持清单；原始记录仍保留"); return;
    }
    type ReceiptDetails = Partial<{
      width:number;height:number;steps:number;seed:number;guidance:number;sampler:string;noise_schedule:string;
      quality:string;output_format:string;aspect_ratio:string;image_size:string;
      characters:{positive:string;negative:string;x?:number|null;y?:number|null}[];
    }>;
    let d:ReceiptDetails;
    try {d=JSON.parse(h.details);} catch {generationNote.set("历史参数格式无法读取，未修改草稿");return;}
    if (!d || typeof d!=="object" || (p==="novelai" && (
      !["832x1216","1216x832","1024x1024"].includes(String(d.width)+"x"+String(d.height)) ||
      !["ddim_v3","k_dpmpp_2m_sde","k_euler_ancestral"].includes(d.sampler ?? "") ||
      !["karras","exponential","polyexponential"].includes(d.noise_schedule ?? "") ||
      !Number.isFinite(d.guidance) || !Number.isInteger(d.steps) ||
      (d.characters??[]).some(c=>[c.x,c.y].some(v=>v!=null && ![0.1,0.3,0.5,0.7,0.9].includes(v)))))) {
      generationNote.set("这组历史参数不能由当前控件精确表示；未更改草稿，请在属性中查看原记录");return;
    }
    selectProfile(p,h.model);
    restorePending.set(true);
    localText.set({positive:h.positive,negative:h.negative}); bindVersion.set(editor.state()!.head.version);
    if (p==="novelai") {
      const sz=String(d.width)+"x"+String(d.height);
      if (sz==="832x1216" || sz==="1024x1024" || sz==="1216x832") ratio.set(sz);
      if (typeof d.steps==="number") steps.set(d.steps);
      if (typeof d.guidance==="number") cfg.set(d.guidance);
      seed.set(d.seed == null?"":String(d.seed));
      const sm = d.sampler === "ddim_v3"?"DDIM":d.sampler === "k_dpmpp_2m_sde"?"DPM++ 2M SDE":"Euler Ancestral";
      sampler.set(sm);
      if (d.noise_schedule==="karras" || d.noise_schedule==="exponential" || d.noise_schedule==="polyexponential") noiseSchedule.set(d.noise_schedule);
      characters.set((d.characters ?? []).map((c,i)=>({id:"restored-"+i,positive:c.positive,negative:c.negative,customPos:c.x!=null && c.y!=null,
        gx:Math.round(((c.x??0.5)-0.1)*5),gy:Math.round(((c.y??0.5)-0.1)*5)})));
    } else if(p==="gpt_image") {
      setResolution(fromSize(d.width && d.height ? d.width+"x"+d.height : "auto"));
      gptQuality.set(d.quality || "auto");gptFormat.set(d.output_format || "png");
    } else {
      googleAspect.set(d.aspect_ratio || "1:1");googleSize.set(d.image_size || "auto");
    }
    scope++; importNote.set(""); selectedInputs.set([]); review.set(null); inspectorTab.set("prompt"); generationNote.set("已恢复至临时草稿；尚未替换项目、发送参考图或生成");
  }

  function makeRequest(id:string) {
    if (!bound() || !editor.clean() || editing() || confirmClose() || section() !== "illustration" || !editor.state())
      throw Error("请先结束输入、处理冲突并保存当前模型的提示词");
    const head = editor.state()!.head;
    if (service() === "gpt_image" && output().error) throw Error(output().error);
    return { ...freezeEdit({
      provider:service(), model:selectedModel(), expectedVersion:head.version, positive:head.positive,
      negative:head.negative, size:service()==="novelai" ? ratio() : output().size, quality:gptQuality(),
      aspectRatio:googleAspect(),imageSize:googleSize(),outputFormat:gptFormat(),steps:steps(),
      guidance:cfg(),seed:seed(),sampler:({"Euler Ancestral":"k_euler_ancestral","DPM++ 2M SDE":"k_dpmpp_2m_sde","DDIM":"ddim_v3"})[sampler()],
      noiseSchedule:noiseSchedule(),characters:characters().map(c=>({positive:c.positive,negative:c.negative,
        ...(c.customPos ? {x:(2*c.gx+1)/10,y:(2*c.gy+1)/10}: {})})),assets:selectedInputs().map(a=>a.id),
    },id), relay: apiSnapshot()?.image.find(v=>v.provider===service())?.baseUrl || undefined };
  }

  async function prepareGeneration(forceReview = false, reviewId?: string, expectedVersion?: string) {
    if (importing() || preparing() || review() || running() || props.sample) return;
    const startScope = scope;
    preparing.set(true);
    try {
      const quote = Studio.imageOffer(service());
      if (!quote.configured) throw Error(quote.message);
      const request = makeRequest(reviewId ?? operationId());
      if (expectedVersion !== undefined && request.expectedVersion !== expectedVersion)
        throw Error("提示词已改变，请重新申请生图。");
      const before = JSON.stringify(request);
      const versions = request.inputAssetIds?.length ? await props.studio.imageInputVersions(request.inputAssetIds) : undefined;
      if (disposed || scope !== startScope || before !== JSON.stringify(makeRequest(request.operationId)))
        throw Error("选择或提示词已变，请重新核对；尚未发送");
      if (versions) request.inputAssetVersions = versions;
      const checked = {request, quote:offerSummary(quote), scope, inputs:selectedInputs().map(a=>slotName(a.slot)+" · "+a.title+" ("+a.id+")").join("、")};
      generationNote.set("");
      if (needsGenerationReview(forceReview, apiSnapshot()?.confirmGeneration)) review.set(checked);
      else await dispatchGeneration(checked);
    } catch (e) { if (!disposed) generationNote.set(e instanceof Error ? e.message : String(e)); }
    finally { if (!disposed) preparing.set(false); }
  }

  async function dispatchGeneration(r = review()) {
    if (!r || running() || props.sample) return;
    review.set(null);
    try {
      const offer = Studio.imageOffer(service());
      if (r.scope !== scope || !offer.configured || offerSummary(offer) !== r.quote ||
          JSON.stringify({...makeRequest(r.request.operationId), inputAssetVersions:r.request.inputAssetVersions}) !== JSON.stringify(r.request))
        throw Error("请求已改变，请重新核对；尚未发送");
      running.set(true); generationNote.set("正在验证并执行此请求…");
      const sourceImage = image();
      if (r.request.operationId.startsWith("mcp-review-")) {
        await props.studio.closeAgentImageReview(r.request.operationId, r.request.expectedVersion, true);
        const currentOffer = Studio.imageOffer(service());
        if (disposed || r.scope !== scope || !currentOffer.configured || offerSummary(currentOffer) !== r.quote ||
            JSON.stringify({...makeRequest(r.request.operationId), inputAssetVersions:r.request.inputAssetVersions}) !== JSON.stringify(r.request))
          throw Error("生图申请已过期，未发送。");
      }
      const receipt = await props.studio.generateImage(r.request);
      if (disposed) return;
      generationNote.set(receipt.message+" · "+r.request.operationId);
      if(receipt.phase==="save_failed") recoveryId.set(r.request.operationId);
      if (receipt.card && r.scope === scope && image() === sourceImage && section() === "illustration" &&
          !compareOpen() && !editing() && !confirmClose() && editor.clean() && selectedModel() === r.request.model &&
          editor.state()?.head.version === r.request.expectedVersion && editor.state()?.head.positive === r.request.positive &&
          (service() !== "novelai" || editor.state()?.head.negative === r.request.negative)) image.set(receipt.card);
    } catch (e) {
      if (!disposed) generationNote.set((e instanceof Error ? e.message : String(e))+" · "+r.request.operationId);
    } finally { if (!disposed) running.set(false); }
  }

  // Prompt & Tag Library state
  const activeToken = signal<{ field: Field; index: number } | null>(null);
  // A save acknowledgment with unchanged text must not interrupt a drag or typing.
  const activePrompt = computed(() => {
    const sel = activeToken();
    return sel ? editor.state()?.text[sel.field] : undefined;
  });
  const island = (t: ThemePalette, radius: number) => glassIslandStyle(t, radius, !!activeToken());
  const promptRawMode = signal(false);
  const ucPreset = signal<"heavy" | "light" | "none">("heavy");
  const tagZh = signal(false);
  const tagFilter = signal<"all" | "artist" | "character" | "general">("all");
  const tagSearch = signal("");
  const tagHits = signal<{en:string;zh:string}[]>([]);
  const tagNote = signal("");
  effect(() => {
    const q = tagSearch().trim(), category = tagFilter();
    tagHits.set([]); tagNote.set("");
    if (!q || props.sample) return;
    let active = true;
    tagNote.set("正在查本地词库…");
    const timer = setTimeout(() => void props.studio.searchTags(q, category).then(hits => {
      if (!active) return;
      tagHits.set(hits.map(h=>({en:h.token,zh:h.translation || h.name})));
      tagNote.set(hits.length ? "" : "本地没有匹配标签");
    }).catch(()=>{if(active)tagNote.set("本地词库不可用；未使用示例词替代");}), 180);
    return ()=>{active=false; clearTimeout(timer);};
  });

  // NovelAI 3-Gateway & Generation Parameters state
  const gateway = signal<NovelAiGateway>("official");
  const naiModel = signal<NovelAiModel>(props.sample ? "v5_full" : "v45_full");
  const effort = signal<NovelAiEffort>("high");
  const genOp = signal<NovelAiOperation>("t2i");
  const ratio = signal<AspectRatioId>("832x1216");
  const cfg = signal(5.0);
  const steps = signal(28);
  const samples = signal(1);
  const imgStrength = signal(0.7);
  const imgNoise = signal(0.0);
  const focusedInpaint = signal(true);
  const qualityMode = signal<"standard" | "light" | "off">("standard");
  const complexityTag = signal<"none" | "low" | "medium" | "high" | "ultra">("none");
  const advSamplingOpen = signal(false);
  const sampler = signal<"Euler Ancestral" | "DPM++ 2M SDE" | "DDIM">("Euler Ancestral");
  const noiseSchedule = signal<"karras" | "exponential" | "polyexponential">("karras");
  const cfgRescale = signal(0.0);
  const seed = signal(props.sample ? "39481024" : "");
  const varietyPlus = signal(false);

  // Payload protection toggles
  const minimalPayload = signal(true);
  const strictSchemaFilter = signal(true);
  const quoteBeforeGenerate = signal(true);

  // Multi-Character Prompts & Reference Images
  const characters = signal<CharacterEntry[]>(!props.sample ? [] : [
    { id: "ch-1", positive: "girl, silver hair, school cardigan, smiling", negative: "hat", customPos: false, gx: 2, gy: 2 },
  ]);
  const refMode = signal<RefMode>("precise");
  const vibeNormalize = signal(true);
  const preciseRefs = signal<PreciseRefEntry[]>(!props.sample ? [] : [
    { id: "ref-1", name: "角色立绘_01.png", variant: "twilight", kind: "character", strength: 0.85, fidelity: 0.7, preferSameOutfit: false, enabled: true },
    { id: "ref-2", name: "校服参考_02.png", variant: "cafe", kind: "outfit", strength: 0.75, fidelity: 0.65, preferSameOutfit: false, enabled: true },
  ]);
  const vibeRefs = signal<VibeRefEntry[]>(!props.sample ? [] : [
    { id: "vibe-1", name: "傍晚色调氛围.png", variant: "snow", strength: 0.6, infoExtracted: 0.8, enabled: true },
  ]);

  // Comic Storyboard & Recent Strip preview items
  const artworks = () => sampleWorks;
  const activeArtId = signal("art-1");

  // Sample chart & lifecycle
  const running = signal(false);
  const result = signal("");
  let disposed = false;
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  cleanup(() => {
    disposed = true;
    props.studio.resetAgent();
    if (toastTimer) clearTimeout(toastTimer);
  });
  // Startup and a quick first open share one read. Only the native bridge
  // handles credentials. Keep the last public status until a newer one arrives.
  const apiSaving = signal(false);
  const apiReadError = signal(false);
  let loadingApi = false;
  let apiRevision = 0;
  function refreshApi() {
    if (loadingApi || disposed || apiSaving()) return;
    loadingApi = true;
    apiReadError.set(false);
    const revision = apiRevision;
    void props.studio.apiSettings().then(snap => {
      if (disposed || revision !== apiRevision) return;
      if (JSON.stringify(apiSnapshot()) !== JSON.stringify(snap)) apiSnapshot.set(snap);
    }).catch(() => {
      if (!disposed && revision === apiRevision) apiReadError.set(true);
    }).finally(() => { loadingApi = false; });
  }
  function savedApi(snap: ApiSettingsSnapshot) {
    if (JSON.stringify(apiSnapshot()?.chat) !== JSON.stringify(snap.chat) || settingsSection()==="chat") newSession();
    apiRevision++;
    review.set(null);
    apiReadError.set(false);
    apiSnapshot.set(snap);
  }
  refreshApi();

  function openSettings(target?: SettingsSection) {
    centerOpen.set(false);
    settingsSection.set(target ?? (props.sample ? "compat" : service()));
    themeOpen.set(false);
    assistantOpen.set(false);
    settingsOpen.set(true);
    refreshApi();
  }

  function showToast(msg: string) {
    toast.set(msg);
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { if (!disposed) toast.set(""); }, 2200);
  }

  const close = () => Window.get("main")?.close();
  const editing = () => layerBusy() || apiSaving() || editor.composing() !== null || drafting() || comicDirty();
  const theme = () => THEMES[themeId()];
  const rules = () => getBackendRules(gateway(), naiModel(), effort(), genOp());
  const activeArt = () => artworks().find(a => a.id === activeArtId()) ?? artworks()[0];
  const canSample = () => !!props.sample && !running() && !editing() && !confirmClose()
    && section() === "illustration" && !compareOpen() && editor.clean()
    && !!editor.state()?.head.positive.trim();

  function selectGateway(next: NovelAiGateway) {
    gateway.set(next);
    const r = getBackendRules(next, naiModel(), effort(), genOp());
    if (!r.allowEdits && genOp() !== "t2i") genOp.set("t2i");
    if (steps() > r.maxSteps) steps.set(r.maxSteps);
    if (samples() > r.maxSamples) samples.set(r.maxSamples);
    showToast(`已切换接口：${GATEWAY_PROFILES[next].name}`);
  }

  function selectModel(next: NovelAiModel) {
    naiModel.set(next);
    const r = getBackendRules(gateway(), next, effort(), genOp());
    if (!r.allowEdits && genOp() !== "t2i") genOp.set("t2i");
    if (steps() > r.maxSteps) steps.set(r.maxSteps);
    if (samples() > r.maxSamples) samples.set(r.maxSamples);
  }

  function applyArtParams(art: DemoArtwork) {
    // Gallery cards do not provide verified generation parameters. Never let
    // a stale button handler write unrelated sample parameters over the draft.
    if (!props.sample || image()) return;
    selectModel(art.model);
    ratio.set(art.ratio);
    cfg.set(art.cfg);
    steps.set(art.steps);
    seed.set(art.seed);
    editor.input("positive", art.positive);
    section.set("illustration");
    assistantOpen.set(false);
    inspectorTab.set("prompt");
    showToast(`已套用 ${art.name} 的全部参数`);
  }

  async function sampleChart() {
    if (!canSample()) return;
    const revision = editor.state()!.head.version;
    const profile = writerModel();
    const priorImage = image();
    running.set(true);
    result.set("");
    try {
      const card = await props.studio.sampleChart(revision, profile);
      if (disposed) return;
      if (section() === "illustration" && !compareOpen() && !confirmClose()
          && editor.clean() && editor.state()?.head.version === revision
          && !drafting() && writerModel() === profile && image() === priorImage) {
        image.set(card);
        result.set(card.title);
        showToast("已生成本地测试色卡");
      } else {
        result.set("测试色卡已存入临时图库");
      }
    } catch {
      if (!disposed) result.set("测试图未确认，请核对版本和图库");
    } finally {
      if (!disposed) running.set(false);
    }
  }
  if (props.sample) keymap.bind("mod+shift+g", () => void sampleChart());

  // ===== Tokenized Prompt Card (Positive / Negative) =====
  function promptCard(field: Field, t: ThemePalette) {
    const isPos = field === "positive";
    const promptText = computed(() => editor.state()?.text[field] ?? "");
    const chips = computed(() => parsePromptTokens(promptText()));
    const conflict = () => editor.state()?.conflicts.includes(field);
    const v5MedLocked = () => !isPos && naiModel() === "v5_full" && effort() === "medium";

    return (
      <View
        testID={field + "-panel"}
        style={{
          ...panelStyle(t),
          gap: 7,
          transitionProperty: "colors",
          transitionDuration: 180,
          backgroundColor: editor.highlight().includes(field) ? t.tint : t.cardBg,
        }}
        focusWithinStyle={{ borderColor: t.purple }}
      >
        <View style={{ ...row, justifyContent: "space-between" }}>
          <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>
            {isPos ? "正向提示词" : "负向提示词（UC）"}
          </Text>
          {isPos ? (
            <View style={{ ...row, gap: 4 }}>
              <Text style={{ fontSize: 10.5, color: t.muted }}>点词调权重</Text>
              <Action
                theme={t}
                compact
                bordered
                label={promptRawMode() ? "词条" : "源码"}
                onPress={() => { promptRawMode.update(v => !v); activeToken.set(null); }}
              />
            </View>
          ) : props.sample ? (
            <View style={{ ...row, gap: 3 }}>
              {([["heavy", "Heavy"], ["light", "Light"], ["none", "无"]] as const).map(([k, lbl]) => (
                <Action
                  theme={t}
                  compact
                  primary={ucPreset() === k}
                  bordered={ucPreset() !== k}
                  label={lbl}
                  onPress={() => ucPreset.set(k)}
                />
              ))}
            </View>
          ) : null}
        </View>

        {() => v5MedLocked() ? (
          <View style={{ backgroundColor: t.tint, borderRadius: 8, padding: 6 }}>
            <Text style={{ fontSize: 11, color: t.purple }}>
              V5 Medium 模式不支持自定义负向词，可在正向词使用负权重（如 -1.0::hat::）。
            </Text>
          </View>
        ) : null}

        {() => {
          if (promptRawMode()) return null;
          const tokens = chips();
          if (!tokens.length) return null;
          return (
            <View style={{ ...row, flexWrap: "wrap", gap: 5, opacity: v5MedLocked() ? 0.45 : 1 }}>
              {tokens.map((tk, idx) => {
                const isAct = activeToken()?.field === field && activeToken()?.index === idx;
                const showW = tk.isArtist || tk.weight !== 1;
                return (
                  <Button
                    accessibilityLabel={`调整词条 ${tk.label} 权重`}
                    selected={isAct}
                    onPress={() => activeToken.set(isAct ? null : { field, index: idx })}
                    style={{
                      minHeight: 26,
                      paddingHorizontal: 9,
                      paddingVertical: 3,
                      borderRadius: 999,
                      borderWidth: 1,
                      flexDirection: "row",
                      alignItems: "center",
                      gap: 4,
                      borderColor: isAct || tk.isArtist || showW ? t.purple : t.edge,
                      backgroundColor: isAct ? t.purple : tk.isArtist ? t.tint : t.inputBg,
                    }}
                    hoverStyle={{ borderColor: t.purple }}
                  >
                    <Text
                      style={{
                        fontSize: 11.5,
                        fontWeight: tk.isArtist || isAct ? 600 : 500,
                        color: isAct ? "#FFFFFF" : tk.isArtist ? t.purple : t.ink,
                      }}
                    >
                      {tk.label}
                    </Text>
                    {showW ? (
                      <View
                        style={{
                          paddingHorizontal: 4,
                          borderRadius: 99,
                          backgroundColor: isAct ? "rgba(255,255,255,0.24)" : t.tint,
                        }}
                      >
                        <Text
                          style={{
                            fontSize: 10,
                            fontWeight: 600,
                            fontVariant: ["tabular-nums"],
                            color: isAct ? "#FFFFFF" : t.purple,
                          }}
                        >
                          {`${tk.weight.toFixed(2)}×`}
                        </Text>
                      </View>
                    ) : null}
                  </Button>
                );
              })}
            </View>
          );
        }}

        <Input
          testID={field}
          multiline
          accessibilityLabel={labels[field]}
          readonly={!editor.state()}
          autoCorrect={false}
          autoCapitalize="none"
          value={editor.state()?.text[field] ?? ""}
          placeholder={isPos ? "输入画面、角色和风格（英文逗号分隔）…" : "排除的内容…"}
          onChange={({ value }) => editor.input(field, value)}
          onCompositionChange={({ composing }) => editor.compose(field, composing)}
          style={{
            minHeight: isPos ? 86 : 48,
            maxHeight: 110,
            padding: 8,
            borderRadius: 9,
            borderWidth: 1,
            borderColor: t.edge,
            backgroundColor: t.inputBg,
            fontSize: 12.5,
            lineHeight: 19,
            color: t.ink,
          }}
        />

        {() => conflict() ? (
          <View style={{ backgroundColor: t.alertBg, borderWidth: 1, borderColor: t.alertEdge, borderRadius: 8, padding: 7, gap: 6 }}>
            <Text style={{ fontSize: 11.5, color: t.alert, userSelect: "text" }}>
              {"外部版本：" + (editor.state()!.head[field] || "（空）")}
            </Text>
            <View style={row}>
              <Action theme={t} compact bordered label="保留我的" disabled={!editor.ready()} onPress={() => editor.choose(field, "mine")} />
              <Action theme={t} compact primary label="采用外部版本" disabled={!editor.ready()} onPress={() => editor.choose(field, "theirs")} />
            </View>
          </View>
        ) : null}
      </View>
    );
  }

  // ===== Right Inspector Tabs =====
  function renderPromptTab(t: ThemePalette) {
    // Read the query inside the result list, not while creating the prompt tab.
    // A tab-level signal read would remount its native Input on every keystroke.
    const filtered = () => {
      if (!props.sample) return tagHits();
      const q = tagSearch().trim().toLowerCase();
      return QUICK_TAGS.filter(tg => (tagFilter() === "all" || tg.cat === tagFilter())
        && (!q || tg.en.toLowerCase().includes(q) || tg.zh.includes(q)));
    };

    return (
      <View style={{ gap: 10 }}>
        {promptCard("positive", t)}
        {promptCard("negative", t)}

        <View style={panelStyle(t)}>
          <View style={{ ...row, justifyContent: "space-between" }}>
            <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>{props.sample?"标签词库示例":"本地标签词库"}</Text>
            <Action
              theme={t}
              compact
              primary={tagZh()}
              bordered={!tagZh()}
              label="中文"
              onPress={() => tagZh.update(v => !v)}
            />
          </View>
          <Input
            accessibilityLabel="搜索标签"
            placeholder="搜索标签（中文 / 英文）…"
            value={tagSearch()}
            onChange={({ value }) => tagSearch.set(value)}
            style={{
              height: 30,
              paddingHorizontal: 9,
              borderRadius: 8,
              borderWidth: 1,
              borderColor: t.edge,
              backgroundColor: t.inputBg,
              fontSize: 12,
              color: t.ink,
            }}
          />
          <View style={{ ...row, flexWrap: "wrap", gap: 4 }}>
            {([["all", "全部"], ["artist", "画师"], ["character", "角色"], ["general", "通用"]] as const).map(([k, lbl]) => (
              <Action
                theme={t}
                compact
                primary={tagFilter() === k}
                bordered={tagFilter() !== k}
                label={lbl}
                onPress={() => tagFilter.set(k)}
              />
            ))}
          </View>
          <View style={{ ...row, flexWrap: "wrap", gap: 5 }}>
            {tagNote() ? <Text style={{fontSize:11,color:t.muted}}>{tagNote()}</Text> : null}
            {() => filtered().map(tg => (
              <Button
                accessibilityLabel={`添加标签 ${tg.en}`}
                tooltip={hintTooltip(tg.zh, t)}
                onPress={() => {
                  const next = appendPromptTag(editor.state()?.text.positive ?? "", tg.en, true);
                  editor.input("positive", next);

                }}
                style={{
                  height: 25,
                  paddingHorizontal: 8,
                  borderRadius: 7,
                  borderWidth: 1,
                  borderColor: t.edge,
                  backgroundColor: t.inputBg,
                  justifyContent: "center",
                }}
                hoverStyle={{ borderColor: t.purple, backgroundColor: t.tint }}
              >
                <Text style={{ fontSize: 11.5, color: t.inkSoft }}>{tagZh() ? tg.zh : tg.en}</Text>
              </Button>
            ))}
          </View>
        </View>
      </View>
    );
  }

  function renderRefsTab(t: ThemePalette) {
    const r = rules();
    const isV5 = isV5Model(naiModel());
    const kindLabels: [RefKind, string][] = [
      ["character", "角色"],
      ["style", "画风"],
      ["character_and_style", "角色+画风"],
      ["outfit", "服装"],
    ];

    return (
      <View style={{ gap: 10 }}>
        {/* Multi-Character Prompts + 5x5 Position Grid */}
        <View style={panelStyle(t)}>
          <View style={{ ...row, justifyContent: "space-between" }}>
            <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>多角色提示词</Text>
            <Action
              theme={t}
              compact
              bordered
              label="+ 角色"
              disabled={characters().length >= (isV5 ? 22 : 6)}
              onPress={() => characters.update(list => [
                ...list,
                { id: "ch-" + Date.now(), positive: "", negative: "", customPos: false, gx: 3, gy: 2 },
              ])}
            />
          </View>
          <Text style={{ fontSize: 11, color: t.muted }}>
            {isV5 ? "V5 支持最多 22 名角色独立词条与站位" : "V4.5 支持独立角色词条与 5×5 自定义站位网格"}
          </Text>

          {characters().map((ch, idx) => (
            <View
              style={{
                borderWidth: 1,
                borderColor: t.edge,
                borderRadius: 11,
                backgroundColor: t.inputBg,
                padding: 8,
                gap: 6,
              }}
            >
              <View style={{ ...row, justifyContent: "space-between" }}>
                <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>{`角色 ${idx + 1}`}</Text>
                <View style={{ ...row, gap: 6 }}>
                  <Text style={{ fontSize: 10.5, color: t.muted }}>
                    {ch.customPos ? `(${(ch.gx * 0.2 + 0.1).toFixed(1)}, ${(ch.gy * 0.2 + 0.1).toFixed(1)})` : "AI 自动站位"}
                  </Text>
                  <IosSwitch
                    theme={t}
                    checked={ch.customPos}
                    label="自定义站位"
                    onChange={val => characters.update(list => list.map(c => c.id === ch.id ? { ...c, customPos: val } : c))}
                  />
                  <Action
                    theme={t}
                    compact
                    bordered
                    label="×"
                    onPress={() => characters.update(list => list.filter(c => c.id !== ch.id))}
                  />
                </View>
              </View>
              <View style={{ flexDirection: "row", gap: 7, alignItems: "flex-start" }}>
                <View style={{ flex: 1, gap: 5 }}>
                  <Input
                    accessibilityLabel={`角色 ${idx + 1} 正向词`}
                    onCompositionChange={({composing})=>drafting.set(composing)}
                    value={ch.positive}
                    placeholder="角色外观、服装与动作…"
                    onChange={({ value }) => characters.update(list => list.map(c => c.id === ch.id ? { ...c, positive: value } : c))}
                    style={{
                      height: 30,
                      paddingHorizontal: 8,
                      borderRadius: 7,
                      borderWidth: 1,
                      borderColor: t.edge,
                      backgroundColor: t.cardBg,
                      fontSize: 11.5,
                      color: t.ink,
                    }}
                  />
                  <Input
                    accessibilityLabel={`角色 ${idx + 1} 负向词`}
                    onCompositionChange={({composing})=>drafting.set(composing)}
                    value={ch.negative}
                    placeholder="该角色排除词（可选）…"
                    onChange={({ value }) => characters.update(list => list.map(c => c.id === ch.id ? { ...c, negative: value } : c))}
                    style={{
                      height: 27,
                      paddingHorizontal: 8,
                      borderRadius: 7,
                      borderWidth: 1,
                      borderColor: t.edge,
                      backgroundColor: t.cardBg,
                      fontSize: 11,
                      color: t.inkSoft,
                    }}
                  />
                </View>
                {ch.customPos ? (
                  <View
                    style={{
                      display: "grid",
                      gridTemplateColumns: "repeat(5, 1fr)",
                      gap: 3,
                      width: 84,
                      padding: 4,
                      borderRadius: 8,
                      backgroundColor: t.segTrack,
                      borderWidth: 1,
                      borderColor: t.edge,
                    }}
                  >
                    {Array.from({ length: 25 }, (_, i) => {
                      const gx = i % 5;
                      const gy = Math.floor(i / 5);
                      const active = ch.gx === gx && ch.gy === gy;
                      return (
                        <Button
                          accessibilityLabel={`站位 ${gx},${gy}`}
                          onPress={() => characters.update(list => list.map(c => c.id === ch.id ? { ...c, gx, gy } : c))}
                          style={{
                            height: 12,
                            borderRadius: 3,
                            backgroundColor: active ? t.purple : t.cardBg,
                          }}
                        />
                      );
                    })}
                  </View>
                ) : null}
              </View>
            </View>
          ))}
        </View>

        {/* References without asset IDs are available only in the isolated design fixture. */}
        {props.sample ? <View style={panelStyle(t)}>
          <View style={{ ...row, justifyContent: "space-between" }}>
            <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>
              {`参考图 · ${isV5 ? "V5" : "V4.5"}`}
            </Text>
            <Action
              theme={t}
              compact
              bordered
              label="+ 添加"
              onPress={() => {
                const vars: ArtVariant[] = ["twilight", "snow", "cafe", "forest"];
                if (refMode() === "precise") {
                  const n = preciseRefs().length + 1;
                  preciseRefs.update(list => [
                    ...list,
                    { id: "ref-" + Date.now(), name: `角色参考_0${n}.png`, variant: vars[n % vars.length], kind: "character", strength: 0.8, fidelity: 0.7, preferSameOutfit: false, enabled: true },
                  ]);
                } else if (vibeRefs().length < 16) {
                  const n = vibeRefs().length + 1;
                  vibeRefs.update(list => [
                    ...list,
                    { id: "vibe-" + Date.now(), name: `氛围参考_0${n}.png`, variant: vars[n % vars.length], strength: 0.6, infoExtracted: 0.8, enabled: true },
                  ]);
                }
              }}
            />
          </View>

          {refMode() === "precise" && !r.allowPreciseRef ? (
            <View style={{ ...row, justifyContent: "space-between", backgroundColor: t.alertBg, borderWidth: 1, borderColor: t.alertEdge, borderRadius: 10, padding: 8 }}>
              <Text style={{ fontSize: 11, color: t.alert, flex: 1 }}>{r.refReason}</Text>
              <Action theme={t} compact primary label="切 V4.5" onPress={() => selectModel("v45_full")} />
            </View>
          ) : refMode() === "vibe" && !r.allowVibe ? (
            <View style={{ ...row, justifyContent: "space-between", backgroundColor: t.alertBg, borderWidth: 1, borderColor: t.alertEdge, borderRadius: 10, padding: 8 }}>
              <Text style={{ fontSize: 11, color: t.alert, flex: 1 }}>{r.vibeReason}</Text>
              <Action theme={t} compact primary label="切 V4.5" onPress={() => selectModel("v45_full")} />
            </View>
          ) : gateway() === "langbai" ? (
            <View style={{ backgroundColor: t.tint, borderRadius: 9, padding: 7 }}>
              <Text style={{ fontSize: 11, color: t.purple }}>
                {refMode() === "precise"
                  ? isV5 ? "Langbai 精准参考：V5 +60 点/张（支持角色/画风/服装）" : "Langbai 精准参考：V4.5 +8 点/张"
                  : "Langbai Vibe：仅 V4.5 支持，+10 点/张（/encode-vibe 0 点可缓存）"}
              </Text>
            </View>
          ) : null}

          <Segmented
            theme={t}
            value={refMode()}
            items={[
              { id: "precise", label: "精确参考" },
              { id: "vibe", label: "Vibe Transfer" },
            ]}
            onChange={v => refMode.set(v)}
          />

          {refMode() === "precise" ? (
            <View style={{ gap: 8 }}>
              {preciseRefs().map((item, idx) => {
                const outfitConflict = !isV5 && item.kind === "outfit" && item.enabled;
                const showOutfitToggle = isV5 && (item.kind === "character" || item.kind === "character_and_style");
                const showFidelity = !isV5 && item.kind !== "outfit";
                return (
                  <View
                    style={{
                      borderWidth: 1,
                      borderColor: outfitConflict ? t.alertEdge : t.edge,
                      backgroundColor: outfitConflict ? t.alertBg : t.inputBg,
                      borderRadius: 11,
                      padding: 8,
                      gap: 7,
                      opacity: item.enabled ? 1 : 0.52,
                    }}
                  >
                    <View style={{ ...row, gap: 8 }}>
                      <ArtSwatch variant={item.variant} width={38} height={38} radius={8} />
                      <View style={{ flex: 1, gap: 4, minWidth: 0 }}>
                        <View style={{ ...row, justifyContent: "space-between" }}>
                          <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink, flex: 1 }}>{item.name}</Text>
                          <IosSwitch
                            theme={t}
                            checked={item.enabled}
                            label={`启用 ${item.name}`}
                            onChange={val => preciseRefs.update(l => l.map(x => x.id === item.id ? { ...x, enabled: val } : x))}
                          />
                          <Action
                            theme={t}
                            compact
                            bordered
                            label="×"
                            onPress={() => preciseRefs.update(l => l.filter(x => x.id !== item.id))}
                          />
                        </View>
                        <View style={{ ...row, flexWrap: "wrap", gap: 4 }}>
                          {kindLabels.map(([k, lbl]) => (
                            <Action
                              theme={t}
                              compact
                              pill
                              selected={item.kind === k}
                              bordered={item.kind !== k}
                              label={lbl}
                              onPress={() => preciseRefs.update(l => l.map(x => x.id === item.id
                                ? { ...x, kind: k, preferSameOutfit: k === "character_and_style" ? true : k === "character" ? false : x.preferSameOutfit }
                                : x))}
                            />
                          ))}
                        </View>
                      </View>
                    </View>
                    {outfitConflict ? (
                      <Text style={{ fontSize: 11, color: t.alert }}>
                        {`第 ${idx + 1} 张「服装」参考仅适用于 V5（已保留设置）`}
                      </Text>
                    ) : null}
                    <CapsuleSlider
                      theme={t}
                      height={30}
                      label="参考强度 (-1~1)"
                      valueText={item.strength.toFixed(2)}
                      value={item.strength}
                      min={-1}
                      max={1}
                      step={0.05}
                      onChange={val => preciseRefs.update(l => l.map(x => x.id === item.id ? { ...x, strength: Math.round(val * 20) / 20 } : x))}
                    />
                    {showOutfitToggle ? (
                      <View style={{ ...row, justifyContent: "space-between" }}>
                        <Text style={{ fontSize: 11.5, color: t.inkSoft }}>保持同款服装（V5）</Text>
                        <IosSwitch
                          theme={t}
                          checked={item.preferSameOutfit}
                          label="保持同款服装"
                          onChange={val => preciseRefs.update(l => l.map(x => x.id === item.id ? { ...x, preferSameOutfit: val } : x))}
                        />
                      </View>
                    ) : null}
                    {showFidelity ? (
                      <CapsuleSlider
                        theme={t}
                        height={30}
                        label="保真度 Fidelity"
                        valueText={item.fidelity.toFixed(2)}
                        value={item.fidelity}
                        min={0}
                        max={1}
                        step={0.05}
                        onChange={val => preciseRefs.update(l => l.map(x => x.id === item.id ? { ...x, fidelity: Math.round(val * 20) / 20 } : x))}
                      />
                    ) : null}
                  </View>
                );
              })}
            </View>
          ) : (
            <View style={{ gap: 8 }}>
              <View style={{ ...row, justifyContent: "space-between" }}>
                <Text style={{ fontSize: 11.5, color: t.inkSoft }}>自动归一化强度（Normalize）</Text>
                <IosSwitch theme={t} checked={vibeNormalize()} label="自动归一化强度" onChange={v => vibeNormalize.set(v)} />
              </View>
              <Text style={{ fontSize: 11, color: t.muted }}>与精确参考互斥，最多 16 张，超过 4 张每张 +2 Anlas。</Text>
              {vibeRefs().map(v => (
                <View
                  style={{
                    borderWidth: 1,
                    borderColor: t.edge,
                    backgroundColor: t.inputBg,
                    borderRadius: 11,
                    padding: 8,
                    gap: 6,
                    opacity: v.enabled ? 1 : 0.52,
                  }}
                >
                  <View style={{ ...row, gap: 8 }}>
                    <ArtSwatch variant={v.variant} width={36} height={36} radius={8} />
                    <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink, flex: 1 }}>{v.name}</Text>
                    <IosSwitch
                      theme={t}
                      checked={v.enabled}
                      label={`启用 ${v.name}`}
                      onChange={val => vibeRefs.update(l => l.map(x => x.id === v.id ? { ...x, enabled: val } : x))}
                    />
                    <Action theme={t} compact bordered label="×" onPress={() => vibeRefs.update(l => l.filter(x => x.id !== v.id))} />
                  </View>
                  <CapsuleSlider
                    theme={t}
                    height={30}
                    label="参考强度"
                    valueText={v.strength.toFixed(2)}
                    value={v.strength}
                    min={0}
                    max={1}
                    step={0.05}
                    onChange={val => vibeRefs.update(l => l.map(x => x.id === v.id ? { ...x, strength: Math.round(val * 20) / 20 } : x))}
                  />
                  <CapsuleSlider
                    theme={t}
                    height={30}
                    label="信息提取"
                    valueText={v.infoExtracted.toFixed(2)}
                    value={v.infoExtracted}
                    min={0}
                    max={1}
                    step={0.05}
                    onChange={val => vibeRefs.update(l => l.map(x => x.id === v.id ? { ...x, infoExtracted: Math.round(val * 20) / 20 } : x))}
                  />
                </View>
              ))}
            </View>
          )}
        </View> : null}
      </View>
    );
  }

  function renderParamsTab(t: ThemePalette) {
    const r = rules();
    const gp = GATEWAY_PROFILES[gateway()];
    const isV5 = isV5Model(naiModel());
    const isMed = naiModel() === "v5_full" && effort() === "medium";
    const effSteps = isMed ? 14 : Math.min(steps(), r.maxSteps);
    const isRelayWarn = gateway() === "yesnai" && isV5;

    return (
      <View style={{ gap: 10 }}>
        <View style={panelStyle(t)}>
          {/* Compact 3-Gateway Compat Bar */}
          <View
            style={{
              ...row,
              justifyContent: "space-between",
              paddingHorizontal: 9,
              paddingVertical: 6,
              borderRadius: t.controlRadius,
              backgroundColor: isRelayWarn ? t.alertBg : t.tint,
              borderWidth: 1,
              borderColor: isRelayWarn ? t.alertEdge : t.edge,
            }}
          >
            <View style={{ ...row, gap: 6, flex: 1 }}>
              <View style={{ width: 7, height: 7, borderRadius: 99, backgroundColor: isRelayWarn ? t.statusWarn : t.statusOk }} />
              <Text style={{ fontSize: 11.5, fontWeight: 600, color: t.ink }}>{gp.name}</Text>
              <Text style={{ fontSize: 10.5, color: t.muted }}>{`· ${gp.tokenPrefix}`}</Text>
            </View>
            <Action theme={t} compact bordered label="切换站" onPress={() => openSettings("compat")} />
          </View>

          {isRelayWarn ? (
            <View style={{ ...row, justifyContent: "space-between", backgroundColor: t.alertBg, borderWidth: 1, borderColor: t.alertEdge, borderRadius: 10, padding: 8 }}>
              <Text style={{ fontSize: 11, color: t.alert, flex: 1 }}>
                YesNAI 的 V5 仅开放免费标准文生图（≤28 步 / 单张），高阶功能请切 V4.5
              </Text>
              <Action theme={t} compact primary label="切 V4.5" onPress={() => selectModel("v45_full")} />
            </View>
          ) : null}

          {/* Generation Mode Segmented */}
          <Segmented
            theme={t}
            value={genOp()}
            items={[
              { id: "t2i", label: "文生图" },
              { id: "i2i", label: r.allowEdits ? "图生图" : "图生图 · V4.5", disabled: !r.allowEdits },
              { id: "inpaint", label: r.allowEdits ? "局部重绘" : "重绘 · V4.5", disabled: !r.allowEdits },
            ]}
            onChange={v => genOp.set(v)}
          />

          {/* NovelAI Model 2x2 Selector */}
          <View style={{ display: "grid", gridTemplateColumns: "repeat(2, minmax(0, 1fr))", gap: 5 }}>
            {(["v5_full", "v5_curated", "v45_full", "v45_curated"] as NovelAiModel[]).map(m => (
              <Action
                theme={t}
                compact
                selected={naiModel() === m}
                bordered={naiModel() !== m}
                label={MODEL_LABELS[m].replace("NovelAI ", "")}
                onPress={() => selectModel(m)}
              />
            ))}
          </View>

          {genOp() !== "t2i" ? (
            <View style={{ gap: 7 }}>
              <CapsuleSlider
                theme={t}
                height={32}
                label={genOp() === "inpaint" ? "重绘强度" : "图生图强度"}
                valueText={imgStrength().toFixed(2)}
                value={imgStrength()}
                min={0.05}
                max={1}
                step={0.05}
                onChange={v => imgStrength.set(Math.round(v * 20) / 20)}
              />
              {genOp() === "i2i" ? (
                <CapsuleSlider
                  theme={t}
                  height={32}
                  label="噪点 Noise"
                  valueText={imgNoise().toFixed(2)}
                  value={imgNoise()}
                  min={0}
                  max={0.95}
                  step={0.05}
                  onChange={v => imgNoise.set(Math.round(v * 20) / 20)}
                />
              ) : (
                <View style={{ ...row, justifyContent: "space-between" }}>
                  <Text style={{ fontSize: 11.5, color: t.inkSoft }}>局部放大重绘（Focused）</Text>
                  <IosSwitch theme={t} checked={focusedInpaint()} label="局部放大重绘" onChange={v => focusedInpaint.set(v)} />
                </View>
              )}
            </View>
          ) : null}

          {naiModel() === "v5_full" ? (
            <View style={{ ...row, justifyContent: "space-between", opacity: r.allowEffort ? 1 : 0.5 }}>
              <Text style={{ fontSize: 11.5, color: t.inkSoft, flex: 1 }}>
                {gateway() === "langbai" ? "Effort（V5 Medium 独立模型）" : r.allowEffort ? "Effort 档位（V5 Full）" : "Effort（YesNAI 未开放）"}
              </Text>
              <View style={{ width: 132 }}>
                <Segmented
                  theme={t}
                  value={effort()}
                  items={[
                    { id: "high", label: "High", disabled: !r.allowEffort },
                    { id: "medium", label: "Medium", disabled: !r.allowEffort },
                  ]}
                  onChange={v => {
                    effort.set(v);
                    if (v === "medium") steps.set(14);
                  }}
                />
              </View>
            </View>
          ) : null}

          {/* 3 Visual Aspect Ratio Cards */}
          <View style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: 6 }}>
            {([
              { id: "832x1216", label: "竖幅", sub: "832×1216", bw: 13, bh: 19 },
              { id: "1024x1024", label: "方形", sub: "1024×1024", bw: 16, bh: 16 },
              { id: "1216x832", label: "横幅", sub: "1216×832", bw: 19, bh: 13 },
            ] as const).map(item => {
              const active = ratio() === item.id;
              return (
                <Button
                  accessibilityLabel={`${item.label} ${item.sub}`}
                  selected={active}
                  onPress={() => ratio.set(item.id)}
                  style={{
                    borderRadius: 10,
                    borderWidth: 1,
                    borderColor: active ? t.purple : t.edge,
                    backgroundColor: active ? t.tint : t.inputBg,
                    paddingVertical: 7,
                    paddingHorizontal: 4,
                    alignItems: "center",
                    gap: 3,
                  }}
                >
                  <View
                    style={{
                      width: item.bw,
                      height: item.bh,
                      borderRadius: 3,
                      borderWidth: 1.5,
                      borderColor: active ? t.purple : t.inkSoft,
                    }}
                  />
                  <Text style={{ fontSize: 11.5, fontWeight: active ? 600 : 500, color: active ? t.purple : t.inkSoft }}>
                    {item.label}
                  </Text>
                  <Text style={{ fontSize: 10, color: t.muted }}>{item.sub}</Text>
                </Button>
              );
            })}
          </View>

          {/* CFG & Steps Control-Center Capsule Sliders */}
          <View style={{ ...row, gap: 7 }}>
            <View style={{ flex: 1 }}>
              <CapsuleSlider
                theme={t}
                label="CFG"
                valueText={cfg().toFixed(1)}
                value={cfg()}
                min={1}
                max={12}
                step={0.5}
                onChange={v => cfg.set(Math.round(v * 10) / 10)}
              />
            </View>
            <View style={{ flex: 1 }}>
              <CapsuleSlider
                theme={t}
                label="步数"
                valueText={String(effSteps)}
                value={effSteps}
                min={12}
                max={r.maxSteps}
                step={1}
                disabled={isMed}
                onChange={v => steps.set(Math.round(v))}
              />
            </View>
          </View>

          {/* Quality Mode */}
          <View style={{ ...row, justifyContent: "space-between" }}>
            <Text style={{ fontSize: 11.5, color: t.inkSoft }}>自动质量词</Text>
            <View style={{ width: 152 }}>
              <Segmented
                theme={t}
                value={isV5 ? qualityMode() : (qualityMode() === "off" ? "off" : "standard")}
                items={isV5
                  ? [{ id: "standard", label: "标准" }, { id: "light", label: "轻度" }, { id: "off", label: "关" }]
                  : [{ id: "standard", label: "开启" }, { id: "off", label: "关闭" }]}
                onChange={v => qualityMode.set(v)}
              />
            </View>
          </View>

          {/* V5 Complexity */}
          {isV5 ? (
            <View style={{ ...row, justifyContent: "space-between" }}>
              <Text style={{ fontSize: 11.5, color: t.inkSoft }}>复杂度（V5）</Text>
              <View style={{ ...row, gap: 3 }}>
                {([["none", "无"], ["low", "低"], ["medium", "中"], ["high", "高"], ["ultra", "极高"]] as const).map(([k, lbl]) => (
                  <Action
                    theme={t}
                    compact
                    primary={complexityTag() === k}
                    bordered={complexityTag() !== k}
                    label={lbl}
                    onPress={() => complexityTag.set(k)}
                  />
                ))}
              </View>
            </View>
          ) : null}

          {/* Batch Count */}
          <View style={{ ...row, justifyContent: "space-between" }}>
            <Text style={{ fontSize: 11.5, color: t.inkSoft }}>
              {`出图数量${r.maxSamples === 1 ? "（单张）" : ""}`}
            </Text>
            <View style={{ width: 156 }}>
              <Segmented
                theme={t}
                value={String(Math.min(samples(), r.maxSamples))}
                items={[1, 2, 3, 4].map(n => ({ id: String(n), label: `${n}张`, disabled: n > r.maxSamples }))}
                onChange={v => samples.set(Number(v))}
              />
            </View>
          </View>
        </View>

        {/* Collapsible Advanced Sampling Card */}
        <View style={panelStyle(t)}>
          <Button
            accessibilityLabel="切换高级采样展开状态"
            onPress={() => advSamplingOpen.update(v => !v)}
            style={{ flexDirection: "row", alignItems: "center", justifyContent: "space-between", paddingVertical: 2 }}
          >
            <Text style={{ fontSize: 11.5, fontWeight: 600, color: t.muted }}>
              高级采样（采样器 · Rescale · Seed · Variety+）
            </Text>
            <Text style={{ fontSize: 11.5, fontWeight: 600, color: t.muted }}>
              {advSamplingOpen() ? "收起 ▴" : "展开 ▾"}
            </Text>
          </Button>
          {advSamplingOpen() ? (
            <View style={{ gap: 8 }}>
              <View style={{ ...row, gap: 4 }}>
                {(["Euler Ancestral", "DPM++ 2M SDE", "DDIM"] as const).map(s => (
                  <Action
                    theme={t}
                    compact
                    selected={sampler() === s}
                    bordered={sampler() !== s}
                    disabled={isMed}
                    label={s === "Euler Ancestral" ? "Euler A" : s}
                    onPress={() => sampler.set(s)}
                  />
                ))}
              </View>
              <View style={{ ...row, justifyContent: "space-between" }}>
                <Text style={{ fontSize: 11.5, color: t.inkSoft }}>Seed</Text>
                <Input
                  accessibilityLabel="Seed"
                  value={seed()}
                  placeholder="Seed 随机"
                  onChange={({ value }) => seed.set(value)}
                  style={{
                    width: 140,
                    height: 29,
                    paddingHorizontal: 8,
                    borderRadius: 7,
                    borderWidth: 1,
                    borderColor: t.edge,
                    backgroundColor: t.inputBg,
                    fontSize: 12,
                    color: t.ink,
                  }}
                />
              </View>
              <CapsuleSlider
                theme={t}
                height={30}
                label="CFG Rescale"
                valueText={cfgRescale().toFixed(2)}
                value={cfgRescale()}
                min={0}
                max={1}
                step={0.05}
                disabled={isMed}
                onChange={v => cfgRescale.set(Math.round(v * 20) / 20)}
              />
              <View style={{ ...row, justifyContent: "space-between" }}>
                <Text style={{ fontSize: 11.5, color: t.inkSoft }}>Noise Schedule</Text>
                <View style={{ ...row, gap: 3 }}>
                  {(["karras", "exponential", "polyexponential"] as const).map(ns => (
                    <Action
                      theme={t}
                      compact
                      selected={noiseSchedule() === ns}
                      bordered={noiseSchedule() !== ns}
                      label={ns === "polyexponential" ? "PolyExp" : ns === "exponential" ? "Exp" : "Karras"}
                      onPress={() => noiseSchedule.set(ns)}
                    />
                  ))}
                </View>
              </View>
              <View style={{ ...row, justifyContent: "space-between" }}>
                <Text style={{ fontSize: 11.5, color: t.inkSoft }}>Variety+ (skip_cfg_above_sigma)</Text>
                <IosSwitch theme={t} checked={varietyPlus()} label="Variety+" onChange={v => varietyPlus.set(v)} />
              </View>
            </View>
          ) : null}
        </View>
      </View>
    );
  }

  function renderPropsTab(t: ThemePalette) {
    const art = activeArt();
    const preview = image();
    const activeRefs = refMode() === "precise"
      ? preciseRefs().filter(x => x.enabled).length
      : vibeRefs().filter(x => x.enabled).length;
    const ps = getEffectivePayloadSummary({
      gateway: gateway(),
      model: naiModel(),
      effort: effort(),
      op: genOp(),
      samples: samples(),
      refMode: refMode(),
      activeRefs,
      minimalPayload: minimalPayload(),
      strictSchemaFilter: strictSchemaFilter(),
    });

    return (
      <View style={{ gap: 10 }}>
        <View style={panelStyle(t)}>
          <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>当前图像属性</Text>
          {([
            ["文件名", preview?.title ?? (props.sample ? art.name : "—")],
            ["原始分辨率", preview || !props.sample ? "—" : art.ratio.replace("x", " × ")],
            ["生成模型", preview || !props.sample ? history()?.model ?? "—" : MODEL_LABELS[art.model]],
            ["CFG / Steps", preview || !props.sample ? "—" : `${art.cfg} / ${art.steps}`],
            ["Seed", preview || !props.sample ? "—" : art.seed],
          ] as const).map(([k, v]) => (
            <View style={{ ...row, justifyContent: "space-between" }}>
              <Text style={{ fontSize: 11.5, color: t.muted }}>{k}</Text>
              <Text style={{ fontSize: 11.5, fontWeight: 600, color: t.ink }}>{v}</Text>
            </View>
          ))}
          <Action theme={t} primary label="套用此图参数到工作台" disabled={props.sample ? preview!==null : !history() || !editor.clean() || editing() || running()} onPress={()=>props.sample?applyArtParams(art):restoreHistory()} />
          {history() ? <Text style={{fontSize:11,color:t.muted,userSelect:"text"}}>{"请求："+history()!.operationId+"\n"+history()!.details}</Text>:
           historyNote()?<Text style={{fontSize:11,color:t.muted}}>{historyNote()}</Text>:null}
        </View>

        {props.sample ? <View style={panelStyle(t)}>
          <View style={{ ...row, justifyContent: "space-between" }}>
            <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>当前接口发包预览</Text>
            <Action theme={t} compact bordered label="兼容设置" onPress={() => openSettings("compat")} />
          </View>
          <View
            style={{
              backgroundColor: t.dark ? "rgba(0,0,0,0.32)" : "rgba(15,23,42,0.05)",
              borderRadius: 10,
              borderWidth: 1,
              borderColor: t.edge,
              padding: 9,
              gap: 4,
            }}
          >
            <Text style={{ fontSize: 11, color: t.inkSoft, userSelect: "text" }}>{`接入站：${ps.profile.name} (${ps.profile.baseUrl})`}</Text>
            <Text style={{ fontSize: 11, color: t.inkSoft, userSelect: "text" }}>{`鉴权头：Authorization: Bearer ${ps.profile.tokenPrefix}`}</Text>
            <Text style={{ fontSize: 11, color: t.inkSoft, userSelect: "text" }}>{`端点：${ps.profile.endpoint}`}</Text>
            <Text style={{ fontSize: 11, fontWeight: 600, color: t.ink, userSelect: "text" }}>{`模型 ID：${ps.modelId}`}</Text>
            <Text style={{ fontSize: 11, color: t.inkSoft, userSelect: "text" }}>{`出图策略：${ps.batchMode}`}</Text>
            <Text style={{ fontSize: 11, color: t.inkSoft, userSelect: "text" }}>{`询价机制：${ps.quoteNote}`}</Text>
            <Text style={{ fontSize: 11, color: t.inkSoft, userSelect: "text" }}>{`严格过滤：${ps.omitted}`}</Text>
          </View>
        </View> : <Text style={{fontSize:11,color:t.muted}}>{serviceNames[service()]+" · "+selectedModel()}</Text>}
      </View>
    );
  }

  function chips(t:ThemePalette,label:string,values:readonly string[],value:string,set:(v:string)=>void) {
    return <View style={{gap:5}}><Text style={{fontSize:11,color:t.muted}}>{label}</Text>
      <View style={{...row,flexWrap:"wrap",gap:4}}>{values.map(v=><Action theme={t} compact bordered
        label={v} selected={value===v} onPress={()=>set(v)} />)}</View></View>;
  }

  function renderDraft(t:ThemePalette) {
    const detached = !bound();
    // Keep value reactive at the native field, not at the surrounding tab.
    const text = (f:Field) => detached ? localText()[f] : (editor.state()?.text[f] ?? "");
    const field = (f:Field,label:string) => <Input multiline testID={detached?"model-draft-"+f:f}
      accessibilityLabel={label} readonly={editor.busy()} value={text(f)} placeholder={f==="positive"?"描述想画的画面或想修改什么…":"排除的内容…"}
      onCompositionChange={({composing})=> detached ? drafting.set(composing) : editor.compose(f,composing)}
      onChange={({value})=>{if(detached){localText.update(d=>({...d,[f]:value}));ephemeral.add(selectedModel());} else editor.input(f,value);}}
      style={{minHeight:f==="positive"?108:45,padding:8,borderRadius:9,fontSize:13,lineHeight:20,color:t.ink,backgroundColor:t.inputBg}}/>;
    return <View style={{...panelStyle(t),gap:8}}>
      <Text style={{fontSize:12.5,fontWeight:600,color:t.ink}}>{serviceNames[service()]+" · "+(detached?"本模型临时草稿":"项目提示词")}</Text>
      {field("positive","创作描述")}
      {detached && service()==="novelai" ? field("negative","负向提示词"):null}
      {detached ? <View style={{gap:5}}>
        <Text style={{fontSize:11,color:t.muted}}>切换不会替换项目或发送图片。载入后可与 CLI、Agent 一起编辑，并可撤销。</Text>
        <Text style={{fontSize:11,color:t.muted,userSelect:"text"}}>{"将替换的当前提示词："+(editor.state()?.head.positive || "（空）")+"\n负向："+(editor.state()?.head.negative || "（空）")}</Text>
        {bindVersion() !== editor.state()?.head.version ? <Action theme={t} bordered label="重新核对当前项目版本" disabled={!editor.clean() || drafting()}
          onPress={()=>{if(editor.clean())bindVersion.set(editor.state()!.head.version);}}/>:
          <Action theme={t} bordered label="将本模型草稿载入项目" disabled={!editor.clean() || drafting() || !localText().positive.trim()} onPress={async()=>{
            const model=selectedModel(), d={...localText()};
            if (await editor.activate(bindVersion(), d.positive, service()==="novelai"?d.negative:"") && model===selectedModel()) { boundModel.set(model); restorePending.set(false); ephemeral.delete(model); }
          }}/>}
      </View>:editor.state()?.conflicts.includes("positive") ? <View style={{gap:4}}>
        <Text style={{fontSize:11,color:t.alert}}>{"外部版本："+editor.state()!.head.positive}</Text>
        <Action theme={t} bordered label="保留我的" onPress={()=>editor.choose("positive","mine")}/>
        <Action theme={t} bordered label="采用外部版本" onPress={()=>editor.choose("positive","theirs")}/>
      </View>:null}
    </View>;
  }

  const importing = signal(false);
  const importNote = signal("");
  const slotName = (i:number) => "图" + "一二三四五六七八九十".split("").concat(["十一","十二","十三","十四","十五","十六"])[i];
  const referenceLimit = () => service()==="gpt_image" ? 16 : selectedModel()==="gemini-2.5-flash-image" ? 3 : 14;

  function nextReferenceSlot() {
    const items = selectedInputs();
    const gap = items.findIndex((a, i) => a.slot !== i);
    return gap < 0 ? items.length : gap;
  }

  function dragReference(card: Card) {
    return {
      dragValue: card.assetId ?? undefined,
      dragPreview: card.thumbnail ? <Image src={card.thumbnail}
        style={{ width: 64, height: 52, objectFit: "cover", borderRadius: 6 }} /> : undefined,
    };
  }

  function dropArtwork(value: unknown, slot: number) {
    if (service() === "novelai" || preparing() || running() || importing() || review()) return;
    const items = selectedInputs();
    const current = image();
    const placed = items.find(a => a.id === value);
    const card = placed ? { ...placed, assetId: placed.id }
      : current?.assetId === value ? current : recent()?.cards.find(c => c.assetId === value);
    if (!card?.assetId || card.assetId !== value) return;
    if (slot >= referenceLimit()) {
      importNote.set("参考图已满，请拖到指定位置替换");
      return;
    }
    selectedInputs.set(placeReference(items, { slot, id: card.assetId, title: card.title, thumbnail: card.thumbnail }));
    importNote.set("");
  }

  async function dropReferences(uris:string[] | null, index:number) {
    if (preparing() || running() || importing() || review() || service()==="novelai") return;
    if (uris && !uris.length) { importNote.set("请从文件夹拖入本地图片"); return; }
    const before = scope;
    const items = [...selectedInputs()];
    if (index >= referenceLimit()) {
      importNote.set("参考图已满，请移除图片或拖到指定位置替换");
      return;
    }
    const slots = [index];
    for (let i=index+1;i<referenceLimit();i++) {
      if (!items.some(a=>a.slot===i)) slots.push(i);
    }
    importing.set(true);
    let added = 0;
    try {
      if (!uris) {
        importNote.set("请选择本地图片…");
        const uri = await props.studio.chooseReference();
        if (!uri || before !== scope) { importNote.set(""); return; }
        uris = [uri];
      }
      importNote.set("正在导入本地素材…");
      for (const uri of uris.slice(0,slots.length)) {
        if (before !== scope) return;
        try {
          const card = await props.studio.importReference(uri);
          if (before !== scope || !card.assetId) continue;
          const slot = slots[added];
          const existing = items.findIndex(a=>a.slot===slot);
          if (existing>=0) items.splice(existing,1);
          items.push({slot,id:card.assetId,title:card.title,thumbnail:card.thumbnail});
          added++;
        } catch { /* Report skipped files after the batch. */ }
      }
      if (before !== scope) return;
      if (added) { review.set(null); selectedInputs.set(items.sort((a,b)=>a.slot-b.slot)); }
      importNote.set(added === uris.length ? "" : `已添加 ${added} 张，跳过 ${uris.length-added} 张。请检查数量、格式和大小。`);
    } catch {
      importNote.set("无法选择图片，请从文件夹拖入 PNG、JPEG 或 WebP 图片");
    } finally {
      importing.set(false);
      if (before !== scope) importNote.set("");
    }
  }

  function inputAssets(t:ThemePalette) {
    const chosen = selectedInputs(), current=image(), max=referenceLimit();
    const locked = preparing() || importing() || running() || !!review();
    return <View style={{...panelStyle(t),gap:9}}>
      <View style={{...row,justifyContent:"space-between"}}>
        <Text style={{fontSize:13,fontWeight:600,color:t.ink}}>参考图</Text>
        <Text style={{fontSize:11,color:t.muted}}>{chosen.length+" / "+max}</Text>
      </View>
      <View style={{...row,flexWrap:"wrap",gap:8}}>
        {Array.from({length:Math.min(max, Math.max(2,(chosen.at(-1)?.slot ?? -1)+2))},(_,i)=>{
          const item=chosen.find(a=>a.slot===i);
          return <View testID={"reference-slot-"+i} accessibilityLabel={slotName(i)}
            onPress={item || locked ? undefined : () => void dropReferences(null, i)}
            onDrop={({value})=>dropArtwork(value,i)}
            onFileDrop={({uris})=>void dropReferences(uris,i)}
            style={{width:"47%",gap:5,padding:7,backgroundColor:t.inputBg,borderWidth:1,borderColor:t.edge,borderRadius:10}}>
            <View style={{...row,justifyContent:"space-between",height:24}}>
              <Text style={{fontSize:12,fontWeight:600,color:t.ink}}>{slotName(i)}</Text>
              {item ? <Action theme={t} compact label="移除" disabled={locked} onPress={()=>{
                selectedInputs.update(l=>l.filter(a=>a.id!==item.id)); importNote.set("");
              }}/> : null}
            </View>
            <View style={{height:78,justifyContent:"center",alignItems:"center",overflow:"hidden"}}>
              {item?.thumbnail ? <Image src={item.thumbnail} accessibilityLabel={item.title}
                style={{width:"100%",height:"100%",objectFit:"contain",borderRadius:6}}/> :
                <Text style={{fontSize:12,color:t.muted}}>{item?.title ?? "点击选择或拖入图片"}</Text>}
            </View>
          </View>;
        })}
      </View>
      <Text style={{fontSize:11,color:t.muted}}>拖入多张按顺序添加，拖到已有图片上可替换。自动存入本地素材库，点击生成时才上传。单张最多 20 MB。</Text>
      {importNote() ? <Text style={{fontSize:11,color:t.alert}}>{importNote()}</Text> : null}
      <Action theme={t} compact bordered label="加入当前画布图片" disabled={locked || !current?.assetId || chosen.some(a=>a.id===current.assetId) || chosen.length>=max}
        onPress={()=>{const c=image(); if(c?.assetId && !selectedInputs().some(a=>a.id===c.assetId) && selectedInputs().length<max)
          selectedInputs.update(l=>{
            const gap=l.findIndex((a,i)=>a.slot!==i);
            return [...l,{slot:gap<0?l.length:gap,id:c.assetId!,title:c.title,thumbnail:c.thumbnail}].sort((a,b)=>a.slot-b.slot);
          });}}/>
      <Action theme={t} compact bordered label="从图库选择作品" onPress={()=>{scope++;review.set(null);section.set("outputs");}}/>
    </View>;
  }

  function gptResolutionPanel(t: ThemePalette) {
    const p = resolution();
    const patch = (change: Partial<Resolution>) => resolution.update(old => ({ ...old, ...change }));
    const options = <K extends "mode" | "ratio" | "tier",>(key: K, values: readonly Resolution[K][]) =>
      values.map(value => <Action theme={t} compact bordered label={value} selected={p[key] === value}
        onPress={() => {
          const result = output();
          if (value === "自定义" && p.mode !== "自定义" && !result.error && result.size !== "auto") {
            const [width, height] = result.size.split("x");
            setResolution({ ...p, mode: "自定义", width, height });
          } else patch({ [key]: value });
        }} />);
    const field = (key: "width" | "height", label: string) =>
      <Input testID={"gpt-" + key} accessibilityLabel={label} value={key === "width" ? customWidth() : customHeight()}
        onChange={({value}) => (key === "width" ? customWidth : customHeight).set(value)}
        style={{ ...inputFieldStyle(t), width: 88 }} />;
    const ref = p.mode === "跟随参考图" && referenceSize()?.id === followId() ? referenceSize()?.size : null;
    return <View style={{ gap: 6 }}>
      <View style={{ ...row, flexWrap: "wrap", gap: 5 }}>
        <Text style={{ fontSize: 11, color: t.muted }}>分辨率</Text>
        {options("mode", ["自动", "预设", "跟随参考图", "自定义"])}
        {p.mode !== "自动" ? <Action theme={t} compact bordered label="互换宽高"
          disabled={p.mode === "跟随参考图" && !!output().error}
          onPress={() => setResolution(swapSize(currentResolution()))} /> : null}
      </View>
      {p.mode !== "自动" ? <View style={{ ...row, flexWrap: "wrap", gap: 6 }}>
        {p.mode === "预设" ? options("ratio", ratios) : null}
        {p.mode === "自定义" ? <>
          <Text style={{ fontSize: 11, color: t.muted }}>宽</Text>{field("width","输出宽度")}
          <Text style={{ fontSize: 11, color: t.muted }}>高</Text>{field("height","输出高度")}
        </> : options("tier", tiers)}
        {ref ? <Text style={{ fontSize: 11, color: t.muted }}>
          {slotName(selectedInputs()[0].slot) + " " + ref.width + "×" + ref.height + (p.flipped ? " · 已互换" : "")}
        </Text> : null}
        {() => <Text style={{ fontSize: 12, color: output().error ? t.alert : t.purple, fontWeight: 600 }}>
          {output().error || "输出 " + output().size.replace("x","×") + " px"}
        </Text>}
      </View> : null}
    </View>;
  }

  function liveParams(t:ThemePalette) {
    const p=service();
    // Keep drag previews local. Only a completed gesture updates generation settings.
    const stepPreview = signal(untracked(steps));
    const guidancePreview = signal(untracked(cfg));
    return <View style={{...panelStyle(t),gap:11}}>
      {chips(t,"官方模型 ID",liveModels[p],selectedModel(),v=>selectProfile(p,v))}
      {p==="novelai"?<>
        {chips(t,"分辨率",["832x1216","1024x1024","1216x832"],ratio(),v=>ratio.set(v as AspectRatioId))}
        <CapsuleSlider theme={t} label="Guidance" value={guidancePreview()} min={0} max={15} step={0.1}
          valueText={guidancePreview().toFixed(1)} onChange={guidancePreview.set} onChangeEnd={cfg.set}/>
        <CapsuleSlider theme={t} label="Steps" value={stepPreview()} min={1} max={50} step={1}
          valueText={String(stepPreview())} onChange={stepPreview.set} onChangeEnd={v=>steps.set(Math.round(v))}/>
        <Input accessibilityLabel="Seed" placeholder="留空为随机 Seed" value={seed()} onChange={({value})=>seed.set(value)}
          onCompositionChange={({composing})=>drafting.set(composing)} style={inputFieldStyle(t)}/>
        {chips(t,"Sampler",["Euler Ancestral","DPM++ 2M SDE","DDIM"],sampler(),v=>sampler.set(v as ReturnType<typeof sampler>))}
        {chips(t,"Noise Schedule",["karras","exponential","polyexponential"],noiseSchedule(),v=>noiseSchedule.set(v as ReturnType<typeof noiseSchedule>))}
      </>:p==="gpt_image"?<>
        {gptResolutionPanel(t)}
        {chips(t,"质量",["auto","low","medium","high","xhigh","max"],gptQuality(),gptQuality.set)}
        {chips(t,"输出格式",["png","jpeg","webp"],gptFormat(),gptFormat.set)}
      </>:<>
        {chips(t,"画幅比例",["1:1","2:3","3:2","3:4","4:3","4:5","5:4","9:16","16:9","21:9"],googleAspect(),googleAspect.set)}
        {selectedModel()!=="gemini-2.5-flash-image"?chips(t,"输出尺寸",["auto","1K","2K","4K"],googleSize(),googleSize.set):null}
      </>}
    </View>;
  }

  function checkPending(t: ThemePalette) {
    return !recoveryId() && !running() && !review() ? <Action theme={t} compact label="检查本地待保存项" onPress={async()=>{
        try {const ids=await props.studio.pendingImageSaves(); if(!disposed) {pendingSaves.set(ids); generationNote.set(ids.length?"已找到暂存原图；选择对应记录以恢复保存":"没有待恢复的暂存原图");}}
        catch {if(!disposed)generationNote.set("读取本地待保存项失败；没有发送请求");}
      }}/>:null;
  }

  function liveFooter(t:ThemePalette, flow = false) {
    const r=review();
    const view = apiSnapshot()?.image.find(item => item.provider === service());
    const offer = view
      ? { label: view.label, configured: view.configured, message: view.message }
      : { label: "", configured: false, message: apiReadError() ? "读取失败，请打开设置重试" : "正在读取本机配置…" };
    const generate = <Action theme={t} primary pill label={running()?"等待实际结果…":apiSnapshot()?.confirmGeneration?"核对并生成":"生成图像"}
        disabled={(service() === "gpt_image" && !!output().error) || importing() || preparing() || running() || !offer.configured || !bound() || !editor.clean() || editing() || !editor.state()?.head.positive.trim()}
        onPress={()=>void prepareGeneration()}/>;
    return <View style={{gap:6}}>
      <View style={{...row,justifyContent:"space-between",gap:6}}>
        <Text style={{fontSize:11,flex:1,color:offer.configured?t.muted:t.alert,userSelect:"text"}}>{(offer.label || serviceNames[service()]+" 官方")+" · "+offer.message}</Text>
        {!offer.configured ? <Action theme={t} compact bordered label="去设置" onPress={() => openSettings(service())} /> : null}
        {flow && !r ? <View style={{width: 136}}>{generate}</View> : null}
      </View>
      {r?<View style={{...panelStyle(t),gap:6}}>
        <Text style={{fontSize:12,fontWeight:600,color:t.ink}}>确认发送到 {r.request.relay || serviceNames[service()]+" 官方"} · 1 次请求</Text>
        <Scroll style={{maxHeight:110}} contentStyle={{gap:3}}>
          <Text style={{fontSize:11,color:t.ink,userSelect:"text"}}>{r.request.model+"\n"+r.request.positive+(r.request.negative?"\n负向："+r.request.negative:"")+"\n图片："+(r.inputs || "不发送图片")+"\n"+r.quote}</Text>
          <Text style={{fontSize:10,color:t.muted,userSelect:"text"}}>{JSON.stringify(r.request)}</Text>
        </Scroll>
        <View style={{...row,gap:6}}><Action theme={t} compact bordered label="取消发送" onPress={async()=>{
          review.set(null);
          if (r.request.operationId.startsWith("mcp-review-")) {
            try { await props.studio.closeAgentImageReview(r.request.operationId,r.request.expectedVersion,false); }
            catch (e) { if (!disposed) generationNote.set(String(e)); }
          }
        }}/>
          <Action theme={t} compact primary label="授权并发送一次" disabled={running() || !editor.clean() || editing()} onPress={()=>void dispatchGeneration()}/></View>
      </View>:flow ? null : generate}
      {!r && !running() && !preparing() && bound() ? <Action theme={t} compact bordered
        label="核对 MCP 生图申请" onPress={async()=>{
          try {
            const version = editor.state()?.head.version;
            if (!version) return;
            const id = await props.studio.pendingAgentImageReview(version);
            if (disposed) return;
            if (id) await prepareGeneration(true,id,version);
            else generationNote.set("当前提示词没有待核对的 MCP 生图申请。");
          } catch (e) { if (!disposed) generationNote.set(String(e)); }
        }}/> : null}
      {pendingSaves().map(id=><Action theme={t} compact bordered label={"选择待保存："+id} onPress={()=>recoveryId.set(id)}/>)}
      {!flow ? checkPending(t) : null}
      {recoveryId()?<Action theme={t} compact bordered label="仅核对或恢复本地保存" disabled={running()} onPress={async()=>{
        if (running()) return; running.set(true);
        try { const saved=await props.studio.resumeImageSave(recoveryId());
          if(!disposed) {generationNote.set(saved.message); if(saved.card){pendingSaves.update(ids=>ids.filter(id=>id!==recoveryId()));recoveryId.set("");}}
        } catch {if(!disposed) generationNote.set("未找到可恢复的本地回执；没有重新发送");}
        finally {if(!disposed) running.set(false);}
      }}/>:null}
      {generationNote()?<Text style={{fontSize:11,color:t.inkSoft,userSelect:"text"}}>{generationNote()}</Text>:null}
    </View>;
  }

  // ===== Right Single Inspector (always open in Illustration & Comic) =====
  const taskText = signal("");
  const turns = signal<{user:string;answer:string;steps:string[]}[]>([]);
  const progress = signal<string[]>([]);
  const thinking = signal(false);
  const agentNote = signal("");
  const proposal = signal<{before:string;positive:string;negative:string;undoTarget?:string}|null>(null);
  const studioDraft = signal<{raw:string; description:string; panel:boolean}|null>(null);
  const directProvider = props.sample ? null : Studio.directProvider();
  async function agentImage(version:string) {
    if (review() || preparing() || running() || !bound() || !editor.clean() || editing() ||
        editor.state()?.head.version !== version) {
      agentNote.set("请先完成当前操作，再重新申请生图");
      return;
    }
    if (directProvider !== service()) {
      section.set("illustration");
      assistantOpen.set(false);
      await prepareGeneration(true, undefined, version);
      return;
    }
    running.set(true);
    agentNote.set("正在使用一次性授权生成图片…");
    const prior = image();
    try {
      const receipt = await props.studio.directImage(version, service());
      if (disposed) return;
      agentNote.set(receipt.message);
      if (receipt.card && image() === prior && editor.state()?.head.version === version && editor.clean())
        image.set(receipt.card);
    } catch (e) {
      if (!disposed) agentNote.set(String(e));
    } finally { if (!disposed) running.set(false); }
  }
  const applyingStudioDraft = signal(false);
  const offlineBriefOpen = signal(false);
  let agentEpoch = 0;
  function newSession() {
    agentEpoch++;
    props.studio.resetAgent();
    turns.set([]); proposal.set(null); studioDraft.set(null); progress.set([]); thinking.set(false);
    agentNote.set(""); taskText.set(""); offlineBriefOpen.set(false);
  }
  function agentContext() {
    const state = editor.state();
    const source = bound() ? state?.text : localText();
    return {model:selectedModel(), novelai:service()==="novelai", bound:bound(),
      version:state?.head.version, positive:source?.positive ?? "",
      negative:service()==="novelai" ? source?.negative ?? "" : ""};
  }
  async function askAgent() {
    const chat = apiSnapshot()?.chat;
    const instruction = taskText().trim();
    if (!instruction || thinking() || proposal() || studioDraft() || applyingStudioDraft() || editing() || !editor.clean() || running()) return;
    if (instruction === "/生图" && !props.sample && bound()) {
      const version = editor.state()?.head.version;
      if (version) { taskText.set(""); await agentImage(version); }
      return;
    }
    if (!chat?.configured) {
      agentNote.set("尚未配置对话模型，请先在顶栏「设置」中配置");
      return;
    }
    const epoch = ++agentEpoch;
    const context = agentContext();
    const before = JSON.stringify(context);
    thinking.set(true); progress.set([]); agentNote.set(""); taskText.set("");
    let timer:ReturnType<typeof setTimeout>|undefined;
    const poll = () => {
      if (disposed || epoch !== agentEpoch || !thinking()) return;
      const delta=props.studio.agentProgress(progress().length);
      if(delta.length)progress.set([...progress(),...delta]);
      timer=setTimeout(poll,350);
    };
    try {
      const pending = props.studio.askAgent({projectVersion:context.bound?context.version:undefined,model:context.model, novelai:context.novelai,
        positive:context.positive, negative:context.negative, instruction,
        endpoint:chat.baseUrl, chatModel:chat.model});
      timer=setTimeout(poll,350);
      const reply = await pending;
      if (disposed || epoch !== agentEpoch) return;
      turns.update(list=>[...list.slice(-7),{user:instruction,answer:reply.text,steps:reply.steps}]);
      if (reply.panelNoteDraft != null) {
        const draft = JSON.parse(reply.panelNoteDraft);
        studioDraft.set({raw:reply.panelNoteDraft, panel:true, description:`分镜 ${draft.panelId} · 备注
${draft.note || "（清空备注）"}`});
      }
      if (reply.assetMarkDraft != null) {
        const mark=JSON.parse(reply.assetMarkDraft);
        studioDraft.set({raw:reply.assetMarkDraft,panel:false,description:`作品 ${mark.assetId} · ${mark.favorite?"收藏":"不收藏"} · ${mark.stars}/5 星`});
      }
      if (reply.generationReviewVersion != null) {
        if (reply.generationReviewVersion !== context.version || before !== JSON.stringify(agentContext())) {
          agentNote.set("提示词已变，请重新核对后再申请。");
        } else {
          if (context.version) await agentImage(context.version);
        }
      }
      if (reply.positive != null) {
        proposal.set({before,undoTarget:reply.undoTarget??undefined, positive:reply.positive,negative:reply.negative ?? context.negative});
      }
    } catch (err) {
      if (!disposed && epoch===agentEpoch) {
        taskText.set(instruction);
        agentNote.set(err instanceof Error ? err.message : String(err));
      }
    } finally {
      if(timer!==undefined)clearTimeout(timer);
      if (!disposed && epoch===agentEpoch) thinking.set(false);
    }
  }

  async function confirmStudioDraft() {
    const draft=studioDraft();
    if (!draft || applyingStudioDraft()) return;
    applyingStudioDraft.set(true);
    try {
      if (draft.panel) await props.studio.approvePanelNote(draft.raw);
      else await props.studio.approveAgentAssetMark(draft.raw);
      if (!disposed && studioDraft() === draft) {
        studioDraft.set(null);
        props.studio.agentOutcome(true);
        agentNote.set(draft.panel ? "分镜备注已保存" : "作品评分已更新");
      }
    } catch (e) {
      if (!disposed && studioDraft() === draft) {
        agentNote.set(String(e));
        studioDraft.set(null);
      }
    } finally { if(!disposed) applyingStudioDraft.set(false); }
  }

  async function decideProposal(accept:boolean) {
    const draft = proposal();
    if (!draft || editor.busy()) return;
    const ctx = agentContext();
    if (accept) {
      if (!editor.clean() || editing() || running() || draft.before !== JSON.stringify(ctx) || !ctx.version) {
        agentNote.set("内容已变化，请放弃旧提案并重新发送任务"); return;
      }
      if (ctx.bound) {
        if (!await editor.approve(ctx.version,draft.positive,ctx.novelai?draft.negative:undefined,draft.undoTarget)) {
          agentNote.set("项目版本已变化，未应用提案"); return;
        }
      } else {
        localText.set({positive:draft.positive,negative:draft.negative});
        ephemeral.add(ctx.model);
      }
      review.set(null);
    }
    if (proposal()!==draft) return;
    props.studio.agentOutcome(accept);
    proposal.set(null);
    agentNote.set(accept ? (draft.undoTarget?"已撤销项目提示词修改":ctx.bound ? "已应用到项目提示词" : "已应用到临时草稿") : "已放弃提案");
  }

  const AGENT_STARTERS = [
    { label: "优化光影与氛围", prompt: "帮我优化当前画面的光影与氛围" },
    { label: "补充构图细节", prompt: "帮我补充构图层次和画面细节" },
    { label: "精简冗余词条", prompt: "帮我精简当前提示词里的冗余词条" },
  ] as const;

  function renderAgentStream(t:ThemePalette) {
    const list = turns();
    const draft = proposal();
    const note = agentNote();
    const isThinking = thinking();
    const isEmpty = list.length === 0 && !isThinking && !draft;

    return <View style={{gap:10}}>
      {isEmpty ? <View style={{paddingVertical:20,gap:12}}>
        <Text style={{fontSize:12.5,lineHeight:19,color:t.muted}}>
          聊聊画面构思，或让我帮你润色当前提示词
        </Text>
        <View style={{...row,flexWrap:"wrap",gap:6}}>
          {AGENT_STARTERS.map(item=><Button
            accessibilityLabel={item.label}
            onPress={()=>taskText.set(item.prompt)}
            style={{
              paddingHorizontal:10,
              paddingVertical:6,
              borderRadius:999,
              borderWidth:1,
              borderColor:t.edge,
              backgroundColor:t.cardBg,
            }}
          >
            <Text style={{fontSize:11.5,color:t.inkSoft}}>{item.label}</Text>
          </Button>)}
        </View>
      </View> : null}

      {list.map(turn=><View style={{gap:8}}>
        <View style={{
          alignSelf:"flex-end",
          maxWidth:"86%",
          backgroundColor:t.tint,
          borderWidth:1,
          borderColor:t.dark ? "rgba(124,108,242,0.34)" : "rgba(104,88,220,0.22)",
          borderRadius:14,
          borderBottomRightRadius:4,
          paddingHorizontal:11,
          paddingVertical:8,
        }}>
          <Text style={{fontSize:12.5,lineHeight:19,color:t.ink,userSelect:"text"}}>{turn.user}</Text>
        </View>
        <View style={{
          alignSelf:"flex-start",
          maxWidth:"94%",
          backgroundColor:t.cardBg,
          borderWidth:1,
          borderColor:t.edge,
          borderRadius:14,
          borderBottomLeftRadius:4,
          paddingHorizontal:11,
          paddingVertical:9,
          gap:5,
        }}>
          {turn.steps.length ? <Text style={{fontSize:11,lineHeight:16,color:t.muted}}>{turn.steps.join("\n")}</Text>:null}
          <Text style={{fontSize:12.5,lineHeight:19,color:t.ink,userSelect:"text"}}>{turn.answer}</Text>
        </View>
      </View>)}

      {isThinking ? <View style={{
        alignSelf:"flex-start",
        maxWidth:"90%",
        backgroundColor:t.cardBg,
        borderWidth:1,
        borderColor:t.edge,
        borderRadius:14,
        borderBottomLeftRadius:4,
        paddingHorizontal:11,
        paddingVertical:8,
      }}>
        <Text style={{fontSize:12,lineHeight:18,color:t.purple}}>{progress().join("\n") || "正在思考…"}</Text>
      </View> : null}

      {draft ? <View style={{...panelStyle(t),gap:7}}>
        <Text style={{fontSize:11.5,fontWeight:600,color:t.ink}}>{draft.undoTarget?"撤销第 "+draft.undoTarget+" 版后将恢复":bound()?"建议更新项目提示词":"建议更新当前模型草稿"}</Text>
        <Text style={{fontSize:12,lineHeight:18,color:t.ink,userSelect:"text"}}>{draft.positive}</Text>
        {(draft.undoTarget||service()==="novelai")?<Text style={{fontSize:12,lineHeight:18,color:t.inkSoft,userSelect:"text"}}>{"负向："+(draft.negative||"空")}</Text>:null}
        <View style={{...row,gap:8}}>
          <Action theme={t} compact bordered label="放弃提案" disabled={editor.busy()} onPress={()=>void decideProposal(false)}/>
          <Action theme={t} compact primary label={draft.undoTarget?"确认撤销":"应用提案"} disabled={editor.busy()} onPress={()=>void decideProposal(true)}/>
        </View>
      </View> : null}

      {note ? <View style={{
        paddingHorizontal:10,
        paddingVertical:6,
        borderRadius:10,
        backgroundColor:t.wash,
        borderWidth:1,
        borderColor:t.edge,
      }}>
        <Text style={{fontSize:11.5,lineHeight:17,color:t.inkSoft,userSelect:"text"}}>{note}</Text>
      </View> : null}
    </View>;
  }

  function renderOfflineBriefCard(t:ThemePalette) {
    return <View style={{...panelStyle(t),gap:8}}>
      <View style={{...row,justifyContent:"space-between"}}>
        <Text style={{fontSize:12.5,fontWeight:600,color:t.ink}}>离线写词档案</Text>
        {!props.sample ? <Action theme={t} compact bordered label="返回对话" onPress={()=>offlineBriefOpen.set(false)}/> : null}
      </View>
      {props.sample ? <Segmented
        theme={t}
        value={writerModel()}
        items={[
          { id: "novelai", label: "NovelAI", disabled: editor.busy() || running() },
          { id: "anima", label: "Anima", disabled: editor.busy() || running() },
        ]}
        onChange={v => writerModel.set(v)}
      /> : <Text style={{fontSize:11,color:t.muted}}>{service()==="novelai"?"NovelAI 标签写词":"自然语言写词"}</Text>}
      <Input
        testID="brief"
        accessibilityLabel="写词要求"
        multiline
        value={brief()}
        autoCorrect={false}
        autoCapitalize="none"
        placeholder={props.sample || service()==="novelai" ? "质量：masterpiece\n画师：\n角色：\n主体：\n标签：\n负面：" : "主体：描述画面和创作意图"}
        onCompositionChange={({ composing }) => drafting.set(composing)}
        onChange={({ value }) => brief.set(value)}
        style={{
          minHeight: 150,
          padding: 9,
          borderRadius: 9,
          borderWidth: 1,
          borderColor: t.edge,
          backgroundColor: t.inputBg,
          fontSize: 13,
          lineHeight: 20,
          color: t.ink,
        }}
      />
      <Action
        theme={t}
        primary
        pill
        label="填写提示词"
        disabled={!editor.clean() || !brief().trim() || drafting() || running() || (!props.sample && !bound())}
        onPress={() => {
          if (!props.sample && !bound()) return;
          editor.brief(props.sample ? writerModel() : service()==="novelai" ? "novelai" : "natural", brief());
          offlineBriefOpen.set(false);
          assistantOpen.set(false);
          inspectorTab.set("prompt");
        }}
      />
    </View>;
  }

  function renderRightInspector(t: ThemePalette) {
    // In-place Assistant View (replaces inspector, never side-by-side)
    if (assistantOpen()) {
      const showOfflineOnly = props.sample || (offlineBriefOpen() && bound());
      return (
        <View
          style={{
            ...island(t, 18),
            width: t.inspectorWidth,
            marginTop: 10,
            marginRight: 12,
            marginBottom: 12,
            overflow: "hidden",
          }}
        >
          <View style={{ paddingHorizontal: 12, paddingVertical: 10, borderBottomWidth: 1, borderColor: t.edge, gap: 2 }}>
            <View style={{ ...row, justifyContent: "space-between", gap: 6 }}>
              <Text style={{ fontSize: 13.5, fontWeight: 600, color: t.ink }}>创作助手</Text>
              <View style={{ ...row, gap: 6 }}>
                {!props.sample ? <Action
                  theme={t}
                  compact
                  bordered
                  label={thinking() ? "停止" : "新对话"}
                  accessibilityLabel={thinking() ? "停止并清空" : "新对话"}
                  onPress={newSession}
                /> : null}
                <Action theme={t} compact bordered label="返回工作栏" onPress={() => assistantOpen.set(false)} />
              </View>
            </View>
            <Text style={{ fontSize: 11, color: t.muted }}>{(props.sample ? MODEL_LABELS[naiModel()] : selectedModel())+
              (bound()&&editor.state()?" · 项目 v"+editor.state()!.head.version+
                (editor.origin()==="mcp"?" · MCP 更新":editor.origin()==="agent"?" · 助手更新":""):" · 临时草稿")}</Text>
          </View>

          <Scroll testID="agent-stream" style={{ flex: 1, minHeight: 0 }} contentStyle={{ padding: 12, gap: 10 }}>
            {() => showOfflineOnly ? renderOfflineBriefCard(t) : renderAgentStream(t)}
          </Scroll>

          {!props.sample && !offlineBriefOpen() ? (
            <View
              testID="agent-composer"
              style={{
                padding: 10,
                borderTopWidth: 1,
                borderColor: t.edge,
                backgroundColor: t.glass,
              }}
            >
              {() => {
                const mark=studioDraft();
                return mark ? <View style={{...panelStyle(t),padding:10,gap:6}}>
                  <Scroll style={{maxHeight:120}}><Text style={{fontSize:12,color:t.ink}}>{mark.description}</Text></Scroll>
                  <View style={{...row,gap:6}}>
                    <Action theme={t} compact bordered label="取消" disabled={applyingStudioDraft()} onPress={()=>{studioDraft.set(null);props.studio.agentOutcome(false);}}/>
                    <Action theme={t} compact primary label={mark.panel?"保存分镜备注":"应用作品评分"} disabled={applyingStudioDraft()} onPress={()=>void confirmStudioDraft()}/>
                  </View>
                </View> : null;
              }}
              <View
                style={{
                  backgroundColor: t.inputBg,
                  borderWidth: 1,
                  borderColor: t.edge,
                  borderRadius: 14,
                  padding: 8,
                  gap: 6,
                }}
              >
                <Input
                  testID="agent-task"
                  accessibilityLabel="创作任务"
                  multiline
                  placeholder={directProvider === service() ? "已预授权一次直出，输入 /生图 使用已保存提示词" : "问我画面构思，或输入 /生图 核对参数…"}
                  value={taskText()}
                  readonly={thinking()}
                  onChange={({ value }) => taskText.set(value)}
                  onCompositionChange={({ composing }) => drafting.set(composing)}
                  style={{
                    minHeight: 58,
                    maxHeight: 132,
                    padding: 2,
                    fontSize: 12.5,
                    lineHeight: 19,
                    color: t.ink,
                    backgroundColor: "transparent",
                    borderWidth: 0,
                  }}
                />
                <View style={{ ...row, justifyContent: "space-between", alignItems: "center" }}>
                  <View>
                    {() => bound() ? <Action theme={t} compact label="离线写词" onPress={() => offlineBriefOpen.set(true)} /> : null}
                  </View>
                  <View>
                    {() => <Action
                      theme={t}
                      compact
                      primary
                      pill
                      label={thinking() ? "思考中…" : "发送"}
                      accessibilityLabel="发送任务"
                      onPress={() => void askAgent()}
                      disabled={thinking() || !!proposal() || !!studioDraft() || applyingStudioDraft() || !taskText().trim() || editing() || !editor.clean() || running()}
                    />}
                  </View>
                </View>
              </View>
            </View>
          ) : null}
        </View>
      );
    }

    // Standard 4-Tab Illustration Inspector
    const activeRefCount = (refMode() === "precise"
      ? preciseRefs().filter(x => x.enabled).length
      : vibeRefs().filter(x => x.enabled).length) + characters().length;

    const cost = computed(() => estimateCostDetails({
      gateway: gateway(),
      model: naiModel(),
      effort: effort(),
      op: genOp(),
      ratio: ratio(),
      steps: steps(),
      samples: samples(),
      refMode: refMode(),
      preciseCount: preciseRefs().filter(x => x.enabled).length,
      vibeCount: vibeRefs().filter(x => x.enabled).length,
    }));

    if (!props.sample && service() !== "novelai") {
      return (
        <View
          style={{
            ...glassIslandStyle(t, t.islandRadius, true),
            width: t.inspectorWidth,
            marginTop: LAYOUT.topGap,
            marginRight: LAYOUT.pageMargin,
            marginBottom: LAYOUT.pageMargin,
            overflow: "hidden",
          }}
        >
          <View style={{ ...row, justifyContent: "space-between", padding: 12, borderBottomWidth: 1, borderColor: t.edge }}>
            <Text style={sectionTitleStyle(t)}>图像属性</Text>
            <Action theme={t} compact bordered label="收起" onPress={() => flowPropsOpen.set(false)} />
          </View>
          <Scroll style={{ flex: 1 }} contentStyle={{ padding: 10, paddingBottom: 14 }}>
            {() => renderPropsTab(t)}
            {() => checkPending(t)}
          </Scroll>
        </View>
      );
    }

    return (
      <View
        style={{
          ...glassIslandStyle(t, t.islandRadius, !!activeToken() || inspectorTab() === "params"),
          width: t.inspectorWidth,
          marginTop: LAYOUT.topGap,
          marginRight: LAYOUT.pageMargin,
          marginBottom: LAYOUT.pageMargin,
          overflow: "hidden",
        }}
      >
        {!props.sample ? <View style={{paddingHorizontal:10,paddingTop:8}}>
          <Segmented theme={t} value={service()} items={(Object.keys(serviceNames) as Service[]).map(s=>({id:s,label:serviceNames[s],disabled:editing() || running() || !editor.clean()}))}
            onChange={s=>selectProfile(s,selectedModels()[s])}/>
        </View>:null}
        {/* 4-Tab Segmented Header */}
        <View style={{ padding: 10, borderBottomWidth: 1, borderColor: t.edge }}>
          <Segmented
            theme={t}
            value={inspectorTab()}
            items={[
              { id: "prompt", label: "提示词" },
              { id: "refs", label: service()==="novelai" ? "角色" : "参考图", badge: service()==="novelai" ? activeRefCount : selectedInputs().length },
              { id: "params", label: "参数" },
              { id: "props", label: "属性" },
            ]}
            onChange={v => inspectorTab.set(v)}
          />
        </View>

        {/* Scrollable Tab Body (isolated reactive scope so footer/status changes never remount Input) */}
        <Scroll style={{ flex: 1 }} contentStyle={{ padding: 10, paddingBottom: 14 }}>
          {() => inspectorTab() === "prompt"
            ? (props.sample || (bound() && service()==="novelai") ? renderPromptTab(t) : renderDraft(t))
            : inspectorTab() === "refs"
              ? (service()==="novelai" ? renderRefsTab(t) : inputAssets(t))
              : inspectorTab() === "params"
                ? (props.sample ? renderParamsTab(t) : liveParams(t))
                : renderPropsTab(t)}
        </Scroll>

        {/* Sticky Generate Footer (C3) */}
        <View
          style={{
            padding: 10,
            borderTopWidth: 1,
            borderColor: t.glassBorder,
            backgroundColor: t.glass,
            gap: 7,
          }}
        >
          {props.sample ? <View style={{ ...row, justifyContent: "space-between" }}>
            <Text style={{ fontSize: 11, color: t.muted }}>
              {`${GATEWAY_PROFILES[gateway()].short} · ${genOp() === "t2i" ? "文生图" : genOp() === "i2i" ? "图生图" : "局部重绘"} · ${cost().shownSamples} 张 · ${cost().shownSteps} 步`}
            </Text>
            <View
              style={{
                paddingHorizontal: 8,
                paddingVertical: 2,
                borderRadius: 999,
                backgroundColor: cost().free ? t.okBg : t.tint,
              }}
            >
              <Text style={{ fontSize: 11, fontWeight: 600, color: cost().free ? t.ok : t.purple }}>
                {cost().text}
              </Text>
            </View>
          </View> : null}

          {props.sample ? (
            <View style={{ gap: 5 }}>
              <View style={{ ...row, justifyContent: "space-between" }}>
                <Text style={{ fontSize: 11, fontWeight: 600, color: t.purple }}>离线测试 · 退出清空</Text>
                <Text style={{ fontSize: 11, color: t.muted }}>{running() ? "正在制作测试色卡…" : result()}</Text>
              </View>
              <Button
                accessibilityLabel="生成测试色卡"
                disabled={!canSample()}
                onPress={() => void sampleChart()}
                style={{
                  height: 38,
                  borderRadius: 999,
                  backgroundColor: t.purple,
                  backgroundImage: t.purpleGrad,
                  alignItems: "center",
                  justifyContent: "center",
                  boxShadow: "0 6px 16px rgba(104, 88, 220, 0.28)",
                }}
                disabledStyle={{ opacity: 0.48 }}
              >
                <Text style={{ fontSize: 13.5, fontWeight: 600, color: "#FFFFFF" }}>
                  {running() ? "正在制作测试色卡…" : "生成测试色卡"}
                </Text>
              </Button>
            </View>
          ) : liveFooter(t)}
        </View>
      </View>
    );
  }

  // Fetch one local shelf page only when entering an empty Flow canvas.
  const emptyFlow = computed(() => !props.sample && service() !== "novelai" &&
    section() === "illustration" && !layersOpen() && !image() && !settingsOpen() && !centerOpen());
  const recent = signal<{kind: "outputs" | "materials"; cards: Card[]} | null>(null);
  effect(() => {
    if (!emptyFlow()) return;
    let active = true;
    recent.set(null);
    async function load() {
      for (const kind of ["outputs", "materials"] as const) {
        const page = await props.studio.shelf(kind, "", 0, false);
        if (!active) return;
        const cards = page.cards.filter(c => c.assetId && c.thumbnail).slice(0, 4);
        if (cards.length) { recent.set({ kind, cards }); return; }
      }
    }
    void load().catch(() => { if (active) showToast("最近图片读取失败，可从资产中心打开"); });
    return () => { active = false; };
  });

  function renderFlowStart(t: ThemePalette) {
    const items = recent();
    const locked = editing() || running() || importing() || preparing() || !!review();
    return (
      <View testID="flow-start" style={{ width: "100%", maxWidth: 960, maxHeight: "100%", gap: 8 }}>
        <View style={{ ...row, justifyContent: items ? "space-between" : "center" }}>
          <Text style={sectionTitleStyle(t)}>{items ? items.kind === "outputs" ? "最近作品" : "最近素材" : "拖入参考图，或直接输入创作描述"}</Text>
          <Action theme={t} compact bordered label="从图库选图" disabled={locked}
            onPress={() => section.set(items?.kind ?? "outputs")} />
        </View>
        {items ? <View style={{ ...row, gap: 10, height: 156, flexShrink: 1, minHeight: 0 }}>
          {items.cards.map(item => (
            <View {...(locked ? {} : dragReference(item))} accessibilityLabel={"预览 " + item.title} role="button"
              style={{ flex: 1, minWidth: 0, height: "100%", borderRadius: t.radius, overflow: "hidden",
                backgroundColor: t.cardBg, borderColor: t.cardBorder, borderWidth: 1 }}
              hoverStyle={{ borderColor: t.purple }}
              onPress={locked ? undefined : () => { scope++; image.set(item); result.set(""); compareOpen.set(false); }}>
              <Image src={item.thumbnail!} style={{ width: "100%", height: "100%", objectFit: "cover" }} />
            </View>
          ))}
        </View> : null}
      </View>
    );
  }

  // ===== Central Canvas Stage (Illustration & Comic) =====
  function renderCanvasStage(t: ThemePalette) {
    const art = activeArt();
    const canFold = !props.sample && service() !== "novelai" && !!image()?.assetId &&
      !running() && !preparing() && !importing() && !review() && !recoveryId() &&
      !editor.state()?.conflicts.length;
    const folded = canFold && foldedPreview() === image();
    const variant = art.variant;
    const frameW = ratio() === "1216x832" ? 360 : ratio() === "1024x1024" ? 300 : 268;
    const frameH = ratio() === "1216x832" ? 248 : ratio() === "1024x1024" ? 300 : 374;

    return (
      <View style={{ flex: 1, minWidth: 0, position: "relative", padding: 12, gap: 10 }}>
        {(!emptyFlow() || editor.state()?.previous || editor.state()?.head.undoVersion) ? (
        <View style={{ alignItems: "center", zIndex: 20 }}>
          <View
            style={{
              ...island(t, 999),
              flexDirection: "row",
              alignItems: "center",
              paddingHorizontal: 8,
              paddingVertical: 4,
              gap: 3,
            }}
          >
            {!emptyFlow() ? <>
            <Action theme={t} compact pill label="−" onPress={() => canvas.step(-15)} />
            <Text style={{ fontSize: 11.5, color: t.muted, paddingHorizontal: 5, fontVariant: ["tabular-nums"] }}>
              {() => `${zoom()}%`}
            </Text>
            <Action theme={t} compact pill label="+" onPress={() => canvas.step(15)} />
            <View style={{ width: 1, height: 14, backgroundColor: t.edge, marginHorizontal: 3 }} />
            <Action theme={t} compact pill label="适应窗口" onPress={canvas.fit} />
            </> : null}
            <Action
              theme={t}
              compact
              pill
              icon={compare}
              label="查看前后差异"
              selected={compareOpen()}
              disabled={!editor.state()?.previous}
              onPress={() => compareOpen.update(v => !v)}
            />
            <Action
              theme={t}
              compact
              pill
              icon={undo}
              label="撤销最近的提示词修改"
              disabled={!editor.clean() || !editor.state()?.head.undoVersion}
              onPress={editor.undo}
            />
            {canFold ? <Action theme={t} compact pill label={folded ? "展开创作栏" : "收起创作栏"}
              disabled={editing()} onPress={() => foldedPreview.set(folded ? null : image())} /> : null}
            {props.sample ? <Action theme={t} compact pill selected={directorOpen()}
              label="Director 工具" onPress={() => directorOpen.update(v => !v)} /> : null}
          </View>
        </View>
        ) : null}

        {/* Director Tools Floating Popover */}
        {directorOpen() ? (
          <View style={{ alignItems: "center", zIndex: 25 }}>
            <View
              style={{
                ...island(t, 20),
                backgroundColor: t.glassStrong,
                width: 344,
                padding: 12,
                gap: 9,
              }}
            >
              <View style={{ ...row, justifyContent: "space-between" }}>
                <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>NovelAI Director & 精修工具</Text>
                <Action theme={t} compact bordered label="收起" onPress={() => directorOpen.set(false)} />
              </View>
              <View style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: 6 }}>
                {DIRECTOR_TOOLS.map(tool => (
                  <Button
                    accessibilityLabel={tool.title}
                    onPress={() => { directorOpen.set(false); showToast(`已选择 ${tool.title} (${tool.sub})`); }}
                    style={{
                      paddingVertical: 8,
                      paddingHorizontal: 6,
                      borderRadius: 11,
                      borderWidth: 1,
                      borderColor: t.edge,
                      backgroundColor: t.inputBg,
                      alignItems: "center",
                      gap: 2,
                    }}
                    hoverStyle={{ borderColor: t.purple, backgroundColor: t.tint }}
                  >
                    <Text style={{ fontSize: 11.5, fontWeight: 600, color: t.ink }}>{tool.title}</Text>
                    <Text style={{ fontSize: 9.5, color: t.muted }}>{tool.sub}</Text>
                  </Button>
                ))}
              </View>
              <View style={{ ...row, gap: 6 }}>
                <View style={{ flex: 1 }}>
                  <Action theme={t} primary label="Enhance 精修" onPress={() => { directorOpen.set(false); showToast("已选择 Enhance 1.5× 精修"); }} />
                </View>
                <View style={{ flex: 1 }}>
                  <Action theme={t} bordered label="Upscale 4×" onPress={() => { directorOpen.set(false); showToast("已选择 4× 超分辨率"); }} />
                </View>
              </View>
            </View>
          </View>
        ) : null}

        {/* Center Art Viewport */}
        <View onFileDrop={emptyFlow() ? ({uris}) => void dropReferences(uris, nextReferenceSlot()) : undefined} style={{ flex: 1, minHeight: 0, alignItems: "center", justifyContent: "center", overflow: "hidden" }}>
          {compareOpen() && editor.state()?.previous ? (
            <Scroll style={{ flex: 1, width: "100%" }} contentStyle={{ gap: 10, padding: 8 }}>
              {fields.map(f => (
                <View style={panelStyle(t)}>
                  <Text style={{ fontSize: 12, fontWeight: 600, color: t.purple }}>{labels[f]}</Text>
                  <Text style={{ fontSize: 12, color: t.muted, userSelect: "text" }}>
                    {"修改前  " + (editor.state()?.previous?.[f] || "（空）")}
                  </Text>
                  <Text style={{ fontSize: 13.5, fontWeight: 600, color: t.ink, userSelect: "text" }}>
                    {"当前  " + (editor.state()?.text[f] || "（空）")}
                  </Text>
                </View>
              ))}
            </Scroll>
          ) : image()?.assetId ? canvas.render(t, image()!.title, service() !== "novelai" && !assistantOpen() ? dragReference(image()!) : undefined) : props.sample && image()?.thumbnail ? (
            <View
              style={{
                flex: 1,
                width: "100%",
                alignItems: "center",
                justifyContent: "center",
                transform: [{ scale: zoom() / 100 }],
              }}
            >
              <Image
                testID="output-preview"
                src={image()!.thumbnail!}
                accessibilityLabel={image()!.title}
                style={{ width: "100%", height: "100%", objectFit: "contain", borderRadius: 12 }}
              />
            </View>
          ) : emptyFlow() ? renderFlowStart(t) : !props.sample ? (
            <View style={{ alignItems:"center", gap:8 }}>
              <Text style={{fontSize:14,color:t.muted}}>{image() ? "此图没有可用预览" : "画布尚未选择作品"}</Text>
              <Action theme={t} compact bordered label="从资产中心选择预览" disabled={editing()} onPress={() => section.set("outputs")} />
            </View>
          ) : (
            <View
              style={{
                borderRadius: 16,
                padding: 6,
                backgroundColor: t.glassStrong,
                borderWidth: 1,
                borderColor: t.glassBorder,
                boxShadow: t.glassShadow,
                transform: [{ scale: zoom() / 100 }],
                position: "relative",
                alignItems: "center",
              }}
            >
              <ArtSwatch variant={variant} width={frameW} height={frameH} radius={12} />
              <View style={{ position: "absolute", bottom: 14, alignItems: "center", gap: 6 }}>
                {section() === "illustration" && genOp() === "inpaint" ? (
                  <View style={{ paddingHorizontal: 12, paddingVertical: 5, borderRadius: 999, backgroundColor: t.purple }}>
                    <Text style={{ fontSize: 11, fontWeight: 600, color: "#FFFFFF" }}>
                      {`局部重绘蒙版已激活 · ${focusedInpaint() ? "Focused 放大重绘" : "全图重绘"}`}
                    </Text>
                  </View>
                ) : (
                  <Button
                    accessibilityLabel="从资产中心选择预览"
                    disabled={editing()}
                    onPress={() => section.set("outputs")}
                    style={{
                      flexDirection: "row",
                      alignItems: "center",
                      gap: 6,
                      paddingHorizontal: 12,
                      paddingVertical: 6,
                      borderRadius: 999,
                      backgroundColor: t.glassStrong,
                      borderWidth: 1,
                      borderColor: t.glassBorder,
                    }}
                  >
                    <Image src={gallery} style={{ width: 15, height: 15 }} />
                    <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>从资产中心选择预览</Text>
                  </Button>
                )}
              </View>
            </View>
          )}
        </View>

        {/* Bottom Flow Composer (Nano Banana / GPT Image) or Recent Images Strip (NovelAI) */}
        {section() === "illustration" && !folded ? (
          !props.sample && service() !== "novelai" ? renderFlowComposer(t) : (
            <View
              style={{
                ...island(t, t.radius),
                flexDirection: "row",
                alignItems: "center",
                justifyContent: "space-between",
                padding: 8,
                gap: 10,
              }}
            >
              <View style={{ ...row, gap: 7 }}>
                {(props.sample ? artworks() : []).map(a => {
                  const active = a.id === activeArtId();
                  return (
                    <Button
                      accessibilityLabel={a.name}
                      onPress={() => { activeArtId.set(a.id); image.set(null); }}
                      style={{
                        padding: 2,
                        borderRadius: t.controlRadius,
                        borderWidth: 2,
                        borderColor: active ? t.purple : "transparent",
                      }}
                    >
                      <ArtSwatch variant={a.variant} width={40} height={40} radius={7} />
                    </Button>
                  );
                })}
              </View>
              <View style={{ ...row, gap: 8 }}>
                <View style={{ alignItems: "flex-end" }}>
                  <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>
                    {image()?.title ?? (props.sample ? art.name : "未选择作品")}
                  </Text>
                  <Text style={{ fontSize: 11, color: t.muted }}>
                    {history() ? history()!.model : image() || !props.sample ? "此图无可套用参数" : `${MODEL_LABELS[art.model]} · ${art.ratio.replace("x", "×")}`}
                  </Text>
                </View>
                <Action theme={t} compact primary label="套用参数" disabled={props.sample?image()!==null:!history() || !editor.clean() || editing() || running()} onPress={() => props.sample?applyArtParams(art):restoreHistory()} />
              </View>
            </View>
          )
        ) : null}
      </View>
    );
  }

  // ===== Google Flow-Style Floating Liquid Glass Composer (Nano Banana & GPT Image) =====
  function renderFlowComposer(t: ThemePalette) {
    const p = service();
    const detached = !bound();
    const chosen = selectedInputs();
    const current = image();
    const max = referenceLimit();
    const locked = preparing() || importing() || running() || !!review();
    const slotCount = Math.min(max, Math.max(2, (chosen.at(-1)?.slot ?? -1) + 2));

    const promptValue = () => detached ? localText().positive : (editor.state()?.text.positive ?? "");
    const setPromptValue = (value: string) => {
      if (detached) {
        localText.update(d => ({ ...d, positive: value }));
        ephemeral.add(selectedModel());
      } else {
        editor.input("positive", value);
      }
    };
    const insertSlotRef = (name: string) => {
      const cur = promptValue();
      setPromptValue(cur ? `${cur} ${name}` : name);
    };
    const paramSummary = () => p === "gemini"
      ? `${googleAspect()}${selectedModel() !== "gemini-2.5-flash-image" ? " · " + googleSize() : ""}`
      : `${output().error ? "待设尺寸" : output().size} · ${gptQuality()} · ${gptFormat()}`;

    return (
      <Scroll
        testID="flow-composer"
        contentStyle={{ gap: 8, padding: 2 }}
        style={{ width: "100%", maxWidth: 1080, alignSelf: "center", maxHeight: "82%", flexShrink: 1 }}
      >
        {/* Inline Parameter Popover docked right above Flow Composer */}
        {flowParamsOpen() ? (
          <View style={{ ...glassIslandStyle(t, t.islandRadius, true), padding: 12, gap: 8 }}>
            <View style={{ ...row, justifyContent: "space-between" }}>
              <Text style={sectionTitleStyle(t)}>{`${serviceNames[p]} · 生成参数`}</Text>
              <Action theme={t} compact bordered label="收起" onPress={() => flowParamsOpen.set(false)} />
            </View>
            {liveParams(t)}
          </View>
        ) : null}

        {/* Main Floating Liquid Glass Flow Composer Bar */}
        <View
          onDrop={({ value }) => dropArtwork(value, nextReferenceSlot())}
          onFileDrop={({ uris }) => void dropReferences(uris, nextReferenceSlot())}
          style={{
            ...glassIslandStyle(t, t.islandRadius, true),
            padding: 8,
            gap: 5,
          }}
        >
          {/* Row 1: Inline Reference Filmstrip (no separate tab) */}
          <View style={{ ...row, justifyContent: "space-between", flexWrap: "wrap", gap: 6 }}>
            <View style={{ ...row, flexWrap: "wrap", gap: 6, flex: 1, minWidth: 126 }}>
              {Array.from({ length: slotCount }, (_, i) => {
                const item = chosen.find(a => a.slot === i);
                const label = slotName(i);
                return (
                  <View
                    testID={"reference-slot-" + i}
                    dragValue={locked ? undefined : item?.id}
                    dragPreview={item?.thumbnail ? <Image src={item.thumbnail}
                      style={{ width: 56, height: 48, objectFit: "cover", borderRadius: 6 }} /> : undefined}
                    accessibilityLabel={item ? label : "选择" + label}
                    onPress={item || locked ? undefined : () => void dropReferences(null, i)}
                    onDrop={({ value }) => dropArtwork(value, i)}
                    onFileDrop={({ uris }) => void dropReferences(uris, i)}
                    style={{
                      ...row,
                      height: 34,
                      paddingHorizontal: item ? 5 : 10,
                      gap: 6,
                      borderRadius: t.controlRadius,
                      borderWidth: 1,
                      borderColor: item ? t.purple : t.edge,
                      backgroundColor: item ? t.tint : t.inputBg,
                    }}
                  >
                    {item ? (
                      <>
                        {item.thumbnail ? (
                          <Button accessibilityLabel={"替换" + label} disabled={locked}
                            onPress={() => void dropReferences(null, i)}>
                          <Image
                            src={item.thumbnail}
                            accessibilityLabel={item.title}
                            style={{ width: 28, height: 28, borderRadius: 6, objectFit: "cover" }}
                          />
                          </Button>
                        ) : null}
                        <Button
                          disabled={locked || editing()}
                          accessibilityLabel={`插入 ${label}`}
                          onPress={() => insertSlotRef(label)}
                          style={{ paddingHorizontal: 2 }}
                        >
                          <Text style={{ fontSize: 11.5, fontWeight: 600, color: t.purple }}>{label}</Text>
                        </Button>
                        <Button
                          accessibilityLabel={`移除 ${label}`}
                          disabled={locked}
                          onPress={() => {
                            selectedInputs.update(l => l.filter(a => a.slot !== i));
                            importNote.set("");
                          }}
                          style={{ paddingHorizontal: 4, paddingVertical: 2, borderRadius: 999 }}
                          hoverStyle={{ backgroundColor: t.wash }}
                        >
                          <Text style={{ fontSize: 11, color: t.muted }}>×</Text>
                        </Button>
                      </>
                    ) : (
                      <Text style={{ fontSize: 11.5, color: t.muted }}>{`+ ${label}`}</Text>
                    )}
                  </View>
                );
              })}
            </View>

            <View style={{ ...row, flexWrap: "wrap", gap: 5 }}>
              {detached ? <>
                <StatusBadge theme={t} label="临时草稿" tone="accent" />
                {bindVersion() !== editor.state()?.head.version ? (
                <Action
                  theme={t}
                  compact
                  bordered
                  label="重新核对当前项目版本"
                  disabled={!editor.clean() || drafting()}
                  onPress={() => { if (editor.clean()) bindVersion.set(editor.state()!.head.version); }}
                />
              ) : (
                <Action
                  theme={t}
                  compact
                  bordered
                  label="载入项目" accessibilityLabel="将本模型草稿载入项目"
                  disabled={!editor.clean() || drafting() || !localText().positive.trim()}
                  onPress={async () => {
                    const model = selectedModel(), d = { ...localText() };
                    if (await editor.activate(bindVersion(), d.positive, "") && model === selectedModel()) {
                      boundModel.set(model); restorePending.set(false); ephemeral.delete(model);
                    }
                  }}
                />
              )}
              </> : null}
              <Text style={{ fontSize: 11, color: t.muted, fontVariant: ["tabular-nums"] }}>{`${chosen.length}/${max}`}</Text>
              {p === "gemini" ? (
                <Action theme={t} compact bordered label="Banana 3 分层编辑" disabled={editing() || locked}
                  onPress={() => { assistantOpen.set(false); layersOpen.set(true); }} />
              ) : null}
              {current?.assetId ? <Action
                theme={t}
                compact
                bordered
                label="加入参考图"
                accessibilityLabel="加入当前画布图片"
                disabled={locked || !current?.assetId || chosen.some(a => a.id === current.assetId) || chosen.length >= max}
                onPress={() => {
                  const c = image();
                  if (c?.assetId && !selectedInputs().some(a => a.id === c.assetId) && selectedInputs().length < max) {
                    selectedInputs.update(l => {
                      const gap = l.findIndex((a, idx) => a.slot !== idx);
                      return [...l, { slot: gap < 0 ? l.length : gap, id: c.assetId!, title: c.title, thumbnail: c.thumbnail }].sort((a, b) => a.slot - b.slot);
                    });
                  }
                }}
              /> : null}
              {current ? <Action
                theme={t}
                compact
                bordered
                label="从图库选图" disabled={locked}
                onPress={() => { scope++; review.set(null); section.set("outputs"); }}
              /> : null}
            </View>
          </View>

          {importNote() ? <Text style={{ fontSize: 11, color: t.alert }}>{importNote()}</Text> : null}

          {/* Row 2: Natural-Language Edit & Generation Input */}
          <Input
            multiline
            testID={detached ? "model-draft-positive" : "positive"}
            accessibilityLabel="创作描述"
            readonly={editor.busy()}
            value={promptValue()}
            placeholder="点击图号选图，或将作品拖入图位，描述想修改的内容…"
            onCompositionChange={({ composing }) => detached ? drafting.set(composing) : editor.compose("positive", composing)}
            onChange={({ value }) => setPromptValue(value)}
            style={{
              ...inputFieldStyle(t, true),
              minHeight: 46,
              lineHeight: 19,
            }}
          />

          {editor.state()?.conflicts.includes("positive") && !detached ? (
            <View style={{ ...row, flexWrap: "wrap", gap: 6 }}>
              <Text style={{ fontSize: 11, color: t.alert, flex: 1 }}>{"外部版本：" + editor.state()!.head.positive}</Text>
              <Action theme={t} compact bordered label="保留我的" onPress={() => editor.choose("positive", "mine")} />
              <Action theme={t} compact bordered label="采用外部版本" onPress={() => editor.choose("positive", "theirs")} />
            </View>
          ) : null}

          {/* Row 3: Service Switcher + Inline Parameter Pills + Properties Toggle */}
          <View style={{ ...row, justifyContent: "space-between", flexWrap: "wrap", gap: 6 }}>
            <View style={{ ...row, flexWrap: "wrap", gap: 6 }}>
              <Segmented
                theme={t}
                pill
                value={p}
                items={(Object.keys(serviceNames) as Service[]).map(s => ({
                  id: s,
                  label: serviceNames[s],
                  disabled: editing() || locked || !editor.clean(),
                }))}
                onChange={s => selectProfile(s, selectedModels()[s])}
              />
              {() => <Action
                theme={t}
                compact
                pill
                bordered
                selected={flowParamsOpen()}
                accessibilityLabel="参数"
                label={`参数 · ${paramSummary()}`}
                onPress={() => flowParamsOpen.update(v => !v)}
              />}
              <Action
                theme={t}
                compact
                pill
                bordered
                selected={flowPropsOpen()}
                accessibilityLabel="属性"
                label="属性"
                onPress={() => flowPropsOpen.update(v => !v)}
              />
            </View>
            <Text style={{ fontSize: 11, color: t.muted }}>{selectedModel()}</Text>
          </View>

          {/* Compact Live Generation Footer */}
          {() => liveFooter(t, true)}
        </View>
      </Scroll>
    );
  }

  // ===== Floating Liquid Glass Large Capsule Weight Popover =====
  function renderWeightPopover(t: ThemePalette) {
    const sel = activeToken();
    if (!sel) return null;
    // Keep the native slider mounted through our own edits. A different source
    // invalidates the index, so a late release must not overwrite it.
    let raw = untracked(activePrompt) ?? "";
    effect(() => {
      if (activeToken() === sel && activePrompt() !== raw) activeToken.set(null);
    });
    const tokens = parsePromptTokens(raw);
    const tok = tokens[sel.index];
    if (!tok) return null;

    // The outside text is stable until an external edit invalidates this selection.
    const prefix=raw.slice(0,tok.start);
    const suffix=raw.slice(tok.start+tok.raw.length);
    const committed = signal(tok.weight);
    const preview = signal(tok.weight);
    const atDefault = computed(() => preview() === 1);
    const draft = signal<string | null>(null);
    const setW = (nextW: number) => {
      draft.set(null);
      if (activeToken() !== sel || activePrompt() !== raw) return;
      nextW = roundWeight(nextW);
      const updated = prefix + formatPromptToken({core:tok.core,weight:nextW}) + suffix;
      committed.set(nextW);
      preview.set(nextW);
      if (updated === raw) return;
      raw = updated;
      editor.input(sel.field, updated);
    };
    const finishTyping = () => {
      const text = draft();
      if (text === null) return;
      const value = parseWeightInput(text);
      if (value === null) {
        draft.set(null);
        showToast(`请输入 -${WEIGHT_LIMIT} 到 ${WEIGHT_LIMIT} 之间的数，最多两位小数`);
        return;
      }
      setW(value);
    };

    return (
      <Overlay style={{ position: "fixed", top: 0, right: 0, bottom: 0, left: 0, zIndex: 75 }}>
        <View
          style={{
            flex: 1,
            backgroundColor: "rgba(16, 15, 28, 0.16)",
            alignItems: "flex-end",
            justifyContent: "center",
            paddingRight: t.inspectorWidth + 24,
            paddingLeft: 20,
          }}
        >
          <Button
            accessibilityLabel="关闭权重浮层背景"
            onPress={() => activeToken.set(null)}
            style={{ position: "absolute", top: 0, right: 0, bottom: 0, left: 0 }}
          />
          <View
            testID="weight-popover"
            style={{
              width: 316,
              padding: 16,
              borderRadius: 26,
              backgroundColor: t.paper,
              borderWidth: 1,
              borderColor: t.glassBorder,
              boxShadow: "0 8px 24px rgba(24, 20, 48, 0.15)",
              gap: 13,
              zIndex: 2,
            }}
          >
            {/* Header */}
            <View style={{ ...row, justifyContent: "space-between", gap: 10 }}>
              <View style={{ flex: 1, minWidth: 0 }}>
                <Text style={{ fontSize: 11, fontWeight: 500, color: t.muted }}>
                  {tok.isArtist ? "画师权重" : sel.field === "positive" ? "正向提示词权重" : "负向提示词权重"}
                </Text>
                <Text style={{ fontSize: 15.5, fontWeight: 700, color: t.ink }}>{tok.label}</Text>
              </View>
              <View style={{ ...row, gap: 6 }}>
                <View style={{ ...row, gap: 2 }}>
                  <Input
                    testID="weight-value"
                    accessibilityLabel="输入权重"
                    value={draft() ?? preview().toFixed(2)}
                    selectTextOnFocus
                    autoCorrect={false}
                    onChange={({ value }) => draft.set(value)}
                    onSubmit={finishTyping}
                    onBlur={finishTyping}
                    style={{
                      width: 66, height: 32, paddingHorizontal: 4, borderRadius: 8,
                      borderWidth: 1, borderColor: t.edge, backgroundColor: t.inputBg,
                      fontSize: 18, fontWeight: 700, color: t.purple, textAlign: "center",
                    }}
                  />
                  <Text style={{ fontSize: 15, fontWeight: 600, color: t.purple }}>×</Text>
                </View>
                <Action
                  theme={t}
                  compact
                  pill
                  bordered
                  label="1×"
                  disabled={atDefault()}
                  onPress={() => { setW(1.0); showToast("已恢复默认权重 1.00×"); }}
                />
                <Action
                  theme={t}
                  compact
                  pill
                  bordered
                  label="删"
                  onPress={() => {
                    editor.input(sel.field, deletePromptToken(raw, sel.index));
                    activeToken.set(null);
                    showToast("已移除该提示词");
                  }}
                />
              </View>
            </View>

            {/* Tactile Scrubber Row: [ − ] [ 48px Thick Control Center Bar ] [ + ] */}
            <View style={{ ...row, gap: 8 }}>
              <Button
                accessibilityLabel={`减少权重 ${WEIGHT_STEP}`}
                disabled={committed() <= -WEIGHT_LIMIT}
                onPress={() => setW(committed() - WEIGHT_STEP)}
                style={{
                  width: 34,
                  height: 34,
                  borderRadius: 999,
                  borderWidth: 1,
                  borderColor: t.glassBorder,
                  backgroundColor: t.cardBg,
                  alignItems: "center",
                  justifyContent: "center",
                }}
                hoverStyle={{ borderColor: t.purple }}
              >
                <Text style={{ fontSize: 16, fontWeight: 600, color: t.ink }}>−</Text>
              </Button>
              <View style={{ flex: 1 }}>
                <CapsuleSlider
                  theme={t}
                  height={48}
                  label=""
                  accessibilityLabel="提示词权重"
                  valueText=""
                  value={preview()}
                  min={committed() < 0 ? -WEIGHT_LIMIT : 0}
                  max={committed() > 2 ? WEIGHT_LIMIT : 2}
                  step={WEIGHT_STEP}
                  onChange={v => preview.set(roundWeight(v))}
                  onChangeEnd={setW}
                />
              </View>
              <Button
                accessibilityLabel={`增加权重 ${WEIGHT_STEP}`}
                disabled={committed() >= WEIGHT_LIMIT}
                onPress={() => setW(committed() + WEIGHT_STEP)}
                style={{
                  width: 34,
                  height: 34,
                  borderRadius: 999,
                  borderWidth: 1,
                  borderColor: t.glassBorder,
                  backgroundColor: t.cardBg,
                  alignItems: "center",
                  justifyContent: "center",
                }}
                hoverStyle={{ borderColor: t.purple }}
              >
                <Text style={{ fontSize: 16, fontWeight: 600, color: t.ink }}>+</Text>
              </Button>
            </View>

            {/* 4 Preset Pills */}
            <View style={{ display: "grid", gridTemplateColumns: "repeat(4, minmax(0, 1fr))", gap: 6 }}>
              {[0.7, 1.0, 1.25, 1.5].map(w => {
                const active = computed(() => preview() === w);
                return (
                  <Button
                    accessibilityLabel={`设为 ${w.toFixed(2)} 倍`}
                    onPress={() => setW(w)}
                    style={{
                      height: 30,
                      borderRadius: 999,
                      borderWidth: 1,
                      borderColor: active() ? t.purple : t.edge,
                      backgroundColor: active() ? t.purple : t.cardBg,
                      alignItems: "center",
                      justifyContent: "center",
                    }}
                  >
                    <Text style={{ fontSize: 12, fontWeight: 600, color: active() ? "#FFFFFF" : t.inkSoft, fontVariant: ["tabular-nums"] }}>
                      {`${w.toFixed(2)}×`}
                    </Text>
                  </Button>
                );
              })}
            </View>

            {/* Live Syntax Preview */}
            <View
              style={{
                backgroundColor: t.segTrack,
                borderRadius: 10,
                paddingVertical: 6,
                paddingHorizontal: 10,
                alignItems: "center",
              }}
            >
              <Text style={{ fontSize: 11.5, color: t.muted, userSelect: "text" }}>
                {formatPromptToken({ core: tok.core, weight: preview() })}
              </Text>
            </View>
          </View>
        </View>
      </Overlay>
    );
  }

  // ===== NovelAI Offline Compatibility Rules (sample mode settings tab) =====
  function renderCompatRules(t: ThemePalette) {
    const gp = GATEWAY_PROFILES[gateway()];
    return (
      <View style={{ ...panelStyle(t), gap: 10 }}>
        <View style={{ ...row, justifyContent: "space-between" }}>
          <Text style={{ fontSize: 12, color: t.muted }}>NovelAI 渠道资料</Text>
          <Text style={{ fontSize: 11.5, fontWeight: 600, color: t.ink }}>离线规则，不是实时报价</Text>
        </View>
        <View style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: 8 }}>
          {(["official", "langbai", "yesnai"] as NovelAiGateway[]).map(id => {
            const p = GATEWAY_PROFILES[id];
            const active = gateway() === id;
            return (
              <Button
                accessibilityLabel={p.name}
                selected={active}
                disabled={!props.sample && id !== "official"}
                onPress={() => selectGateway(id)}
                style={{
                  borderRadius: 14,
                  borderWidth: 1,
                  borderColor: active ? t.purple : t.edge,
                  backgroundColor: active ? t.tint : t.inputBg,
                  padding: 9,
                  gap: 4,
                  alignItems: "flex-start",
                }}
              >
                <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>{p.name}</Text>
                <Text style={{ fontSize: 10.5, color: t.muted, lineHeight: 15 }}>{p.desc}</Text>
                <Text style={{ fontSize: 10, fontWeight: 600, color: t.purple }}>{`${p.tokenPrefix} · ${p.unit}`}</Text>
              </Button>
            );
          })}
        </View>

        <View style={{ gap: 4 }}>
          <View style={{ ...row, justifyContent: "space-between" }}>
            <Text style={{ fontSize: 11.5, color: t.muted }}>当前站点地址与端点</Text>
            <Text style={{ fontSize: 11, fontWeight: 600, color: t.ink }}>{gp.endpoint}</Text>
          </View>
          <View style={{ padding: 8, borderRadius: 8, backgroundColor: t.inputBg, borderWidth: 1, borderColor: t.edge }}>
            <Text style={{ fontSize: 12, color: t.ink, userSelect: "text" }}>{gp.baseUrl}</Text>
          </View>
        </View>

        <View style={{ gap: 7 }}>
          <View style={{ ...row, justifyContent: "space-between" }}>
            <Text style={{ fontSize: 11.5, color: t.inkSoft, flex: 1 }}>按需精简发包（未启用功能不发送空字段）</Text>
            <IosSwitch theme={t} checked={minimalPayload()} label="按需精简发包" onChange={v => minimalPayload.set(v)} />
          </View>
          <View style={{ ...row, justifyContent: "space-between" }}>
            <Text style={{ fontSize: 11.5, color: t.inkSoft, flex: 1 }}>YesNAI /native 严格校验（剔除未知与别名字段）</Text>
            <IosSwitch theme={t} checked={strictSchemaFilter()} label="严格校验" onChange={v => strictSchemaFilter.set(v)} />
          </View>
          <View style={{ ...row, justifyContent: "space-between" }}>
            <Text style={{ fontSize: 11.5, color: t.inkSoft, flex: 1 }}>中转询价规则预览（不发起请求）</Text>
            <IosSwitch theme={t} checked={quoteBeforeGenerate()} label="中转询价" onChange={v => quoteBeforeGenerate.set(v)} />
          </View>
        </View>

        <Text style={{ fontSize: 11, color: t.muted, lineHeight: 16 }}>
          仅用于离线预览，不会连接中转渠道。
        </Text>
      </View>
    );
  }

  // ===== Appearance & Theme Modal (strictly separated from API Settings) =====
  function renderThemeModal(t: ThemePalette) {
    if (!themeOpen()) return null;

    return (
      <Overlay style={{ position: "fixed", top: 0, right: 0, bottom: 0, left: 0, zIndex: 80 }}>
        <View
          style={{
            flex: 1,
            backgroundColor: "rgba(24, 22, 36, 0.42)",
            alignItems: "center",
            justifyContent: "center",
            padding: 16,
          }}
        >
          <Button
            accessibilityLabel="关闭主题弹窗背景"
            onPress={() => themeOpen.set(false)}
            style={{ position: "absolute", top: 0, right: 0, bottom: 0, left: 0 }}
          />
          <View
            style={{
              width: 440,
              maxWidth: "100%",
              maxHeight: "90%",
              borderRadius: 22,
              backgroundColor: t.glassStrong,
              backdropFilter: "blur(40px)",
              glassEffect: "regular",
              borderWidth: 1,
              borderColor: t.glassBorder,
              boxShadow: "0 24px 60px rgba(24, 20, 48, 0.28)",
              overflow: "hidden",
              zIndex: 2,
            }}
          >
            <View style={{ ...row, justifyContent: "space-between", padding: 13, borderBottomWidth: 1, borderColor: t.edge }}>
              <Text style={{ fontSize: 14, fontWeight: 600, color: t.ink }}>外观与主题</Text>
              <Action theme={t} compact bordered label="关闭" onPress={() => themeOpen.set(false)} />
            </View>

            <View style={{ padding: 14, gap: 10 }}>
              <View style={{ ...row, justifyContent: "space-between" }}>
                <Text style={{ fontSize: 12, color: t.muted }}>界面主题</Text>
                <Text style={{ fontSize: 11.5, fontWeight: 600, color: t.purple }}>实时生效</Text>
              </View>
              <View style={{ display: "grid", gridTemplateColumns: "repeat(2, minmax(0, 1fr))", gap: 9 }}>
                {(Object.keys(THEMES) as ThemeId[]).map(id => {
                  const item = THEMES[id];
                  const active = themeId() === id;
                  return (
                    <Button
                      accessibilityLabel={`主题 ${item.name}`}
                      selected={active}
                      onPress={() => { themeId.set(id); showToast(`已切换主题：${item.name}`); }}
                      style={{
                        borderRadius: 14,
                        borderWidth: 1.5,
                        borderColor: active ? t.purple : t.edge,
                        backgroundColor: active ? t.tint : t.inputBg,
                        padding: 9,
                        gap: 7,
                      }}
                    >
                      <View
                        style={{
                          height: 36,
                          borderRadius: 9,
                          backgroundImage: item.swatchGrad,
                          borderWidth: 1,
                          borderColor: "rgba(255,255,255,0.65)",
                          alignItems: "flex-end",
                          justifyContent: "center",
                          paddingRight: 8,
                        }}
                      >
                        <View style={{ width: 14, height: 14, borderRadius: 99, backgroundColor: item.purple }} />
                      </View>
                      <View style={{ gap: 2 }}>
                        <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>{item.name}</Text>
                        <Text style={{ fontSize: 11, color: t.muted }}>{item.desc}</Text>
                      </View>
                    </Button>
                  );
                })}
              </View>
            </View>
          </View>
        </View>
      </Overlay>
    );
  }

  // ===== Main Body =====
  function body() {
    const t = theme();
    const navValue: "illustration" | "comic" | "style" | "outputs" =
      section() === "materials" ? "outputs" : section() as "illustration" | "comic" | "style" | "outputs";
    const isCanvasWs = section() === "illustration";
    const layerView = isCanvasWs && layersOpen();
    const isFlowMode = !props.sample && isCanvasWs && service() !== "novelai";
    const showRight = assistantOpen() || (isCanvasWs && !layerView && (!isFlowMode || flowPropsOpen()));

    return (
      <View
        style={{
          flex: 1,
          backgroundColor: t.stageBg,
          backgroundImage: t.stageGradient,
          position: "relative",
        }}
      >
        {/* Floating Centered Liquid Glass Topbar (A1 — NO red/yellow/green window dots) */}
        <View
          style={{
            ...island(t, t.islandRadius),
            marginTop: LAYOUT.topGap,
            marginHorizontal: LAYOUT.pageMargin,
            height: 46,
            paddingHorizontal: 12,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 10,
          }}
        >
          {/* Left Status / Save Slot (fine-grained so typing never remounts body) */}
          <View style={{ flex: 1, flexDirection: "row", alignItems: "center", gap: 6 }}>
            {() => {
              const statusText = editor.readError()
                ? "读取中断，正在重连"
                : editor.writeError() || (editor.pending() ? "尚未保存" : "");
              return (
                <>
                  {statusText ? <Text style={{ fontSize: 11.5, color: t.muted }}>{statusText}</Text> : null}
                  {editor.pending() && !editor.state()?.conflicts.length ? (
                    <Action theme={t} compact primary label="保存" disabled={!editor.ready()} onPress={() => void editor.save()} />
                  ) : null}
                </>
              );
            }}
          </View>

          {/* Centered Pill Workspace Navigation */}
          <Segmented
            theme={t}
            pill
            value={navValue}
            items={[
              { id: "illustration", label: "插画", disabled: editing() },
              { id: "comic", label: "漫画", disabled: editing() },
              { id: "style", label: "风格", accessibilityLabel: "风格实验室", disabled: editing() },
              { id: "outputs", label: "资产", accessibilityLabel: "资产中心", disabled: editing() },
            ]}
            onChange={v => {
              settingsOpen.set(false); centerOpen.set(false);
              section.set(v);layersOpen.set(false);
              scope++; review.set(null);
              if (v !== "illustration") assistantOpen.set(false);
            }}
          />

          {/* Right Action Controls */}
          <View style={{ flex: 1, flexDirection: "row", alignItems: "center", justifyContent: "flex-end", gap: 6 }}>
            <Action
              theme={t}
              bordered
              selected={assistantOpen()}
              label="创作助手"
              disabled={editing() || settingsOpen() || centerOpen() || layerView}
              onPress={() => assistantOpen.update(v => !v)}
            />
            <Action
              theme={t}
              bordered
              selected={themeOpen()}
              label="主题"
              disabled={editing()}
              onPress={() => themeOpen.update(v => !v)}
            />
            {!props.sample?<Action theme={t} bordered selected={centerOpen()} label="调用中心"
              disabled={editing()||running()||preparing()||importing()}
              onPress={()=>{settingsOpen.set(false);review.set(null);centerOpen.update(v=>!v)}}/>:null}
            <Action
              theme={t}
              bordered
              selected={settingsOpen()}
              label="设置"
              disabled={editing()}
              onPress={() => settingsOpen() ? settingsOpen.set(false) : openSettings()}
            />
          </View>
        </View>

        {/* Close Confirmation Banner */}
        {confirmClose() ? (
          <View
            style={{
              ...island(t, 12),
              marginTop: 8,
              marginHorizontal: 12,
              paddingHorizontal: 12,
              paddingVertical: 8,
              flexDirection: "row",
              alignItems: "center",
              gap: 8,
              backgroundColor: t.alertBg,
              borderColor: t.alertEdge,
            }}
          >
            <Text style={{ fontSize: 12, color: t.alert, flex: 1 }}>{ephemeral.size || restorePending() ? "其他模型的临时草稿尚未保存，关闭将丢弃。" : "还有未保存的内容"}</Text>
            <Action theme={t} compact bordered label="继续编辑" onPress={() => confirmClose.set(false)} />
            <Action
              theme={t}
              compact
              primary
              label="放弃未保存内容并关闭"
              disabled={editor.busy() || editor.composing() !== null || drafting() || running()}
              onPress={close}
            />
          </View>
        ) : null}

        {/* Main Workspace Body */}
        <View style={{ flex: 1, minHeight: 0, flexDirection: "row" }}>
          {() => centerOpen() ? <CallCenter studio={props.studio} theme={t} back={()=>centerOpen.set(false)}
            preview={async(card,restore)=>{
              const original=scope;
              try {
                const h=restore && card.assetId?await props.studio.imageHistory(card.assetId):null;
                if(disposed || !centerOpen() || original!==scope)return;
                if(restore && (!h || !editor.clean() || running() || editing())){showToast("请先保存当前内容，并确认作品有参数记录");return;}
                scope++;review.set(null);image.set(card);result.set("");compareOpen.set(false);
                assistantOpen.set(false);section.set("illustration");centerOpen.set(false);
                if(h)restoreHistory(h);
              }catch{showToast("无法读取作品参数")}
            }}
            apply={code=>{
              if(service()!=="novelai" || !bound() || !editor.clean() || editing() || running()){
                showToast("请先载入并保存 NovelAI 项目提示词");return;
              }
              const cur=editor.state()?.text.positive??"";
              editor.input("positive",cur?code+", "+cur:code);
              assistantOpen.set(false);section.set("illustration");inspectorTab.set("prompt");centerOpen.set(false);
              showToast("已将画师串加入正向提示词");
            }}
          /> : settingsOpen() ? (
            <ApiSettings
              studio={props.studio}
              theme={t}
              initial={settingsSection()}
              sample={props.sample}
              snapshot={apiSnapshot()}
              onSnapshot={savedApi}
              onBusy={apiSaving.set}
              readError={apiReadError()}
              onRetry={refreshApi}
              onBack={() => settingsOpen.set(false)}
              onNotify={showToast}
              renderCompatRules={props.sample ? () => renderCompatRules(t) : undefined}
            />
          ) : (
            <>
              {/* Center Canvas or Full-Width Style / Assets Catalog (isolated reactive scope) */}
              {() => layerView ? <Banana studio={props.studio} theme={t} initial={image()?.assetId??undefined}
                config={apiSnapshot()?.image.find(c=>c.provider==="gemini")} token={operationId} busy={layerBusy.set}
                back={()=>layersOpen.set(false)} settings={()=>openSettings("gemini")}/> : section() === "comic" ? <ComicWorkspace hideInspector={assistantOpen()} studio={props.studio} theme={t} onDirty={v=>comicDirty.set(v)} /> : isCanvasWs ? (
                renderCanvasStage(t)
              ) : (
                <Catalog
                  studio={props.studio}
                  section={section()}
                  theme={t}
                  selectSection={s=>{scope++;review.set(null);section.set(s);}}
                  preview={item => {
                    scope++; review.set(null); image.set(item);
                    result.set("");
                    compareOpen.set(false);
                    section.set("illustration");
                  }}
                  applyStyle={(styleCode, title) => {
                    if (!props.sample && (service() !== "novelai" || !bound() || !editor.clean())) {showToast("先载入并保存 NovelAI 提示词，再套用画师串");return;}
                    const cur = editor.state()?.text.positive ?? "";
                    editor.input("positive", cur ? `${styleCode}, ${cur}` : styleCode);
                    section.set("illustration");
                    inspectorTab.set("prompt");
                    showToast(`已套用风格：${title}`);
                  }}
                  onNotify={showToast}
                />
              )}

              {/* Single Right Floating Glass Inspector (isolated reactive scope) */}
              {() => showRight ? renderRightInspector(t) : null}
            </>
          )}
        </View>

        {/* Floating Overlays (fine-grained reactive scopes) */}
        {() => renderWeightPopover(t)}
        {() => renderThemeModal(t)}

        {/* Toast Pill */}
        {() => toast() ? (
          <View
            style={{
              position: "absolute",
              bottom: 18,
              left: 0,
              right: 0,
              alignItems: "center",
              pointerEvents: "none",
              zIndex: 90,
            }}
          >
            <View
              style={{
                backgroundColor: t.toastBg,
                paddingHorizontal: 14,
                paddingVertical: 7,
                borderRadius: 999,
                boxShadow: "0 10px 26px rgba(0,0,0,0.22)",
              }}
            >
              <Text style={{ fontSize: 12, color: t.toastInk }}>{toast()}</Text>
            </View>
          </View>
        ) : null}
      </View>
    );
  }

  return (
    <Window
      id="main"
      title={props.sample ? "素笺 · 临时测试项目" : "素笺"}
      minSize={{ width: 620, height: 560 }}
      restoreBounds
      backdrop="window"
      closeOnPress={false}
      onClosePress={() => {
        if (apiSaving()) return;
        if (editing() || editor.busy() || editor.pending() || ephemeral.size || restorePending() || brief().trim() || running()) confirmClose.set(true);
        else close();
      }}
    >
      {body}
    </Window>
  );
}
