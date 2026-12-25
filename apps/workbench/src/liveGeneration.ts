import { sizeIssue } from "./gptResolution";
import type { LiveImageEdit } from "huige-native";

// Freeze and recheck the same destination and cost text before dispatch.
export function offerSummary(offer: {label:string; message:string}): string {
  return offer.label + " · " + offer.message;
}

// Agent-origin operations never inherit the manual auto-send preference.
export function needsGenerationReview(forceReview: boolean, manualConfirm?: boolean): boolean {
  return forceReview || manualConfirm !== false;
}

export const serviceNames = { novelai: "NovelAI", gpt_image: "GPT Image", gemini: "Nano Banana" } as const;
export type Service = keyof typeof serviceNames;
export const liveModels = {
  novelai: ["nai-diffusion-4-5-full", "nai-diffusion-4-5-curated", "nai-diffusion-5-full", "nai-diffusion-5-curated"],
  gpt_image: ["gpt-image-2.6-flare", "gpt-image-2.6-sunburst", "gpt-image-2.5-flare", "gpt-image-2.5-sunburst"],
  gemini: ["gemini-3.1-flash-image", "gemini-2.5-flash-image", "gemini-nano-banana-3"],
} as const;
// Switching profiles caches saved project text as well as unsaved drafts.
export function retainPrompt(
  cache: Map<string, {positive:string; negative:string}>, unsaved: Set<string>,
  model: string, bound: boolean, text: {positive:string; negative:string},
) {
  cache.set(model, {positive:text.positive, negative:text.negative});
  if (!bound && (text.positive || text.negative)) unsaved.add(model);
}

export interface LiveOptions {
  provider: Service; model: string; expectedVersion: string; positive: string; negative: string;
  size: string; quality: string; aspectRatio: string; imageSize: string; outputFormat: string;
  steps: number; guidance: number; seed: string; sampler: string; noiseSchedule: string;
  characters: {positive: string;negative: string;x?: number;y?: number}[];
  assets: string[];
}

// Freeze only fields belonging to this exact provider. No arbitrary URL, token, file
// path or implicit canvas input is accepted here; Rust revalidates the command.
export function freezeEdit(o: LiveOptions, operationId: string): LiveImageEdit {
  if (!o.positive.trim()) throw Error("请先保存提示词");
  const base = {provider:o.provider, model:o.model, expectedVersion:o.expectedVersion, operationId, positive:o.positive};
  if (o.provider === "novelai") {
    if (o.assets.length) throw Error("当前 NovelAI 入口仅支持文生图");
    const seed = o.seed.trim() ? Number(o.seed) : undefined;
    if (seed !== undefined && (!/^\d+$/.test(o.seed.trim()) || !Number.isSafeInteger(seed) || seed > 4294967295))
      throw Error("Seed 必须是 0 至 4294967295 的整数，或留空");
    const [width,height] = o.size.split("x").map(Number);
    return {...base, negative:o.negative, width,height, steps:o.steps, guidance:o.guidance,
      sampler:o.sampler,noiseSchedule:o.noiseSchedule, ...(seed === undefined ? {} : {seed}),
      ...(o.characters.length ? {characters:o.characters.map(c=>({...c}))} : {}) };
  }
  const inputs = o.assets.length ? {inputAssetIds:[...o.assets]} : {};
  if (o.provider === "gemini") return {...base,...inputs,aspectRatio:o.aspectRatio,
    ...(o.model !== "gemini-2.5-flash-image" && o.imageSize !== "auto" ? {imageSize:o.imageSize} : {})};
  const issue = sizeIssue(o.size);
  if (issue) throw Error(issue);
  const [width,height] = o.size.split("x").map(Number);
  return {...base,...inputs,quality:o.quality,outputFormat:o.outputFormat,
    ...(o.size !== "auto" ? {width,height} : {})};
}
