import { computed, Image, Text, View, type ImageAsset, type ViewStyle } from "nsh";
import { Button, Input, Slider, Switch, Tooltip } from "nsh/base";

export type ThemeId = "apple" | "sony" | "muji" | "linear";

export const LAYOUT = {
  pageMargin: 12,
  topGap: 10,
  islandGap: 10,
  pagePad: 14,
} as const;

export interface ThemePalette {
  id: ThemeId;
  name: string;
  desc: string;
  dark: boolean;
  /** Ambient multi-radial stage backdrop */
  stageBg: string;
  stageGradient: string;
  /** Floating island glass surface (topbar, inspector, sidebar) */
  glass: string;
  glassStrong: string;
  glassBorder: string;
  glassShadow: string;
  /** Inner card & control surfaces */
  cardBg: string;
  cardBorder: string;
  inputBg: string;
  segTrack: string;
  segActive: string;
  /** Text & semantic accents */
  bg: string;
  paper: string;
  canvas: string;
  ink: string;
  inkSoft: string;
  muted: string;
  edge: string;
  purple: string;
  purpleHover: string;
  purpleGrad: string;
  tint: string;
  wash: string;
  alert: string;
  alertBg: string;
  alertEdge: string;
  ok: string;
  okBg: string;
  okEdge: string;
  statusOk: string;
  statusWarn: string;
  toastBg: string;
  toastInk: string;
  swatchGrad: string;
  inspectorWidth: number;
  cardPad: number;
  islandRadius: number;
  radius: number;
  controlRadius: number;
}

