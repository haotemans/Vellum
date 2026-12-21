import { cleanup, computed, effect, Image, keymap, Overlay, Scroll, signal, Text, untracked, View } from "nsh";
import { Button, Input } from "nsh/base";
import { Window } from "nsh/desktop";
import type { Card, Studio } from "huige-native";
import compare from "../icons/compare.svg";
import gallery from "../icons/gallery.svg";
import undo from "../icons/undo.svg";
import {
  Action,
  CapsuleSlider,
  glassIslandStyle,
  hintTooltip,
  IosSwitch,
  panelStyle,
  row,
  Segmented,
  THEMES,
  type ThemeId,
  type ThemePalette,
} from "./ui";
import { Catalog, type Section } from "./Shelf";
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
  updatePromptTokenWeight,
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
type ModalMode = null | "theme" | "api" | "all";
type ArtVariant = "twilight" | "snow" | "cafe" | "forest";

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

interface ShotEntry {
  id: string;
  code: string;
  title: string;
  variant: ArtVariant;
  note: string;
}

interface DemoArtwork {
  id: string;
  name: string;
  variant: ArtVariant;
  model: NovelAiModel;
  ratio: AspectRatioId;
  cfg: number;
  steps: number;
  seed: string;
  positive: string;
}

const ART_GRADIENTS: Record<ArtVariant, { bg: string; sun: string; hill: string; label: string }> = {
  twilight: {
    bg: "linear-gradient(180deg, #2A2454 0%, #7E6BC4 56%, #F0B6C9 100%)",
    sun: "#FFE1B5",
    hill: "#1E1A36",
    label: "暮色站台",
  },
  snow: {
    bg: "linear-gradient(180deg, #4C6A92 0%, #A9BED9 58%, #F4EEE5 100%)",
    sun: "#FFFFFF",
    hill: "#2A384D",
    label: "雪岭晴空",
  },
  cafe: {
    bg: "linear-gradient(180deg, #58425B 0%, #C78E9B 58%, #EDCE9C 100%)",
    sun: "#FFF4DC",
    hill: "#2F2233",
    label: "午后窗边",
  },
  forest: {
    bg: "linear-gradient(180deg, #2C4D46 0%, #7BA592 58%, #DCE9D5 100%)",
    sun: "#F4EEE5",
    hill: "#1B302C",
    label: "林间神社",
  },
};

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

function ArtSwatch(props: { variant: ArtVariant; width: number; height: number; radius?: number }) {
  const p = ART_GRADIENTS[props.variant];
  return (
    <View
      style={{
        width: props.width,
        height: props.height,
        borderRadius: props.radius ?? 8,
        backgroundImage: p.bg,
        overflow: "hidden",
        position: "relative",
      }}
    >
      <View
        style={{
          position: "absolute",
          right: Math.round(props.width * 0.18),
          top: Math.round(props.height * 0.18),
          width: Math.max(8, Math.round(props.width * 0.22)),
          height: Math.max(8, Math.round(props.width * 0.22)),
          borderRadius: 999,
          backgroundColor: p.sun,
          opacity: 0.88,
        }}
      />
      <View
        style={{
          position: "absolute",
          left: 0,
          right: 0,
          bottom: 0,
          height: Math.round(props.height * 0.34),
          backgroundColor: p.hill,
          opacity: 0.72,
          borderTopLeftRadius: Math.round(props.width * 0.35),
          borderTopRightRadius: Math.round(props.width * 0.2),
        }}
      />
    </View>
  );
}

