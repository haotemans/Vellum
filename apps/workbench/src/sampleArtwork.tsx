// Illustrations for the explicit offline UX fixture only. Production never publishes
// any of these names, images, references or parameters as a real work.
import { View } from "nsh";
import type { AspectRatioId, NovelAiModel } from "./novelai";
export type ArtVariant = "twilight" | "snow" | "cafe" | "forest";
export interface DemoArtwork {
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

export function ArtSwatch(props: { variant: ArtVariant; width: number; height: number; radius?: number }) {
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

export const sampleWorks: readonly DemoArtwork[] = [
    { id: "art-1", name: "twilight_station_01.png", variant: "twilight", model: "v5_full", ratio: "832x1216", cfg: 5.0, steps: 28, seed: "39481024", positive: "1.15::artist:ask_(askzy)::, 0.95::artist:ciloranko::, 1girl, twilight train platform, painterly light" },
    { id: "art-2", name: "snow_ridge_sketch.png", variant: "snow", model: "v5_full", ratio: "1216x832", cfg: 5.5, steps: 30, seed: "88210419", positive: "1girl, snowy mountain ridge, clear winter sky, scarf fluttering" },
    { id: "art-3", name: "warm_cafe_window.png", variant: "cafe", model: "v45_full", ratio: "1024x1024", cfg: 4.5, steps: 24, seed: "12093411", positive: "cozy window seat cafe, late afternoon sunlight, warm pastel" },
    { id: "art-4", name: "misty_forest_path.png", variant: "forest", model: "v45_full", ratio: "832x1216", cfg: 5.0, steps: 28, seed: "66310982", positive: "quiet forest shrine path, dappled sunlight, soft atmospheric haze" },
  ];