export const THEMES: Record<ThemeId, ThemePalette> = {
  apple: {
    id: "apple",
    name: "57色 · 薰衣草",
    desc: "苹果液态玻璃 · 柔和色环",
    dark: false,
    stageBg: "#EFEFF9",
    stageGradient:
      "radial-gradient(circle at 16% 18%, rgba(169, 190, 217, 0.56), transparent 44%), "
      + "radial-gradient(circle at 84% 20%, rgba(223, 180, 202, 0.48), transparent 46%), "
      + "radial-gradient(circle at 72% 84%, rgba(172, 198, 173, 0.42), transparent 48%), "
      + "radial-gradient(circle at 26% 80%, rgba(237, 206, 156, 0.38), transparent 46%), "
      + "linear-gradient(135deg, #F3F2FA 0%, #ECEBF8 100%)",
    glass: "rgba(255, 255, 255, 0.52)",
    glassStrong: "rgba(255, 255, 255, 0.78)",
    glassBorder: "rgba(255, 255, 255, 0.84)",
    glassShadow: "0 12px 32px rgba(32, 28, 56, 0.08), inset 0 1px 0 rgba(255, 255, 255, 0.94)",
    cardBg: "rgba(255, 255, 255, 0.62)",
    cardBorder: "rgba(255, 255, 255, 0.82)",
    inputBg: "rgba(255, 255, 255, 0.60)",
    segTrack: "rgba(118, 118, 128, 0.11)",
    segActive: "#FFFFFF",
    bg: "#F3F2FA",
    paper: "#FFFFFF",
    canvas: "#F2F2F7",
    ink: "#1D1D1F",
    inkSoft: "#42424A",
    muted: "#6E6E73",
    edge: "rgba(60, 60, 67, 0.12)",
    purple: "#6858DC",
    purpleHover: "#5848CC",
    purpleGrad: "linear-gradient(180deg, #7667E8 0%, #5D4DD3 100%)",
    tint: "rgba(104, 88, 220, 0.13)",
    wash: "rgba(245, 245, 247, 0.72)",
    alert: "#925016",
    alertBg: "rgba(255, 246, 235, 0.92)",
    alertEdge: "rgba(243, 212, 176, 0.92)",
    ok: "#1E7A50",
    okBg: "rgba(236, 253, 243, 0.92)",
    okEdge: "rgba(30, 122, 80, 0.24)",
    statusOk: "#10B981",
    statusWarn: "#F59E0B",
    toastBg: "rgba(35, 32, 54, 0.94)",
    toastInk: "#FFFFFF",
    swatchGrad: "linear-gradient(135deg, #E2E9F5 0%, #F2DFEA 50%, #EAE7FA 100%)",
    inspectorWidth: 336,
    cardPad: 10,
    islandRadius: 18,
    radius: 14,
    controlRadius: 10,
  },
  sony: {
    id: "sony",
    name: "暗光 · 极简",
    desc: "暗室琉璃 · 高对比数据",
    dark: true,
    stageBg: "#0D0F15",
    stageGradient:
      "radial-gradient(circle at 20% 20%, rgba(56, 118, 214, 0.36), transparent 44%), "
      + "radial-gradient(circle at 82% 24%, rgba(124, 92, 230, 0.30), transparent 46%), "
      + "radial-gradient(circle at 60% 86%, rgba(44, 154, 168, 0.24), transparent 48%), "
      + "linear-gradient(135deg, #0D0F15 0%, #121520 100%)",
    glass: "rgba(24, 27, 38, 0.64)",
    glassStrong: "rgba(24, 27, 38, 0.88)",
    glassBorder: "rgba(255, 255, 255, 0.15)",
    glassShadow: "0 14px 36px rgba(0, 0, 0, 0.44), inset 0 1px 0 rgba(255, 255, 255, 0.16)",
    cardBg: "rgba(32, 36, 48, 0.62)",
    cardBorder: "rgba(255, 255, 255, 0.12)",
    inputBg: "rgba(16, 18, 26, 0.64)",
    segTrack: "rgba(255, 255, 255, 0.08)",
    segActive: "rgba(255, 255, 255, 0.16)",
    bg: "#0D0F15",
    paper: "#1B1D26",
    canvas: "#101218",
    ink: "#F2F4F8",
    inkSoft: "#C8CDD8",
    muted: "#8E95A8",
    edge: "rgba(255, 255, 255, 0.12)",
    purple: "#4D9FFF",
    purpleHover: "#3B8EF0",
    purpleGrad: "linear-gradient(180deg, #5AA6FF 0%, #3178E6 100%)",
    tint: "rgba(77, 159, 255, 0.20)",
    wash: "rgba(255, 255, 255, 0.06)",
    alert: "#FBBF24",
    alertBg: "rgba(146, 80, 22, 0.28)",
    alertEdge: "rgba(245, 158, 11, 0.42)",
    ok: "#34D399",
    okBg: "rgba(16, 185, 129, 0.20)",
    okEdge: "rgba(52, 211, 153, 0.34)",
    statusOk: "#34D399",
    statusWarn: "#FBBF24",
    toastBg: "rgba(242, 244, 248, 0.94)",
    toastInk: "#11131A",
    swatchGrad: "linear-gradient(135deg, #121828 0%, #1F2538 50%, #142530 100%)",
    inspectorWidth: 336,
    cardPad: 10,
    islandRadius: 16,
    radius: 12,
    controlRadius: 9,
  },
  muji: {
    id: "muji",
    name: "暖纸 · 画室",
    desc: "米白磨砂 · 柔和画册感",
    dark: false,
    stageBg: "#F7F1E7",
    stageGradient:
      "radial-gradient(circle at 18% 16%, rgba(237, 206, 156, 0.56), transparent 46%), "
      + "radial-gradient(circle at 82% 22%, rgba(226, 179, 158, 0.44), transparent 46%), "
      + "radial-gradient(circle at 65% 86%, rgba(182, 202, 174, 0.38), transparent 48%), "
      + "linear-gradient(135deg, #F7F1E7 0%, #F2EAE0 100%)",
    glass: "rgba(255, 251, 245, 0.60)",
    glassStrong: "rgba(255, 250, 242, 0.86)",
    glassBorder: "rgba(255, 252, 246, 0.88)",
    glassShadow: "0 12px 32px rgba(72, 54, 38, 0.08), inset 0 1px 0 rgba(255, 255, 255, 0.94)",
    cardBg: "rgba(255, 252, 247, 0.68)",
    cardBorder: "rgba(92, 74, 56, 0.13)",
    inputBg: "rgba(255, 252, 247, 0.68)",
    segTrack: "rgba(92, 74, 56, 0.09)",
    segActive: "#FFFDF9",
    bg: "#F7F1E7",
    paper: "#FFFDF9",
    canvas: "#F3ECE1",
    ink: "#2C2620",
    inkSoft: "#594F45",
    muted: "#877B6E",
    edge: "rgba(92, 74, 56, 0.14)",
    purple: "#C65D3B",
    purpleHover: "#B14E2E",
    purpleGrad: "linear-gradient(180deg, #D56E4C 0%, #B74F2E 100%)",
    tint: "rgba(198, 93, 59, 0.14)",
    wash: "rgba(247, 242, 234, 0.78)",
    alert: "#9A3412",
    alertBg: "rgba(255, 245, 235, 0.92)",
    alertEdge: "rgba(240, 196, 160, 0.90)",
    ok: "#2B7A54",
    okBg: "rgba(236, 250, 242, 0.92)",
    okEdge: "rgba(43, 122, 84, 0.26)",
    statusOk: "#2B7A54",
    statusWarn: "#D97706",
    toastBg: "rgba(44, 38, 32, 0.94)",
    toastInk: "#FFFDF9",
    swatchGrad: "linear-gradient(135deg, #F6EAD6 0%, #F1DDD3 50%, #EAECE2 100%)",
    inspectorWidth: 340,
    cardPad: 11,
    islandRadius: 18,
    radius: 16,
    controlRadius: 11,
  },
  linear: {
    id: "linear",
    name: "冰灰 · 高密",
    desc: "冷灰高密度 · 极客效率流",
    dark: false,
    stageBg: "#EEF2F8",
    stageGradient:
      "radial-gradient(circle at 14% 14%, rgba(147, 197, 253, 0.44), transparent 44%), "
      + "radial-gradient(circle at 86% 24%, rgba(196, 181, 253, 0.36), transparent 46%), "
      + "radial-gradient(circle at 55% 90%, rgba(165, 243, 252, 0.34), transparent 48%), "
      + "linear-gradient(135deg, #EEF2F8 0%, #E7ECF5 100%)",
    glass: "rgba(249, 251, 255, 0.62)",
    glassStrong: "rgba(249, 251, 255, 0.88)",
    glassBorder: "rgba(255, 255, 255, 0.86)",
    glassShadow: "0 10px 28px rgba(17, 24, 39, 0.08), inset 0 1px 0 rgba(255, 255, 255, 0.92)",
    cardBg: "rgba(255, 255, 255, 0.68)",
    cardBorder: "rgba(17, 24, 39, 0.09)",
    inputBg: "rgba(255, 255, 255, 0.72)",
    segTrack: "rgba(17, 24, 39, 0.07)",
    segActive: "#FFFFFF",
    bg: "#EEF2F8",
    paper: "#FFFFFF",
    canvas: "#EDF0F6",
    ink: "#111827",
    inkSoft: "#374151",
    muted: "#6B7280",
    edge: "rgba(17, 24, 39, 0.10)",
    purple: "#3B5BFF",
    purpleHover: "#2C4AE8",
    purpleGrad: "linear-gradient(180deg, #4B69FF 0%, #2F4CE6 100%)",
    tint: "rgba(59, 91, 255, 0.12)",
    wash: "rgba(243, 245, 249, 0.82)",
    alert: "#B45309",
    alertBg: "rgba(255, 247, 237, 0.94)",
    alertEdge: "rgba(253, 186, 116, 0.85)",
    ok: "#15803D",
    okBg: "rgba(240, 253, 244, 0.94)",
    okEdge: "rgba(21, 128, 61, 0.24)",
    statusOk: "#16A34A",
    statusWarn: "#D97706",
    toastBg: "rgba(17, 24, 39, 0.94)",
    toastInk: "#FFFFFF",
    swatchGrad: "linear-gradient(135deg, #E3EEFC 0%, #ECE8FB 50%, #E2F4F8 100%)",
    inspectorWidth: 316,
    cardPad: 9,
    islandRadius: 14,
    radius: 10,
    controlRadius: 8,
  },
};

