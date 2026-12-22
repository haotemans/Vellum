import { cleanup, computed, effect, Image, openUrl, Scroll, type ScrollRef, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { type Card, type Shelf, Studio } from "huige-native";
import { Action, glassIslandStyle, panelStyle, row, Segmented, THEMES, type ThemePalette } from "./ui";

export type Section = "illustration" | "comic" | "style" | "outputs" | "materials";

const CODEX_GUIDE_URL = "https://novelai.quicktagcloud.com/?c=artist_nai5_personal";

// Only immutable, bundled preset pages. Never retain searches or user assets.
const stylePages = new Map<string, Shelf>();
export function clearStyleCache() { stylePages.clear(); }

export function Catalog(props: {
  studio: Studio;
  section: Section;
  theme?: ThemePalette;
  selectSection: (section: Section) => void;
  preview: (item: Card) => void;
  applyStyle?: (prompt: string, title: string) => void;
  onNotify?: (message: string) => void;
}) {
  const assets = () => props.section === "outputs" || props.section === "materials";
  const isStyle = () => props.section === "style";
  const styleFilter = signal<"all" | "v5" | "v45">("v5");
  const search = signal("");
  const offset = signal(0);
  const galleryPage = signal<Shelf | null>(null);
  const galleryMessage = signal("");
  const refresh = signal(0);
  let loadedRefresh=0;
  let results: ScrollRef | undefined;
  const settledQuery = signal("");
  const reset = () => { search.set(""); offset.set(0); };

  // Release JS heap references to Base64 PNG thumbnail data URIs on unmount.
  cleanup(() => { galleryPage.set(null); });

  effect(() => { void props.section; reset(); });
  effect(() => {
    if (!isStyle()) return;
    const query = search();
    if (!query) return;
    const timer = setTimeout(() => settledQuery.set(query), 70);
    return () => clearTimeout(timer);
  });

  const styleResult = computed(() => {
    if (!isStyle()) return null;
    const query = search();
    if (query && query !== settledQuery()) return { data: null, message: "" };
    const filter = styleFilter();
    const section = filter === "v5" ? "style_v5" : filter === "v45" ? "style_v45" : "style";
    const start = offset();
    refresh();
    try {
      const key = section + ":" + start;
      const cached = !query && stylePages.get(key);
      const data = cached || Studio.stylePage(section, query, start);
      if (!query && !cached && data.cards.length) stylePages.set(key, data);
      return { data, message: data.cards.length ? "" : "没有匹配的内容" };
    } catch {
      return { data: null, message: "读取风格失败，请刷新重试" };
    }
  });
  const page = () => isStyle() ? styleResult()?.data : galleryPage();
  const message = () => isStyle() ? styleResult()?.message : galleryMessage();
  effect(() => {
    if (styleResult()?.data) results?.scrollTo({ y: 0, animated: false });
  });

  effect(() => {
    const section = props.section;
    if (section === "style") return;
    const query = search();
    const start = offset();
    const generation=refresh();

    let active = true;
    galleryPage.set(null);
    galleryMessage.set("读取中…");
    const timer = setTimeout(() => {
      void props.studio.shelf(section, query, start,generation!==loadedRefresh).then(data => {
        if (!active) return;
        loadedRefresh=generation;
        galleryPage.set(data);
        results?.scrollTo({y:0,animated:false});
        galleryMessage.set(
          data.cards.length ? "" : query ? "没有匹配的内容" : section === "comic" ? "还没有分镜" : "还没有图片",
        );
      }).catch(() => { if (active) galleryMessage.set("读取失败，原文件未改动"); });
    }, query ? 70 : 0);
    return () => { active = false; clearTimeout(timer); };
  });

  const t = props.theme ?? THEMES.apple;
  return (
    <View style={{ ...glassIslandStyle(t, 18, isStyle()), flex: 1, margin: 10, padding: 14, gap: 12 }}>
      <View style={{ ...row, justifyContent: "space-between", flexWrap: "wrap" }}>
        {assets() ? (
          <View style={{ width: 210 }}>
            <Segmented
              theme={t}
              value={props.section === "materials" ? "materials" : "outputs"}
              items={[
                { id: "outputs", label: "生成出图" },
                { id: "materials", label: "参考素材" },
              ]}
              onChange={v => props.selectSection(v)}
            />
          </View>
        ) : isStyle() ? (
          <View style={{ ...row, gap: 8 }}>
            <Text style={{ fontSize: 15, fontWeight: 600, color: t.ink }}>风格实验室</Text>
            <View style={{ width: 240 }}>
              <Segmented
                theme={t}
                value={styleFilter()}
                items={[
                  { id: "all", label: "全部" },
                  { id: "v5", label: "NovelAI 5" },
                  { id: "v45", label: "NovelAI 4.5" },
                ]}
                onChange={v => { styleFilter.set(v); offset.set(0); }}
              />
            </View>
          </View>
        ) : (
          <Text style={{ fontSize: 15, fontWeight: 600, color: t.ink }}>分镜备注</Text>
        )}
        <View style={{ ...row, flex: 1, maxWidth: 320 }}>
          <Input
            accessibilityLabel="筛选"
            placeholder={assets() ? "搜索文件名或标签…" : "筛选画师串风格…"}
            value={search()}
            style={{
              flex: 1,
              height: 32,
              paddingHorizontal: 10,
              backgroundColor: t.inputBg,
              borderWidth: 1,
              borderColor: t.edge,
              borderRadius: 9,
              color: t.ink,
              fontSize: 12.5,
            }}
            onChange={({ value }) => { search.set(value); offset.set(0); }}
          />
          <Action theme={t} bordered label="刷新" onPress={() => {
            if (isStyle()) stylePages.clear();
            refresh.update(n => n + 1);
          }} />
        </View>
      </View>

      {isStyle() ? (
        <View
          style={{
            ...row,
            justifyContent: "space-between",
            paddingHorizontal: 10,
            paddingVertical: 7,
            borderRadius: 11,
            backgroundColor: t.tint,
            borderWidth: 1,
            borderColor: t.edge,
          }}
        >
          <Text style={{ fontSize: 11.5, color: t.inkSoft, flex: 1 }}>
            已内置 164 组去重画师串（129 组 NAI 5 · 35 组 NAI 4.5，含法典图鉴精选）
          </Text>
          <Action
            theme={t}
            compact
            bordered
            label="法典图鉴索引 ↗"
            onPress={() => {
              void openUrl(CODEX_GUIDE_URL).catch(() => {
                props.onNotify?.("无法打开浏览器，请手动访问 novelai.quicktagcloud.com");
              });
            }}
          />
        </View>
      ) : null}

      <Scroll ref={ref => { results = ref; }} style={{ flex: 1 }} contentStyle={{ gap: 10, paddingBottom: 6 }}>
        {message() ? <Text style={{ fontSize: 12.5, color: t.muted }}>{message()}</Text> : null}
        <View
          style={{
            display: "grid",
            gridTemplateColumns: assets() ? "repeat(3, minmax(0, 1fr))" : "repeat(2, minmax(0, 1fr))",
            gap: 10,
          }}
        >
          {page()?.cards.map(item => (
            <View style={{ ...panelStyle(t), gap: 8 }}>
              {item.thumbnail ? (
                <View
                  style={{
                    height: 128,
                    borderRadius: 9,
                    overflow: "hidden",
                    backgroundColor: t.wash,
                    alignItems: "center",
                    justifyContent: "center",
                  }}
                >
                  <Image src={item.thumbnail} style={{ width: "100%", height: "100%", objectFit: "contain" }} />
                </View>
              ) : null}
              <Text style={{ fontSize: 12.5, fontWeight: 600, color: t.ink }}>{item.title}</Text>
              <Text
                style={{
                  userSelect: "text",
                  color: t.inkSoft,
                  fontSize: 11.5,
                  lineHeight: 17,
                  backgroundColor: props.section === "style" ? t.wash : "transparent",
                  padding: props.section === "style" ? 8 : 0,
                  borderRadius: 8,
                }}
              >
                {item.detail || "未写备注"}
              </Text>
              <View style={{ ...row, justifyContent: "flex-end" }}>
                {(item.thumbnail || item.assetId) ? (
                  <Action theme={t} compact primary label="在插画中打开" onPress={() => props.preview(item)} />
                ) : null}
                {props.section === "style" && item.detail && props.applyStyle ? (
                  <Action
                    theme={t}
                    compact
                    primary
                    label="套用到插画"
                    onPress={() => props.applyStyle!(item.detail, item.title)}
                  />
                ) : null}
              </View>
            </View>
          ))}
        </View>
      </Scroll>

      <View style={row}>
        <Text style={{ fontSize: 12, color: t.muted, flex: 1 }}>
          {page()?.skipped ? "无法读取 " + page()!.skipped + " 项" : ""}
        </Text>
        <Action theme={t} bordered compact label="上一页" disabled={!offset()} onPress={() => offset.update(n => Math.max(0, n - 12))} />
        <Text style={{ fontSize: 12, color: t.muted, fontVariant: ["tabular-nums"] }}>{String(1 + offset() / 12)}</Text>
        <Action theme={t} bordered compact label="下一页" disabled={!page()?.more} onPress={() => offset.update(n => n + 12)} />
      </View>
    </View>
  );
}
