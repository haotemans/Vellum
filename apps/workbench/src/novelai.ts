export type NovelAiGateway = "official" | "langbai" | "yesnai";
export type NovelAiModel = "v5_full" | "v5_curated" | "v45_full" | "v45_curated";
export type NovelAiEffort = "high" | "medium";
export type NovelAiOperation = "t2i" | "i2i" | "inpaint";
export type RefMode = "precise" | "vibe";
export type RefKind = "character" | "style" | "character_and_style" | "outfit";
export type AspectRatioId = "832x1216" | "1024x1024" | "1216x832";

export interface GatewayProfile {
  id: NovelAiGateway;
  name: string;
  short: string;
  baseUrl: string;
  endpoint: string;
  quoteEndpoint: string | null;
  tokenPrefix: string;
  unit: string;
  desc: string;
}

export const GATEWAY_PROFILES: Record<NovelAiGateway, GatewayProfile> = {
  official: {
    id: "official",
    name: "NovelAI 官方",
    short: "官方直连",
    baseUrl: "https://image.novelai.net",
    endpoint: "POST /ai/generate-image",
    quoteEndpoint: null,
    tokenPrefix: "pst-...",
    unit: "Anlas",
    desc: "全模型与 V5 Effort、精准参考、Vibe、Director 工具完整开放",
  },
  langbai: {
    id: "langbai",
    name: "Langbai 中转",
    short: "Langbai",
    baseUrl: "https://nai.langbai.cc",
    endpoint: "POST /ai/generate-image",
    quoteEndpoint: "POST /ai/generate-image/request-price",
    tokenPrefix: "lb_nai_...",
    unit: "点",
    desc: "原生透传；单次 1 张，V5 不支持 Vibe，V5 Medium 为独立模型",
  },
  yesnai: {
    id: "yesnai",
    name: "YesNovelAI",
    short: "YesNAI",
    baseUrl: "https://nai.rinko.ai",
    endpoint: "POST /native/ai/generate-image",
    quoteEndpoint: "POST /ai/generate-image/quote",
    tokenPrefix: "ynai-...",
    unit: "Gems",
    desc: "原生 /native 严格校验；V5 仅免费标准文生图（≤28步/单张），V4.5 全功能",
  },
};

export const MODEL_LABELS: Record<NovelAiModel, string> = {
  v5_full: "NovelAI V5 Full",
  v5_curated: "NovelAI V5 Curated",
  v45_full: "NovelAI V4.5 Full",
  v45_curated: "NovelAI V4.5 Curated",
};

export function isV5Model(model: NovelAiModel): boolean {
  return model === "v5_full" || model === "v5_curated";
}

export function resolveModelApiId(
  gateway: NovelAiGateway,
  model: NovelAiModel,
  effort: NovelAiEffort,
  op: NovelAiOperation,
): string {
  const inpaint = op === "inpaint";
  if (model === "v5_full") {
    if (gateway === "langbai" && effort === "medium") {
      return inpaint ? "nai-diffusion-5-full-medium-inpainting" : "nai-diffusion-5-full-medium";
    }
    return inpaint ? "nai-diffusion-5-full-inpainting" : "nai-diffusion-5-full";
  }
  if (model === "v5_curated") return "nai-diffusion-5-curated";
  if (model === "v45_full") return inpaint ? "nai-diffusion-4-5-full-inpainting" : "nai-diffusion-4-5-full";
  return inpaint ? "nai-diffusion-4-5-curated-inpainting" : "nai-diffusion-4-5-curated";
}

export interface BackendRules {
  maxSamples: number;
  maxSteps: number;
  allowEdits: boolean;
  allowPreciseRef: boolean;
  allowVibe: boolean;
  allowEffort: boolean;
  effortLabel: string;
  refReason: string;
  vibeReason: string;
  editsReason: string;
}