export const colors = {
  ink: "#1D1D1F", muted: "#6E6E73", edge: "rgba(60, 60, 67, 0.12)", paper: "#FFFFFF",
  purple: "#6858DC", tint: "rgba(104, 88, 220, 0.13)", wash: "#F5F5F7", alert: "#925016",
};

export function glassIslandStyle(t: ThemePalette, radius = t.islandRadius, flat = false): ViewStyle {
  return {
    // Overlapping backdrop filters expand a thumb's dirty region across the window.
    backgroundColor: flat ? t.glassStrong : t.glass,
    backdropFilter: flat ? undefined : "blur(36px)",
    glassEffect: flat ? undefined : "regular",
    borderWidth: 1,
    borderColor: t.glassBorder,
    borderRadius: radius,
    boxShadow: t.glassShadow,
  };
}

export function pageTitleStyle(t: ThemePalette) {
  return { fontSize: 15, fontWeight: 600 as const, color: t.ink };
}

export function sectionTitleStyle(t: ThemePalette) {
  return { fontSize: 13, fontWeight: 600 as const, color: t.ink };
}

export function mutedTextStyle(t: ThemePalette) {
  return { fontSize: 11.5, color: t.muted };
}

export function inputFieldStyle(t: ThemePalette, multiline = false) {
  return {
    ...(multiline ? { paddingVertical: 8 } : { height: 32 }),
    paddingHorizontal: 10,
    borderRadius: t.controlRadius,
    borderWidth: 1,
    borderColor: t.edge,
    backgroundColor: t.inputBg,
    fontSize: 12.5,
    color: t.ink,
  };
}

