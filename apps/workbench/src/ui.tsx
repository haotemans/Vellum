import { Image, Text, type ImageAsset } from "nsh";
import { Button } from "nsh/base";

export type ThemeId = "apple" | "sony" | "muji" | "linear";

export interface ThemePalette {
  id: ThemeId;
  name: string;
  desc: string;
  bg: string;
  paper: string;
  canvas: string;
  ink: string;
  muted: string;
  edge: string;
  purple: string;
  purpleHover: string;
  tint: string;
  wash: string;
  alert: string;
}

export const THEMES: Record<ThemeId, ThemePalette> = {
  apple: {
    id: "apple",
    name: "57色 · 薰衣草",
    desc: "苹果液态玻璃 · 柔和色环",
    bg: "#F3F1FAEA",
    paper: "#FFFFFFD9",
    canvas: "#F4F3FA",
    ink: "#292739",
    muted: "#6A687E",
    edge: "#E7E5F1",
    purple: "#6858DC",
    purpleHover: "#5342C3",
    tint: "#EFEAFF",
    wash: "#F7F6FC",
    alert: "#925016",
  },
  sony: {
    id: "sony",
    name: "暗光 · 极简",
    desc: "暗室琉璃 · 高对比数据",
    bg: "#131722EE",
    paper: "#1E2434CC",
    canvas: "#171C2A",
    ink: "#EDF1FA",
    muted: "#9BA3B8",
    edge: "#323A52",
    purple: "#5B9CFF",
    purpleHover: "#3F87F5",
    tint: "#243452",
    wash: "#232A3C",
    alert: "#F59E0B",
  },
  muji: {
    id: "muji",
    name: "暖纸 · 画室",
    desc: "米白磨砂 · 柔和画册感",
    bg: "#F6EFE4EE",
    paper: "#FFFBF4D9",
    canvas: "#F3EBE0",
    ink: "#322A24",
    muted: "#766A60",
    edge: "#E6DDD0",
    purple: "#C65D3B",
    purpleHover: "#A84A2C",
    tint: "#F8E7DF",
    wash: "#F4ECE1",
    alert: "#9A3412",
  },
  linear: {
    id: "linear",
    name: "冰灰 · 高密",
    desc: "冷灰高密度 · 极客效率流",
    bg: "#ECF0F7EE",
    paper: "#F9FBFFDD",
    canvas: "#E9EFF8",
    ink: "#1E2538",
    muted: "#5D6882",
    edge: "#D8E0EE",
    purple: "#3B5BFF",
    purpleHover: "#2947E6",
    tint: "#E6ECFF",
    wash: "#EFF3FA",
    alert: "#B45309",
  },
};

export const colors = {
  ink: "#292739", muted: "#6A687E", edge: "#E7E5F1", paper: "#FFFFFF",
  purple: "#6858DC", tint: "#EFEAFF", wash: "#F7F6FC", alert: "#925016",
};

export function panelStyle(t: ThemePalette = THEMES.apple) {
  return {
    backgroundColor: t.paper, borderWidth: 1, borderColor: t.edge,
    borderRadius: 12, padding: 12, gap: 8,
  };
}

export const panel = panelStyle(THEMES.apple);
export const row = { flexDirection: "row", alignItems: "center", gap: 6 } as const;
export const caption = { fontSize: 12, color: colors.muted };
export const heading = { fontSize: 14, fontWeight: 600, color: colors.ink };

export function Action(props: {
  label: string; icon?: ImageAsset; selected?: boolean; primary?: boolean;
  disabled?: boolean; theme?: ThemePalette; onPress: () => void;
}) {
  const t = props.theme ?? THEMES.apple;
  return <Button
    accessibilityLabel={props.label} tooltip={props.icon ? props.label : undefined}
    selected={props.selected} disabled={props.disabled} onPress={props.onPress}
    style={{ height: 32, minWidth: 32, paddingHorizontal: props.icon ? 6 : 10,
      alignItems: "center", justifyContent: "center", borderRadius: 8, borderWidth: 1,
      borderColor: "transparent", backgroundColor: props.primary ? t.purple : "transparent" }}
    selectedStyle={{ backgroundColor: t.tint }}
    focusVisibleStyle={{ borderColor: t.purple }}
    hoverStyle={{ backgroundColor: props.primary ? t.purpleHover : t.wash }}
    disabledStyle={{ opacity: 0.42 }}>
    {props.icon ? <Image src={props.icon} style={{ width: 18, height: 18 }} />
      : <Text style={{ fontSize: 13, fontWeight: props.selected ? 600 : 500,
        color: props.primary ? "#FFFFFF" : props.selected ? t.purple : t.ink }}>{props.label}</Text>}
  </Button>;
}