export function getBackendRules(
  gateway: NovelAiGateway,
  model: NovelAiModel,
  effort: NovelAiEffort,
  op: NovelAiOperation,
): BackendRules {
  const v5 = isV5Model(model);
  const v5Full = model === "v5_full";
  const v5Med = v5Full && effort === "medium";
  const inpaint = op === "inpaint";

  if (gateway === "langbai") {
    return {
      maxSamples: 1,
      maxSteps: v5Med ? 14 : 50,
      allowEdits: true,
      allowPreciseRef: !(v5 && (inpaint || v5Med)),
      allowVibe: !v5 && !inpaint,
      allowEffort: v5Full,
      effortLabel: "映射至 V5 Medium 独立模型 (固定14步)",
      refReason: v5 && inpaint
        ? "Langbai 的 V5 局部重绘暂未开放精准参考"
        : v5Med ? "Langbai 的 V5 Medium 模型暂未开放精准参考" : "",
      vibeReason: v5
        ? "Langbai 仅 V4.5 Full / Curated 支持 Vibe（V5 全系不支持）"
        : inpaint ? "Langbai 的局部重绘模型不支持 Vibe" : "",
      editsReason: "",
    };
  }
  if (gateway === "yesnai") {
    return {
      maxSamples: v5 ? 1 : 4,
      maxSteps: v5 ? 28 : 50,
      allowEdits: !v5,
      allowPreciseRef: !v5,
      allowVibe: !v5,
      allowEffort: false,
      effortLabel: "YesNAI 未开放 Effort",
      refReason: v5 ? "YesNAI 的 V5 目前仅开放免费标准文生图（≤28 步/单张），精准参考请切 V4.5" : "",
      vibeReason: v5 ? "YesNAI 的 V5 目前仅开放免费标准文生图，Vibe 请切 V4.5" : "",
      editsReason: v5 ? "YesNAI 的 V5 目前仅开放免费标准文生图，图生图/重绘请切 V4.5" : "",
    };
  }
  return {
    maxSamples: 4,
    maxSteps: v5Med ? 14 : 50,
    allowEdits: true,
    allowPreciseRef: true,
    allowVibe: true,
    allowEffort: v5Full,
    effortLabel: "V5 Full 官方 Effort 档位",
    refReason: "",
    vibeReason: "",
    editsReason: "",
  };
}

export interface CostEstimate {
  text: string;
  free: boolean;
  shownSteps: number;
  shownSamples: number;
}

export function estimateCostDetails(params: {
  gateway: NovelAiGateway;
  model: NovelAiModel;
  effort: NovelAiEffort;
  op: NovelAiOperation;
  ratio: AspectRatioId;
  steps: number;
  samples: number;
  refMode: RefMode;
  preciseCount: number;
  vibeCount: number;
}): CostEstimate {
  const rules = getBackendRules(params.gateway, params.model, params.effort, params.op);
  const v5 = isV5Model(params.model);
  const v5Med = params.model === "v5_full" && params.effort === "medium";
  const effSteps = v5Med ? 14 : params.steps;
  const shownSteps = Math.min(effSteps, rules.maxSteps);
  const shownSamples = Math.min(params.samples, rules.maxSamples);

  if (params.gateway === "langbai") {
    const base = v5Med ? 20 : v5 ? 35 : 10;
    const refPts = params.refMode === "precise" && rules.allowPreciseRef ? params.preciseCount * (v5 ? 60 : 8) : 0;
    const vibePts = params.refMode === "vibe" && rules.allowVibe ? params.vibeCount * 10 : 0;
    return { text: `Langbai 约 ${base + refPts + vibePts} 点`, free: false, shownSteps, shownSamples };
  }
  if (params.gateway === "yesnai") {
    const standardRatio = params.ratio === "832x1216" || params.ratio === "1216x832" || params.ratio === "1024x1024";
    const free = params.op === "t2i" && shownSteps <= 28 && shownSamples === 1
      && params.preciseCount === 0 && params.vibeCount === 0 && standardRatio;
    return { text: free ? "YesNAI 0 Gems (免费)" : "YesNAI /quote 报价", free, shownSteps, shownSamples };
  }
  const extraVibe = Math.max(0, params.vibeCount - 4) * 2;
  const opusFree = shownSteps <= 28 && shownSamples === 1 && params.preciseCount === 0 && extraVibe === 0;
  if (opusFree) return { text: "Opus 0 Anlas", free: true, shownSteps, shownSamples };
  const est = Math.ceil((shownSteps / 28) * 17) * shownSamples + params.preciseCount * 5 + extraVibe;
  return { text: `约 ${est} Anlas`, free: false, shownSteps, shownSamples };
}

export function estimateCostBadge(params: {
  gateway: NovelAiGateway;
  model: NovelAiModel;
  effort: NovelAiEffort;
  op: NovelAiOperation;
  steps: number;
  samples: number;
  refMode: RefMode;
  preciseCount: number;
  vibeCount: number;
}): string {
  return estimateCostDetails({ ...params, ratio: "832x1216" }).text;
}

export interface PayloadSummary {
  profile: GatewayProfile;
  modelId: string;
  batchMode: string;
  quoteNote: string;
  omitted: string;
}