export function panelStyle(t: ThemePalette = THEMES.apple): ViewStyle {
  return {
    backgroundColor: t.cardBg,
    borderWidth: 1,
    borderColor: t.cardBorder,
    borderRadius: t.radius,
    padding: t.cardPad,
    gap: 8,
    boxShadow: t.dark
      ? "0 4px 14px rgba(0, 0, 0, 0.24)"
      : "0 3px 12px rgba(28, 24, 52, 0.045)",
  };
}

export const panel = panelStyle(THEMES.apple);
export const row = { flexDirection: "row", alignItems: "center", gap: 6 } as const;
export const caption = { fontSize: 12, color: colors.muted };
export const heading = { fontSize: 13, fontWeight: 600, color: colors.ink };

export function hintTooltip(text: string, t: ThemePalette = THEMES.apple) {
  return (
    <Tooltip
      style={{
        backgroundColor: t.toastBg,
        paddingHorizontal: 8,
        paddingVertical: 4,
        borderRadius: Math.max(6, t.controlRadius - 2),
        boxShadow: "0 4px 12px rgba(0, 0, 0, 0.20)",
      }}
    >
      <Text style={{ fontSize: 11.5, color: t.toastInk }}>{text}</Text>
    </Tooltip>
  );
}

export function StatusBadge(props: {
  theme: ThemePalette;
  label: string;
  tone?: "ok" | "alert" | "accent" | "neutral";
  dot?: boolean;
}) {
  const t = props.theme;
  const tone = props.tone ?? "neutral";
  const bg = tone === "ok" ? t.okBg : tone === "alert" ? t.alertBg : tone === "accent" ? t.tint : t.wash;
  const border = tone === "ok" ? t.okEdge : tone === "alert" ? t.alertEdge : tone === "accent" ? t.edge : t.edge;
  const fg = tone === "ok" ? t.ok : tone === "alert" ? t.alert : tone === "accent" ? t.purple : t.inkSoft;
  return (
    <View
      style={{
        flexDirection: "row",
        alignItems: "center",
        gap: 5,
        paddingHorizontal: 9,
        paddingVertical: 3,
        borderRadius: 999,
        backgroundColor: bg,
        borderWidth: 1,
        borderColor: border,
      }}
    >
      {props.dot ? (
        <View style={{ width: 6, height: 6, borderRadius: 99, backgroundColor: fg }} />
      ) : null}
      <Text style={{ fontSize: 11, fontWeight: 600, color: fg }}>{props.label}</Text>
    </View>
  );
}