export function Workbench(props: { studio: Studio; sample?: boolean }) {
  const editor = session(props.studio);

  // Workspace & Chrome state
  const section = signal<Section>("illustration");
  const themeId = signal<ThemeId>("apple");
  const inspectorTab = signal<InspectorTab>("prompt");
  const assistantOpen = signal(false);
  const modalMode = signal<ModalMode>(null);
  const directorOpen = signal(false);
  const compareOpen = signal(false);
  const zoom = signal(100);
  const image = signal<Card | null>(null);
  const brief = signal("");
  const drafting = signal(false);
  const writerModel = signal<"novelai" | "anima">("novelai");
  const confirmClose = signal(false);
  const toast = signal("");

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

  // NovelAI 3-Gateway & Generation Parameters state
  const gateway = signal<NovelAiGateway>("official");
  const naiModel = signal<NovelAiModel>("v5_full");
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
  const seed = signal("39481024");
  const varietyPlus = signal(false);

  // Payload protection toggles
  const minimalPayload = signal(true);
  const strictSchemaFilter = signal(true);
  const quoteBeforeGenerate = signal(true);

  // Multi-Character Prompts & Reference Images
  const characters = signal<CharacterEntry[]>([
    { id: "ch-1", positive: "girl, silver hair, school cardigan, smiling", negative: "hat", customPos: false, gx: 2, gy: 2 },
  ]);
  const refMode = signal<RefMode>("precise");
  const vibeNormalize = signal(true);
  const preciseRefs = signal<PreciseRefEntry[]>([
    { id: "ref-1", name: "角色立绘_01.png", variant: "twilight", kind: "character", strength: 0.85, fidelity: 0.7, preferSameOutfit: false, enabled: true },
    { id: "ref-2", name: "校服参考_02.png", variant: "cafe", kind: "outfit", strength: 0.75, fidelity: 0.65, preferSameOutfit: false, enabled: true },
  ]);
  const vibeRefs = signal<VibeRefEntry[]>([
    { id: "vibe-1", name: "傍晚色调氛围.png", variant: "snow", strength: 0.6, infoExtracted: 0.8, enabled: true },
  ]);

  // Comic Storyboard & Recent Strip preview items
  const shots = signal<ShotEntry[]>([
    { id: "shot-1", code: "01", title: "站台远景", variant: "twilight", note: "傍晚逆光，电车刚进站，人物站在黄线后抬头看天空。" },
    { id: "shot-2", code: "02", title: "风吹发丝特写", variant: "snow", note: "中近景，侧脸微风，突出冷暖光对比与眼神反光。" },
    { id: "shot-3", code: "03", title: "咖啡馆窗边", variant: "cafe", note: "室内暖光，玻璃倒影与桌上的素描本。" },
  ]);
  const activeShotId = signal("shot-1");

  const artworks = signal<DemoArtwork[]>([
    { id: "art-1", name: "twilight_station_01.png", variant: "twilight", model: "v5_full", ratio: "832x1216", cfg: 5.0, steps: 28, seed: "39481024", positive: "1.15::artist:ask_(askzy)::, 0.95::artist:ciloranko::, 1girl, twilight train platform, painterly light" },
    { id: "art-2", name: "snow_ridge_sketch.png", variant: "snow", model: "v5_full", ratio: "1216x832", cfg: 5.5, steps: 30, seed: "88210419", positive: "1girl, snowy mountain ridge, clear winter sky, scarf fluttering" },
    { id: "art-3", name: "warm_cafe_window.png", variant: "cafe", model: "v45_full", ratio: "1024x1024", cfg: 4.5, steps: 24, seed: "12093411", positive: "cozy window seat cafe, late afternoon sunlight, warm pastel" },
    { id: "art-4", name: "misty_forest_path.png", variant: "forest", model: "v45_full", ratio: "832x1216", cfg: 5.0, steps: 28, seed: "66310982", positive: "quiet forest shrine path, dappled sunlight, soft atmospheric haze" },
  ]);
  const activeArtId = signal("art-1");

  // Sample chart & lifecycle
  const running = signal(false);
  const result = signal("");
  let disposed = false;
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  cleanup(() => {
    disposed = true;
    if (toastTimer) clearTimeout(toastTimer);
  });

  function showToast(msg: string) {
    toast.set(msg);
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { if (!disposed) toast.set(""); }, 2200);
  }

  const close = () => Window.get("main")?.close();
  const editing = () => editor.composing() !== null || drafting();
  const theme = () => THEMES[themeId()];
  const rules = () => getBackendRules(gateway(), naiModel(), effort(), genOp());
  const activeArt = () => artworks().find(a => a.id === activeArtId()) ?? artworks()[0];
  const activeShot = () => shots().find(s => s.id === activeShotId()) ?? shots()[0];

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
          ) : (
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
          )}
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
          const tokens = parsePromptTokens(promptText());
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
            minHeight: isPos ? 58 : 42,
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
    const q = tagSearch().trim().toLowerCase();
    const filtered = QUICK_TAGS.filter(
      tg => (tagFilter() === "all" || tg.cat === tagFilter())
        && (!q || tg.en.toLowerCase().includes(q) || tg.zh.includes(q)),
    );

    return (
      <View style={{ gap: 10 }}>
        {promptCard("positive", t)}
        {promptCard("negative", t)}

        <View style={panelStyle(t)}>
          <View style={{ ...row, justifyContent: "space-between" }}>
            <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>标签词库</Text>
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
            {filtered.map(tg => (
              <Button
                accessibilityLabel={`添加标签 ${tg.en}`}
                tooltip={hintTooltip(tg.zh, t)}
                onPress={() => {
                  const next = appendPromptTag(editor.state()?.text.positive ?? "", tg.en, true);
                  editor.input("positive", next);
                  showToast(`已加入标签：${tg.en}`);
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
              onPress={() => characters.update(list => [
                ...list,
                { id: "ch-" + Date.now(), positive: "boy, dark coat, standing beside", negative: "", customPos: false, gx: 3, gy: 2 },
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

        {/* Reference Images Card */}
        <View style={panelStyle(t)}>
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
        </View>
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
              borderRadius: 11,
              backgroundColor: isRelayWarn ? t.alertBg : t.tint,
              borderWidth: 1,
              borderColor: isRelayWarn ? t.alertEdge : t.edge,
            }}
          >
            <View style={{ ...row, gap: 6, flex: 1 }}>
              <View style={{ width: 7, height: 7, borderRadius: 99, backgroundColor: isRelayWarn ? "#F59E0B" : "#10B981" }} />
              <Text style={{ fontSize: 11.5, fontWeight: 600, color: t.ink }}>{gp.name}</Text>
              <Text style={{ fontSize: 10.5, color: t.muted }}>{`· ${gp.tokenPrefix}`}</Text>
            </View>
            <Action theme={t} compact bordered label="切换站" onPress={() => modalMode.set("api")} />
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
            ["文件名", image()?.title ?? art.name],
            ["原始分辨率", art.ratio.replace("x", " × ")],
            ["生成模型", MODEL_LABELS[art.model]],
            ["CFG / Steps", `${art.cfg} / ${art.steps}`],
            ["Seed", art.seed],
          ] as const).map(([k, v]) => (
            <View style={{ ...row, justifyContent: "space-between" }}>
              <Text style={{ fontSize: 11.5, color: t.muted }}>{k}</Text>
              <Text style={{ fontSize: 11.5, fontWeight: 600, color: t.ink }}>{v}</Text>
            </View>
          ))}
          <Action theme={t} primary label="套用此图参数到工作台" onPress={() => applyArtParams(art)} />
        </View>

        <View style={panelStyle(t)}>
          <View style={{ ...row, justifyContent: "space-between" }}>
            <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>当前接口发包预览</Text>
            <Action theme={t} compact bordered label="兼容设置" onPress={() => modalMode.set("api")} />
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
        </View>
      </View>
    );
  }

  // ===== Right Single Inspector (always open in Illustration & Comic) =====
  function renderRightInspector(t: ThemePalette) {
    // Comic workspace panel (when assistant is closed)
    if (section() === "comic" && !assistantOpen()) {
      const shot = activeShot();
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
          <View style={{ padding: 12, borderBottomWidth: 1, borderColor: t.edge }}>
            <Text style={{ fontSize: 13, fontWeight: 600, color: t.ink }}>{`分镜 ${shot.code} · ${shot.title}`}</Text>
          </View>
          <Scroll style={{ flex: 1 }} contentStyle={{ padding: 10, gap: 10 }}>
            <View style={panelStyle(t)}>
              <View style={{ ...row, justifyContent: "space-between" }}>
                <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>画面与镜头备注</Text>
                <Text style={{ fontSize: 11, color: t.muted }}>本地自动保存</Text>
              </View>
              <Input
                multiline
                accessibilityLabel="分镜备注"
                value={shot.note}
                onChange={({ value }) => shots.update(l => l.map(s => s.id === shot.id ? { ...s, note: value } : s))}
                style={{
                  minHeight: 110,
                  padding: 8,
                  borderRadius: 9,
                  borderWidth: 1,
                  borderColor: t.edge,
                  backgroundColor: t.inputBg,
                  fontSize: 12.5,
                  color: t.ink,
                }}
              />
              <View style={{ ...row, justifyContent: "flex-end" }}>
                <Action theme={t} compact primary label="保存分镜备注" onPress={() => showToast("分镜备注已保存到本地")} />
              </View>
            </View>
            <View style={panelStyle(t)}>
              <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>对白气泡（快速定位）</Text>
              <Text style={{ fontSize: 11.5, color: t.muted }}>当前分镜支持方向微调与 4K 导出。</Text>
              <View style={row}>
                <Action theme={t} compact bordered label="上移" onPress={() => showToast("已执行：对白气泡上移")} />
                <Action theme={t} compact bordered label="下移" onPress={() => showToast("已执行：对白气泡下移")} />
                <Action theme={t} compact bordered label="导出 4K PNG" onPress={() => showToast("请通过 CLI 或导出工具执行 4K 导出")} />
              </View>
            </View>
          </Scroll>
        </View>
      );
    }

    // In-place Assistant View (replaces inspector, never side-by-side)
    if (assistantOpen()) {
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
          <View style={{ padding: 12, borderBottomWidth: 1, borderColor: t.edge, gap: 3 }}>
            <View style={{ ...row, justifyContent: "space-between" }}>
              <Text style={{ fontSize: 13.5, fontWeight: 600, color: t.ink }}>创作助手</Text>
              <Action theme={t} compact bordered label="返回工作栏" onPress={() => assistantOpen.set(false)} />
            </View>
            <Text style={{ fontSize: 11, color: t.muted }}>{`当前对象：插画工作台 · ${MODEL_LABELS[naiModel()]}`}</Text>
          </View>
          <View style={{ flex: 1, padding: 12, gap: 10 }}>
            <View style={panelStyle(t)}>
              <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>离线写词档案</Text>
              <Segmented
                theme={t}
                value={writerModel()}
                items={[
                  { id: "novelai", label: "NovelAI", disabled: editor.busy() || running() },
                  { id: "anima", label: "Anima", disabled: editor.busy() || running() },
                ]}
                onChange={v => writerModel.set(v)}
              />
              <Input
                testID="brief"
                accessibilityLabel="写词要求"
                multiline
                value={brief()}
                autoCorrect={false}
                autoCapitalize="none"
                placeholder={"质量：masterpiece\n画师：\n角色：\n主体：\n标签：\n负面："}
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
                disabled={!editor.clean() || !brief().trim() || drafting() || running()}
                onPress={() => {
                  editor.brief(writerModel(), brief());
                  assistantOpen.set(false);
                  inspectorTab.set("prompt");
                  showToast("已将离线写词结果写入提示词");
                }}
              />
            </View>
          </View>
        </View>
      );
    }

    // Standard 4-Tab Illustration Inspector
    const activeRefCount = (refMode() === "precise"
      ? preciseRefs().filter(x => x.enabled).length
      : vibeRefs().filter(x => x.enabled).length) + characters().length;

    const cost = estimateCostDetails({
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
    });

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
        {/* 4-Tab Segmented Header */}
        <View style={{ padding: 10, borderBottomWidth: 1, borderColor: t.edge }}>
          <Segmented
            theme={t}
            value={inspectorTab()}
            items={[
              { id: "prompt", label: "提示词" },
              { id: "refs", label: "角色", badge: activeRefCount },
              { id: "params", label: "参数" },
              { id: "props", label: "属性" },
            ]}
            onChange={v => inspectorTab.set(v)}
          />
        </View>

        {/* Scrollable Tab Body (isolated reactive scope so footer/status changes never remount Input) */}
        <Scroll style={{ flex: 1 }} contentStyle={{ padding: 10, paddingBottom: 14 }}>
          {() => inspectorTab() === "prompt"
            ? renderPromptTab(t)
            : inspectorTab() === "refs"
              ? renderRefsTab(t)
              : inspectorTab() === "params"
                ? renderParamsTab(t)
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
          <View style={{ ...row, justifyContent: "space-between" }}>
            <Text style={{ fontSize: 11, color: t.muted }}>
              {`${GATEWAY_PROFILES[gateway()].short} · ${genOp() === "t2i" ? "文生图" : genOp() === "i2i" ? "图生图" : "局部重绘"} · ${cost.shownSamples} 张 · ${cost.shownSteps} 步`}
            </Text>
            <View
              style={{
                paddingHorizontal: 8,
                paddingVertical: 2,
                borderRadius: 999,
                backgroundColor: cost.free ? t.okBg : t.tint,
              }}
            >
              <Text style={{ fontSize: 11, fontWeight: 600, color: cost.free ? t.ok : t.purple }}>
                {cost.text}
              </Text>
            </View>
          </View>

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
          ) : (
            <Button
              accessibilityLabel={genOp() === "inpaint" ? "局部重绘图像" : "生成图像"}
              onPress={() => showToast(`离线规则校验通过 · ${GATEWAY_PROFILES[gateway()].name} (${cost.text})`)}
              style={{
                height: 38,
                borderRadius: 999,
                backgroundColor: t.purple,
                backgroundImage: t.purpleGrad,
                alignItems: "center",
                justifyContent: "center",
                boxShadow: "0 6px 16px rgba(104, 88, 220, 0.28)",
              }}
            >
              <Text style={{ fontSize: 13.5, fontWeight: 600, color: "#FFFFFF" }}>
                {genOp() === "inpaint" ? "局部重绘图像" : "生成图像"}
              </Text>
            </Button>
          )}
        </View>
      </View>
    );
  }

  // ===== Central Canvas Stage (Illustration & Comic) =====
  function renderCanvasStage(t: ThemePalette) {
    const art = activeArt();
    const shot = activeShot();
    const variant = section() === "comic" ? shot.variant : art.variant;
    const frameW = ratio() === "1216x832" ? 360 : ratio() === "1024x1024" ? 300 : 268;
    const frameH = ratio() === "1216x832" ? 248 : ratio() === "1024x1024" ? 300 : 374;

    return (
      <View style={{ flex: 1, minWidth: 0, position: "relative", padding: 12, gap: 10 }}>
        {/* Floating Capsule Toolbar (B2) */}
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
            <Action theme={t} compact pill label="−" onPress={() => zoom.update(z => Math.max(60, z - 15))} />
            <Text style={{ fontSize: 11.5, color: t.muted, paddingHorizontal: 5, fontVariant: ["tabular-nums"] }}>
              {`${zoom()}%`}
            </Text>
            <Action theme={t} compact pill label="+" onPress={() => zoom.update(z => Math.min(160, z + 15))} />
            <View style={{ width: 1, height: 14, backgroundColor: t.edge, marginHorizontal: 3 }} />
            <Action theme={t} compact pill label="适应窗口" onPress={() => zoom.set(100)} />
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
            <View style={{ width: 1, height: 14, backgroundColor: t.edge, marginHorizontal: 3 }} />
            <Action
              theme={t}
              compact
              pill
              selected={directorOpen()}
              label="Director 工具"
              onPress={() => directorOpen.update(v => !v)}
            />
          </View>
        </View>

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
        <View style={{ flex: 1, minHeight: 0, alignItems: "center", justifyContent: "center", overflow: "hidden" }}>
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
          ) : image()?.thumbnail ? (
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

        {/* Bottom Recent Images Strip (B3, Illustration only) */}
        {section() === "illustration" ? (
          <View
            style={{
              ...island(t, 14),
              flexDirection: "row",
              alignItems: "center",
              justifyContent: "space-between",
              padding: 8,
              gap: 10,
            }}
          >
            <View style={{ ...row, gap: 7 }}>
              {artworks().map(a => {
                const active = a.id === activeArtId();
                return (
                  <Button
                    accessibilityLabel={a.name}
                    onPress={() => { activeArtId.set(a.id); image.set(null); }}
                    style={{
                      padding: 2,
                      borderRadius: 10,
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
                  {image()?.title ?? art.name}
                </Text>
                <Text style={{ fontSize: 11, color: t.muted }}>
                  {`${MODEL_LABELS[art.model]} · ${art.ratio.replace("x", "×")}`}
                </Text>
              </View>
              <Action theme={t} compact primary label="套用参数" onPress={() => applyArtParams(art)} />
            </View>
          </View>
        ) : null}
      </View>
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

    const committed = signal(tok.weight);
    const preview = signal(tok.weight);
    const atDefault = computed(() => preview() === 1);
    const draft = signal<string | null>(null);
    const setW = (nextW: number) => {
      draft.set(null);
      if (activeToken() !== sel || activePrompt() !== raw) return;
      nextW = roundWeight(nextW);
      const updated = updatePromptTokenWeight(raw, sel.index, nextW);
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

  // ===== Settings / Appearance / 3-Gateway Modal =====
  function renderSettingsModal(t: ThemePalette) {
    const mode = modalMode();
    if (!mode) return null;
    const title = mode === "theme" ? "外观与主题" : mode === "api" ? "接口兼容（官方 / Langbai / YesNAI）" : "配置设置";
    const gp = GATEWAY_PROFILES[gateway()];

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
            accessibilityLabel="关闭设置弹窗背景"
            onPress={() => modalMode.set(null)}
            style={{ position: "absolute", top: 0, right: 0, bottom: 0, left: 0 }}
          />
          <View
            style={{
              width: 468,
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
              <Text style={{ fontSize: 14, fontWeight: 600, color: t.ink }}>{title}</Text>
              <Action theme={t} compact bordered label="关闭" onPress={() => modalMode.set(null)} />
            </View>

            <Scroll style={{ maxHeight: 520 }} contentStyle={{ padding: 14, gap: 12 }}>
              {mode === "theme" || mode === "all" ? (
                <View style={{ gap: 8 }}>
                  <View style={{ ...row, justifyContent: "space-between" }}>
                    <Text style={{ fontSize: 12, color: t.muted }}>界面主题（纯深通透液态玻璃）</Text>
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
              ) : null}

              {mode === "api" || mode === "all" ? (
                <View style={{ gap: 10 }}>
                  <View style={{ ...row, justifyContent: "space-between" }}>
                    <Text style={{ fontSize: 12, color: t.muted }}>仅兼容以下 3 个生图接口</Text>
                    <Text style={{ fontSize: 11.5, fontWeight: 600, color: t.ink }}>实时适配规则与计费</Text>
                  </View>
                  <View style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: 8 }}>
                    {(["official", "langbai", "yesnai"] as NovelAiGateway[]).map(id => {
                      const p = GATEWAY_PROFILES[id];
                      const active = gateway() === id;
                      return (
                        <Button
                          accessibilityLabel={p.name}
                          selected={active}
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
                      <Text style={{ fontSize: 11.5, color: t.inkSoft, flex: 1 }}>生图前自动调用中转询价端点（0 扣费预估）</Text>
                      <IosSwitch theme={t} checked={quoteBeforeGenerate()} label="中转询价" onChange={v => quoteBeforeGenerate.set(v)} />
                    </View>
                  </View>
                </View>
              ) : null}

              <Text style={{ fontSize: 11, color: t.muted, lineHeight: 16 }}>
                三家均支持 Director 工具（/augment-image）与独立放大（/upscale）；切换站点后，「参数 / 角色 / 属性」与底部估算会立即按各站规则联动。
              </Text>
            </Scroll>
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
    const isCanvasWs = section() === "illustration" || section() === "comic";
    const showRight = isCanvasWs || assistantOpen();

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
            ...island(t, 16),
            marginTop: 10,
            marginHorizontal: 12,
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
              section.set(v);
              if (v === "style" || v === "outputs") assistantOpen.set(false);
            }}
          />

          {/* Right Action Controls */}
          <View style={{ flex: 1, flexDirection: "row", alignItems: "center", justifyContent: "flex-end", gap: 6 }}>
            <Action
              theme={t}
              bordered
              selected={assistantOpen()}
              label="创作助手"
              disabled={editing()}
              onPress={() => assistantOpen.update(v => !v)}
            />
            <Action
              theme={t}
              bordered
              selected={modalMode() === "theme"}
              label="主题"
              disabled={editing()}
              onPress={() => modalMode.set("theme")}
            />
            <Action
              theme={t}
              bordered
              selected={modalMode() === "all" || modalMode() === "api"}
              label="设置"
              disabled={editing()}
              onPress={() => modalMode.set("all")}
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
            <Text style={{ fontSize: 12, color: t.alert, flex: 1 }}>还有未保存的内容</Text>
            <Action theme={t} compact bordered label="继续编辑" onPress={() => confirmClose.set(false)} />
            <Action
              theme={t}
              compact
              primary
              label="放弃未保存内容并关闭"
              disabled={editor.busy() || editing() || running()}
              onPress={close}
            />
          </View>
        ) : null}

        {/* Main Workspace Body */}
        <View style={{ flex: 1, minHeight: 0, flexDirection: "row" }}>
          {/* Comic Left Storyboard Sidebar (B0) */}
          {section() === "comic" ? (
            <View
              style={{
                ...island(t, 18),
                width: 224,
                marginTop: 10,
                marginLeft: 12,
                marginBottom: 12,
                overflow: "hidden",
              }}
            >
              <View style={{ ...row, justifyContent: "space-between", padding: 11, borderBottomWidth: 1, borderColor: t.edge }}>
                <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>第一幕 · 雨夜站台</Text>
                <Action
                  theme={t}
                  compact
                  bordered
                  label="+ 分镜"
                  onPress={() => {
                    const n = shots().length + 1;
                    const id = "shot-" + n;
                    shots.update(l => [
                      ...l,
                      { id, code: String(n).padStart(2, "0"), title: `新建分镜 ${n}`, variant: "forest", note: "在这里填写画面、镜头或对白备注。" },
                    ]);
                    activeShotId.set(id);
                    showToast(`已新建分镜 ${String(n).padStart(2, "0")}`);
                  }}
                />
              </View>
              <Scroll style={{ flex: 1 }} contentStyle={{ padding: 9, gap: 8 }}>
                {shots().map(s => {
                  const active = s.id === activeShotId();
                  return (
                    <Button
                      accessibilityLabel={`分镜 ${s.code} ${s.title}`}
                      selected={active}
                      onPress={() => activeShotId.set(s.id)}
                      style={{
                        flexDirection: "row",
                        alignItems: "center",
                        gap: 9,
                        padding: 7,
                        borderRadius: 11,
                        borderWidth: 1,
                        borderColor: active ? t.purple : t.edge,
                        backgroundColor: active ? t.tint : t.cardBg,
                      }}
                    >
                      <ArtSwatch variant={s.variant} width={40} height={48} radius={6} />
                      <View style={{ flex: 1, gap: 2 }}>
                        <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>{`分镜 ${s.code}`}</Text>
                        <Text style={{ fontSize: 11, color: t.muted }}>{s.title}</Text>
                      </View>
                    </Button>
                  );
                })}
              </Scroll>
            </View>
          ) : null}

          {/* Center Canvas or Full-Width Style / Assets Catalog (isolated reactive scope) */}
          {() => isCanvasWs ? (
            renderCanvasStage(t)
          ) : (
            <Catalog
              studio={props.studio}
              section={section()}
              theme={t}
              selectSection={section.set}
              preview={item => {
                image.set(item);
                result.set("");
                compareOpen.set(false);
                section.set("illustration");
              }}
              applyStyle={(styleCode, title) => {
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
        </View>

        {/* Floating Overlays (fine-grained reactive scopes) */}
        {() => renderWeightPopover(t)}
        {() => renderSettingsModal(t)}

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
                backgroundColor: "#232036",
                paddingHorizontal: 14,
                paddingVertical: 7,
                borderRadius: 999,
                boxShadow: "0 10px 26px rgba(0,0,0,0.22)",
              }}
            >
              <Text style={{ fontSize: 12, color: "#FFFFFF" }}>{toast()}</Text>
            </View>
          </View>
        ) : null}
      </View>
    );
  }

  return (
    <Window
      id="main"
      title={props.sample ? "绘格 · 临时测试项目" : "绘格"}
      minSize={{ width: 620, height: 560 }}
      restoreBounds
      backdrop="window"
      closeOnPress={false}
      onClosePress={() => {
        if (editing() || editor.busy() || editor.pending() || brief().trim() || running()) confirmClose.set(true);
        else close();
      }}
    >
      {body}
    </Window>
  );
}
