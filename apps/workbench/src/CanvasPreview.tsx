import { computed, createAnimatedValue, effect, Image, PanResponder, signal, Text, View } from "nsh";
import type { JSX } from "nsh/jsx-runtime";
import type { CanvasOriginal, Studio } from "huige-native";
import { Action, type ThemePalette } from "./ui";

type Size = { width: number; height: number };
type Point = { x: number; y: number };
const center = { x: 0, y: 0 };

// Keep a stable native decode target across zoom and resize, even for panoramas.
export function decodeSize(image: Size): Size {
  const { width, height } = image;
  const factor = Math.min(1, 8192 / Math.max(width, height), Math.sqrt(16777216 / (width * height)));
  return { width: Math.max(1, Math.floor(width * factor)), height: Math.max(1, Math.floor(height * factor)) };
}

export function placement(view: Size, image: Size, percent: number, pan: Point, ratio = 1, anchor = center) {
  const scale = Math.min(view.width / image.width, view.height / image.height) * percent / 100;
  function axis(offset: number, focus: number, extent: number) {
    if (extent <= 0) return 0;
    const limit = extent / 2;
    return Math.max(-limit, Math.min(limit, focus + (offset - focus) * ratio));
  }
  return {
    scale,
    x: axis(pan.x, anchor.x, image.width * scale - view.width),
    y: axis(pan.y, anchor.y, image.height * scale - view.height),
  };
}

export function createCanvasPreview(studio: Studio, selected: () => string | null | undefined) {
  const percent = signal(100);
  const enlarged = computed(() => percent() > 100);
  const source = signal<CanvasOriginal | null>(null);
  const failed = signal(false);
  const retry = signal(0);
  const scale = createAnimatedValue(1), x = createAnimatedValue(0), y = createAnimatedValue(0);
  let view: Size = { width: 0, height: 0 };
  let image: Size | null = null;
  let pan = center, start = center;
  let zoom = 100;

  function update(next: number, anchor = center, animate = false) {
    const previous = zoom;
    zoom = Math.max(25, Math.min(800, next));
    percent.set(Math.round(zoom));
    if (!image || !view.width || !view.height) return;
    const p = placement(view, image, zoom, pan, zoom / previous, anchor);
    pan = p;
    for (const [value, target] of [[scale, p.scale], [x, p.x], [y, p.y]] as const) {
      if (animate) void value.timing(target, { duration: 95 });
      else value.set(target);
    }
  }

  effect(() => {
    const id = selected();
    retry();
    image = null;
    pan = center;
    update(100);
    source.set(null);
    failed.set(false);
    if (!id) return;
    let active = true;
    void studio.canvasOriginal(id).then(original => {
      if (!active) return;
      image = decodeSize(original);
      update(zoom);
      source.set(original);
    }).catch(() => { if (active) failed.set(true); });
    return () => { active = false; };
  });

  const drag = PanResponder.create({
    onStartShouldSetPanResponder: () => zoom > 100,
    onPanResponderGrant: () => { start = pan; },
    onPanResponderMove: (_, s) => {
      pan = { x: start.x + s.dx, y: start.y + s.dy };
      update(zoom);
    },
  });
  function magnify(factor: number, point: Point) {
    update(zoom * factor, { x: point.x - view.width / 2, y: point.y - view.height / 2 });
  }

  return {
    percent,
    step: (delta: number) => update(Math.round(zoom) + delta, center, true),
    fit: () => update(100, center, true),
    render(t: ThemePalette, title: string, reference?: { dragValue?: string; dragPreview?: JSX.Element }) {
      const original = source();
      if (failed()) return <View style={{ gap: 8, alignItems: "center" }}>
        <Text style={{ color: t.muted }}>无法读取原图</Text>
        <Action theme={t} bordered label="重新加载" onPress={() => retry.update(n => n + 1)} />
      </View>;
      return <View testID="output-preview" {...(reference && !enlarged() ? reference : drag.panHandlers)}
        onLayout={({ bounds }) => { view = bounds.size; update(zoom); }}
        onWheel={({ delta, deltaMode, position }) =>
          magnify(Math.exp(-delta.y * (deltaMode === "lines" ? 0.045 : 0.002)), position)}
        onPinch={({ delta, position }) => magnify(1 + delta, position)}
        style={{ flex: 1, minHeight: 0, width: "100%", alignItems: "center", justifyContent: "center", overflow: "hidden" }}>
        {original && image ? <Image src={original.uri} fadeDuration={0} accessibilityLabel={title}
          onError={() => { if (source() === original) failed.set(true); }}
          style={{ ...image, flexShrink: 0, objectFit: "contain",
            transform: [{ translateX: x }, { translateY: y }, { scale }] }} />
          : <Text style={{ color: t.muted }}>正在读取原图…</Text>}
      </View>;
    },
  };
}