export function ListItem(props: {
  theme: ThemePalette;
  label: string;
  accessibilityLabel?: string;
  selected?: boolean;
  disabled?: boolean;
  meta?: string;
  dotColor?: string;
  dotOpacity?: number;
  onPress: () => void;
}) {
  const t = props.theme;
  return (
    <Button
      accessibilityLabel={props.accessibilityLabel ?? props.label}
      selected={props.selected}
      disabled={props.disabled}
      onPress={props.onPress}
      style={{
        flexDirection: "row",
        alignItems: "center",
        justifyContent: "space-between",
        paddingHorizontal: 10,
        paddingVertical: 7,
        borderRadius: t.controlRadius,
        borderWidth: 1,
        borderColor: props.selected ? t.purple : "transparent",
        backgroundColor: props.selected ? t.tint : "transparent",
        gap: 8,
      }}
      hoverStyle={{ backgroundColor: props.selected ? t.tint : t.wash }}
      disabledStyle={{ opacity: 0.42 }}
    >
      <Text
        style={{
          flex: 1,
          fontSize: 12.5,
          fontWeight: props.selected ? 600 : 500,
          color: props.selected ? t.purple : t.ink,
        }}
      >
        {props.label}
      </Text>
      {props.meta ? (
        <Text style={{ fontSize: 11, color: props.selected ? t.purple : t.muted, fontVariant: ["tabular-nums"] }}>
          {props.meta}
        </Text>
      ) : null}
      {props.dotColor ? (
        <View
          style={{
            width: 7,
            height: 7,
            borderRadius: 99,
            backgroundColor: props.dotColor,
            opacity: props.dotOpacity ?? 1,
          }}
        />
      ) : null}
    </Button>
  );
}

export function TextField(props: {
  theme: ThemePalette;
  testID?: string;
  accessibilityLabel: string;
  value: string;
  placeholder?: string;
  multiline?: boolean;
  disabled?: boolean;
  readonly?: boolean;
  masked?: boolean;
  autoCorrect?: boolean;
  autoCapitalize?: "none" | "sentences" | "words" | "characters";
  selectTextOnFocus?: boolean;
  style?: ViewStyle;
  onChange: (event: { value: string }) => void;
  onSubmit?: () => void;
  onBlur?: () => void;
  onCompositionChange?: (event: { composing: boolean }) => void;
}) {
  return (
    <Input
      testID={props.testID}
      accessibilityLabel={props.accessibilityLabel}
      value={props.value}
      placeholder={props.placeholder}
      multiline={props.multiline}
      disabled={props.disabled}
      readonly={props.readonly}
      masked={props.masked}
      autoCorrect={props.autoCorrect}
      autoCapitalize={props.autoCapitalize}
      selectTextOnFocus={props.selectTextOnFocus}
      onChange={props.onChange}
      onSubmit={props.onSubmit}
      onBlur={props.onBlur}
      onCompositionChange={props.onCompositionChange}
      style={{ ...inputFieldStyle(props.theme, props.multiline), ...props.style }}
    />
  );
}

