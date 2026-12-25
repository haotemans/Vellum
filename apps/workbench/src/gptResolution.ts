export const tiers = ["标准", "高清", "超清"] as const;
export const ratios = ["1:1", "16:9", "9:16", "3:2", "2:3"] as const;
type Ratio = typeof ratios[number];
type Tier = typeof tiers[number];
const presets: Record<Ratio, readonly string[]> = {
  "1:1": ["1024x1024", "2048x2048", "2880x2880"],
  "16:9": ["1536x864", "2560x1440", "3840x2160"],
  "9:16": ["864x1536", "1440x2560", "2160x3840"],
  "3:2": ["1536x1024", "2304x1536", "3456x2304"],
  "2:3": ["1024x1536", "1536x2304", "2304x3456"],
};

export type Resolution = {
  mode: "自动" | "预设" | "跟随参考图" | "自定义";
  ratio: Ratio;
  tier: Tier;
  width: string;
  height: string;
  flipped: boolean;
};

export function fromSize(size = "1024x1024"): Resolution {
  const ratio = ratios.find(r => presets[r].includes(size));
  const [width, height] = (size === "auto" ? "1024x1024" : size).split("x");
  return { mode: ratio ? "预设" : size === "auto" ? "自动" : "自定义",
    ratio: ratio ?? "1:1", tier: ratio ? tiers[presets[ratio].indexOf(size)] : "标准",
    width, height, flipped: false };
}

// Keep validation aligned with huige-provider::gpt_image::output_size.
export function sizeIssue(size: string): string {
  if (size === "auto") return "";
  if (!/^[1-9][0-9]*x[1-9][0-9]*$/.test(size)) return "宽和高须为正整数";
  const [w,h] = size.split("x").map(Number);
  if (Math.max(w,h) > 3840) return "单边不能超过 3840 像素";
  if (w % 16 || h % 16) return "宽和高都须为 16 的倍数";
  if (Math.max(w,h) > 3 * Math.min(w,h)) return "宽高比须在 1:3 至 3:1 之间";
  if (w*h < 655360 || w*h > 8294400) return "总像素须在 655,360 至 8,294,400 之间";
  return "";
}

export function swapSize(s: Resolution): Resolution {
  if (s.mode === "跟随参考图") return { ...s, flipped: !s.flipped };
  if (s.mode === "预设") return { ...s, ratio: s.ratio.split(":").reverse().join(":") as Ratio };
  return { ...s, width: s.height, height: s.width };
}

type Dimensions = { width: number; height: number };
export function resolveSize(s: Resolution, ref?: Dimensions | null) {
  if (s.mode === "自动") return { size: "auto", error: "" };
  const level = tiers.indexOf(s.tier);
  if (s.mode === "预设") return { size: presets[s.ratio][level], error: "" };
  if (s.mode === "自定义") {
    const size = s.width + "x" + s.height;
    return { size, error: sizeIssue(size) };
  }
  if (!ref) return { size: "", error: "请先添加参考图" };
  const w = s.flipped ? ref.height : ref.width, h = s.flipped ? ref.width : ref.height;
  if (w <= 0 || h <= 0 || Math.max(w,h) > 3 * Math.min(w,h))
    return { size: "", error: "参考图比例超出 1:3 至 3:1，请改用自定义" };
  const exact = ratios.find(r => {
    const [x,y] = r.split(":").map(Number);
    return w*y === h*x;
  });
  if (exact) return { size: presets[exact][level], error: "" };

  // Search on the 16px grid near the target area. Prefer the source aspect
  // ratio, with a small penalty for reducing the requested pixel count.
  const aspect = Math.max(w,h) / Math.min(w,h);
  const area = Math.min([1327104,3686400,8294400][level], 3840*3840 / aspect);
  let best = Infinity, size = "";
  const edge = Math.sqrt(area * aspect);
  for (let x = Math.floor(edge/16)*16; x >= edge*0.9; x -= 16) {
    for (const y of [Math.floor(x/aspect/16)*16, Math.ceil(x/aspect/16)*16]) {
      if (x*y > 8294400 || x > 3*y) continue;
      const score = Math.abs(x/y/aspect - 1) + 0.05 * Math.abs(x*y/area - 1);
      if (score < best) {
        best = score;
        size = w >= h ? x+"x"+y : y+"x"+x;
      }
    }
  }
  return { size, error: sizeIssue(size) };
}