export function getEffectivePayloadSummary(params: {
  gateway: NovelAiGateway;
  model: NovelAiModel;
  effort: NovelAiEffort;
  op: NovelAiOperation;
  samples: number;
  refMode: RefMode;
  activeRefs: number;
  minimalPayload: boolean;
  strictSchemaFilter: boolean;
}): PayloadSummary {
  const profile = GATEWAY_PROFILES[params.gateway];
  const rules = getBackendRules(params.gateway, params.model, params.effort, params.op);
  const omitted: string[] = [];
  if (params.gateway === "yesnai" && params.strictSchemaFilter) {
    omitted.push("未知/别名字段(controlnet/vibes)");
  }
  if (!rules.allowEffort && params.model === "v5_full") omitted.push("effort");
  if (!rules.allowPreciseRef && params.refMode === "precise" && params.activeRefs > 0) omitted.push("director_reference_*");
  if (!rules.allowVibe && params.refMode === "vibe" && params.activeRefs > 0) omitted.push("reference_image_multiple");
  if (params.minimalPayload && params.activeRefs === 0) omitted.push("未启用参考字段");

  return {
    profile,
    modelId: resolveModelApiId(params.gateway, params.model, params.effort, params.op),
    batchMode: params.gateway === "langbai"
      ? "单次 n_samples = 1（并发 1 / 最多排队 3）"
      : params.gateway === "yesnai" && isV5Model(params.model)
        ? "V5 免费标准单张（n_samples = 1, ≤28 步）"
        : `n_samples = ${Math.min(params.samples, rules.maxSamples)}`,
    quoteNote: profile.quoteEndpoint ? `支持 ${profile.quoteEndpoint}（0 扣费询价）` : "客户端本地估算 Anlas",
    omitted: omitted.length ? omitted.join("、") : "无（完整原生发包）",
  };
}

export interface PromptToken {
  raw: string;
  core: string;
  text: string;
  label: string;
  isArtist: boolean;
  weight: number;
  start: number;
}

export const WEIGHT_STEP = 0.01;
export const WEIGHT_LIMIT = 3;

export function roundWeight(value: number): number {
  return Math.round(Math.max(-WEIGHT_LIMIT, Math.min(WEIGHT_LIMIT, value)) * 100) / 100;
}

export function parseWeightInput(text: string): number | null {
  const s = text.trim();
  if (!/^[+-]?(?:\d+(?:\.\d{0,2})?|\.\d{1,2})$/.test(s)) return null;
  const weight = Number(s);
  return Math.abs(weight) <= WEIGHT_LIMIT ? roundWeight(weight) : null;
}

export function parsePromptTokens(raw: string): PromptToken[] {
  const tokens: PromptToken[] = [];
  for (const match of raw.matchAll(/[^,，\n]+/g)) {
    const seg = match[0].trim();
    if (!seg) continue;
    const start = match.index + match[0].indexOf(seg);
    const m = seg.match(/^(?:(-?\d+(?:\.\d+)?)::)?(.+?)(?:::)?$/);
    let weight = 1.0;
    let core = seg;
    if (m) {
      if (m[1]) {
        const parsed = Number.parseFloat(m[1]);
        if (Number.isFinite(parsed)) {
          weight = roundWeight(parsed);
        }
      }
      core = m[2].trim();
    }
    const isArtist = /^artist:/i.test(core);
    const label = isArtist ? core.replace(/^artist:/i, "").trim() : core;
    tokens.push({ raw: seg, core, text: core, label, isArtist, weight, start });
  }
  return tokens;
}

export function formatPromptToken(token: Pick<PromptToken, "core" | "weight"> | { text: string; weight: number }): string {
  const core = "core" in token ? token.core : token.text;
  if (Math.abs(token.weight - 1.0) < 0.005) return core;
  return `${token.weight.toFixed(2)}::${core}::`;
}

export function serializePromptTokens(tokens: PromptToken[]): string {
  return tokens.map(formatPromptToken).join(", ");
}

export function updatePromptTokenWeight(raw: string, index: number, weight: number): string {
  const token = parsePromptTokens(raw)[index];
  if (!token || !Number.isFinite(weight)) return raw;
  const replacement = formatPromptToken({ core: token.core, weight: roundWeight(weight) });
  return raw.slice(0, token.start) + replacement + raw.slice(token.start + token.raw.length);
}

export function deletePromptToken(raw: string, index: number): string {
  const tokens = parsePromptTokens(raw);
  if (index < 0 || index >= tokens.length) return raw;
  tokens.splice(index, 1);
  return serializePromptTokens(tokens);
}

export function appendPromptTag(raw: string, tag: string, prioritizeArtist = true): string {
  const clean = tag.trim();
  if (!clean) return raw;
  const tokens = parsePromptTokens(raw);
  const incoming = parsePromptTokens(clean);
  for (const tok of incoming) {
    if (tokens.some(t => t.core.toLowerCase() === tok.core.toLowerCase())) continue;
    if (prioritizeArtist && tok.isArtist) tokens.unshift(tok);
    else tokens.push(tok);
  }
  return serializePromptTokens(tokens);
}