export function Action(props: {
  label: string;
  accessibilityLabel?: string;
  icon?: ImageAsset;
  selected?: boolean;
  primary?: boolean;
  bordered?: boolean;
  pill?: boolean;
  compact?: boolean;
  disabled?: boolean;
  theme?: ThemePalette;
  onPress: () => void;
}) {
  const t = props.theme ?? THEMES.apple;
  const h = props.compact ? 25 : 31;
  return (
    <Button
      accessibilityLabel={props.accessibilityLabel ?? props.label}
      tooltip={props.icon ? hintTooltip(props.label, t) : undefined}
      selected={props.selected}
      disabled={props.disabled}
      onPress={props.onPress}
      style={{
        height: h,
        minWidth: props.icon ? h : undefined,
        paddingHorizontal: props.icon ? 6 : props.compact ? 8 : 11,
        alignItems: "center",
        justifyContent: "center",
        borderRadius: props.pill ? 999 : props.compact ? Math.max(6, t.controlRadius - 2) : t.controlRadius,
        borderWidth: 1,
        borderColor: props.primary
          ? "transparent"
          : props.selected
            ? t.purple
            : props.bordered
              ? t.edge
              : "transparent",
        backgroundColor: props.primary
          ? t.purple
          : props.bordered
            ? t.cardBg
            : "transparent",
        backgroundImage: props.primary ? t.purpleGrad : undefined,
      }}
      selectedStyle={{
        backgroundColor: props.primary ? t.purple : t.tint,
        borderColor: props.primary ? "transparent" : t.purple,
      }}
      focusVisibleStyle={{ borderColor: t.purple }}
      hoverStyle={{ backgroundColor: props.primary ? t.purpleHover : t.wash }}
      disabledStyle={{ opacity: 0.42 }}
    >
      {props.icon ? (
        <Image src={props.icon} style={{ width: 16, height: 16 }} />
      ) : (
        <Text
          style={{
            fontSize: props.compact ? 11.5 : 12.5,
            fontWeight: props.primary || props.selected ? 600 : 500,
            color: props.primary ? "#FFFFFF" : props.selected ? t.purple : t.inkSoft,
          }}
        >
          {props.label}
        </Text>
      )}
    </Button>
  );
}

export function Segmented<T extends string>(props: {
  theme: ThemePalette;
  value: T;
  items: { id: T; label: string; accessibilityLabel?: string; badge?: number; disabled?: boolean }[];
  pill?: boolean;
  onChange: (value: T) => void;
}) {
  const t = props.theme;
  return (
    <View
      style={{
        flexDirection: "row",
        alignItems: "center",
        backgroundColor: t.segTrack,
        padding: 3,
        borderRadius: props.pill ? 999 : 11,
        gap: 2,
      }}
    >
      {props.items.map(item => {
        const active = props.value === item.id;
        return (
          <Button
            accessibilityLabel={item.accessibilityLabel ?? item.label}
            selected={active}
            disabled={item.disabled}
            onPress={() => props.onChange(item.id)}
            style={{
              flex: props.pill ? undefined : 1,
              height: 27,
              paddingHorizontal: props.pill ? 13 : 6,
              borderRadius: props.pill ? 999 : 8,
              alignItems: "center",
              justifyContent: "center",
              flexDirection: "row",
              gap: 4,
              backgroundColor: active ? t.segActive : "transparent",
              boxShadow: active
                ? t.dark
                  ? "0 1px 4px rgba(0,0,0,0.35)"
                  : "0 1.5px 4px rgba(0,0,0,0.09)"
                : undefined,
            }}
            hoverStyle={{ backgroundColor: active ? t.segActive : t.wash }}
            disabledStyle={{ opacity: 0.4 }}
          >
            <Text
              style={{
                fontSize: 12,
                fontWeight: active ? 600 : 500,
                color: active ? (t.dark ? "#FFFFFF" : props.pill ? t.purple : t.ink) : t.muted,
              }}
            >
              {item.label}
            </Text>
            {item.badge && item.badge > 0 ? (
              <View
                style={{
                  minWidth: 15,
                  height: 15,
                  paddingHorizontal: 4,
                  borderRadius: 999,
                  backgroundColor: t.tint,
                  alignItems: "center",
                  justifyContent: "center",
                }}
              >
                <Text style={{ fontSize: 10, fontWeight: 700, color: t.purple }}>{String(item.badge)}</Text>
              </View>
            ) : null}
          </Button>
        );
      })}
    </View>
  );
}

export function IosSwitch(props: {
  theme: ThemePalette;
  checked: boolean;
  label: string;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
}) {
  const t = props.theme;
  return (
    <Switch
      checked={props.checked}
      disabled={props.disabled}
      accessibilityLabel={props.label}
      onChange={({ checked }) => props.onChange(checked)}
      trackStyle={{
        width: 38,
        height: 22,
        borderRadius: 999,
        padding: 2,
        justifyContent: "center",
        backgroundColor: props.checked ? t.purple : "rgba(120, 120, 128, 0.28)",
      }}
      thumbStyle={{
        width: 18,
        height: 18,
        borderRadius: 999,
        backgroundColor: "#FFFFFF",
        transform: [{ translateX: props.checked ? 16 : 0 }],
        boxShadow: "0 1.5px 4px rgba(0,0,0,0.22)",
      }}
    />
  );
}

/** Apple Control-Center thick capsule scrubber slider */
export function CapsuleSlider(props: {
  theme: ThemePalette;
  label: string;
  accessibilityLabel?: string;
  valueText: string;
  value: number;
  min: number;
  max: number;
  step: number;
  height?: number;
  disabled?: boolean;
  onChange: (value: number) => void;
  onChangeEnd?: (value: number) => void;
}) {
  const t = props.theme;
  const h = props.height ?? 34;
  // Updating a number should only edit the text, not remount its badge.
  const hasValue = computed(() => !!props.valueText);
  return (
    <View
      style={{
        position: "relative",
        height: h,
        borderRadius: h >= 44 ? 17 : 12,
        backgroundColor: t.dark ? "rgba(255,255,255,0.09)" : "rgba(118,118,128,0.13)",
        borderWidth: 1,
        borderColor: t.dark ? "rgba(255,255,255,0.14)" : "rgba(255,255,255,0.72)",
        overflow: "hidden",
        justifyContent: "center",
        opacity: props.disabled ? 0.45 : 1,
      }}
    >
      <Slider
        value={props.value}
        min={props.min}
        max={props.max}
        step={props.step}
        disabled={props.disabled}
        accessibilityLabel={props.accessibilityLabel ?? props.label}
        onChange={({ value }) => {
          if (typeof value === "number") props.onChange(value);
        }}
        onChangeEnd={({ value }) => {
          if (typeof value === "number") props.onChangeEnd?.(value);
        }}
        style={{ width: "100%", height: h }}
        trackStyle={{ width: "100%", height: h, justifyContent: "center", paddingHorizontal: 4 }}
        indicatorStyle={{ width: "100%", height: h, borderRadius: h >= 44 ? 16 : 11, overflow: "visible" }}
        rangeStyle={{
          height: h,
          borderRadius: h >= 44 ? 16 : 11,
          backgroundColor: t.purple,
          backgroundImage: t.purpleGrad,
        }}
        thumbStyle={{
          width: 4,
          height: h >= 44 ? 22 : 16,
          borderRadius: 99,
          backgroundColor: "rgba(255,255,255,0.94)",
          boxShadow: "0 1px 4px rgba(0,0,0,0.24)",
        }}
      />
      {props.label || hasValue() ? (
        <View
          style={{
            position: "absolute",
            left: 8,
            right: 8,
            top: 0,
            bottom: 0,
            flexDirection: "row",
            alignItems: "center",
            justifyContent: "space-between",
            pointerEvents: "none",
          }}
        >
          {props.label ? (
            <View
              style={{
                paddingHorizontal: 7,
                paddingVertical: 2,
                borderRadius: 999,
                backgroundColor: t.dark ? "rgba(16,18,26,0.74)" : "rgba(255,255,255,0.82)",
              }}
            >
              <Text style={{ fontSize: 11, fontWeight: 600, color: t.ink }}>{props.label}</Text>
            </View>
          ) : (
            <View />
          )}
          {hasValue() ? (
            <View
              style={{
                minWidth: 30,
                alignItems: "center",
                paddingHorizontal: 7,
                paddingVertical: 2,
                borderRadius: 999,
                backgroundColor: t.dark ? "rgba(16,18,26,0.74)" : "rgba(255,255,255,0.82)",
              }}
            >
              <Text style={{ fontSize: 11, fontWeight: 600, color: t.ink, fontVariant: ["tabular-nums"] }}>
                {props.valueText}
              </Text>
            </View>
          ) : null}
        </View>
      ) : null}
    </View>
  );
}
