import { cleanup, computed, Image, PanResponder, Scroll, signal, Text, View } from "nsh";
import { Button, Input } from "nsh/base";
import type { Studio, Card, ImageApiView } from "huige-native";
import { Action, CapsuleSlider, glassIslandStyle, row, Segmented, type ThemePalette } from "./ui";

type Layer = {
  id: string;
  name: string;
  x: number;
  y: number;
  scale: number;
  opacity: number;
  visible: boolean;
  locked: boolean;
};
type Doc = {
  version: number;
  width: number;
  height: number;
  layers: Layer[];
  selected: number;
  parent: number | null;
  redo: number[];
  original: string;
};
type Props = {
  studio: Studio;
  theme: ThemePalette;
  config?: ImageApiView;
  initial?: string;
  back: () => void;
  busy: (b: boolean) => void;
  token: () => string;
  settings: () => void;
};
export function Banana(props: Props) {
  const t = props.theme,
    studio = props.studio;
  const head = signal<Doc | null>(null),
    index = signal(0),
    versions = signal<number[]>([]);
  const picked = () => head()?.layers[index()];
  const locked = () => !picked() || picked()!.locked || busy();
  const cards = signal<Card[]>([]),
    tab = signal<"outputs" | "materials" | "versions">("materials"),
    offset = signal(0),
    more = signal(false);
  const busy = signal(false),
    note = signal(""),
    prompt = signal(""),
    original = signal(false),
    refs = signal<Card[]>([]);
  const previews = signal<Record<string, string>>({}),
    draft = signal<Layer | null>(null);
  const stage = signal({ width: 1, height: 1 }),
    confirm = signal<"split" | "edit" | null>(null);
  const rename = signal(""),
    mode = signal<"add" | "replace" | "ref" | "start">("add");
  let checked: string[] = [];
  let disposed = false,
    tick = 0,
    page = 0,
    epoch = 0;
  const sm = { fontSize: 11.5, color: t.muted },
    ink = { fontSize: 13, color: t.ink, fontWeight: 600 as const };
  const call = (action: string, payload: object = {}) =>
    studio.layerCommand(JSON.stringify({ action, ...payload }));
  const selected = () => ({ version: head()?.version, index: index() });
  function choose(i: number) {
    index.set(i);
    draft.set(null);
    original.set(false);
    confirm.set(null);
    rename.set(head()?.layers[i]?.name ?? "");
  }
  async function display(doc: Doc) {
    if (disposed) return;
    head.set(doc);
    choose(doc.selected);
    const e = ++epoch,
      cache = previews(),
      next: Record<string, string> = {};
    for (const id of new Set([doc.original, ...doc.layers.map((l) => l.id)])) {
      if (!id) continue;
      if (disposed || epoch !== e) return;
      next[id] = cache[id] ?? (await call("preview", { id }));
    }
    if (!disposed && epoch === e) previews.set(next);
  }
  async function read() {
    const r = JSON.parse(await call("head")) as { doc: Doc; versions: number[] };
    if (!disposed) {
      versions.set(r.versions);
      await display(r.doc);
    }
  }
  async function shelf() {
    const p = ++page;
    cards.set([]);
    more.set(false);
    if (tab() === "versions") return;
    try {
      const s = await studio.shelf(tab(), "", offset(), true);
      if (!disposed && p === page) {
        cards.set(s.cards.filter((c) => !!c.assetId));
        more.set(s.more);
      }
    } catch (e) {
      if (!disposed) note.set(String(e));
    }
  }
  async function run(task: () => Promise<void>) {
    if (disposed || busy()) return;
    busy.set(true);
    props.busy(true);
    note.set("");
    try {
      await task();
    } catch (e) {
      if (!disposed) {
        note.set(String(e));
        try {
          await read();
        } catch {}
      }
    } finally {
      if (!disposed) {
        busy.set(false);
        props.busy(false);
        draft.set(null);
      }
    }
  }
  async function apply(edit: object) {
    const doc = JSON.parse(await call("apply", { ...selected(), edit })) as Doc;
    await display(doc);
  }
  const edit = (op: string, args: object = {}) =>
    void run(async () => {
      await apply({ op, ...args });
      if (op === "save") {
        await read();
        tab.set("versions");
        await shelf();
      }
    });
  const add = (id: string) => apply({ op: head()?.layers.length ? "add" : "start", id });
  function use(c: Card) {
    if (busy() || !c.assetId) return;
    if (mode() === "ref") {
      if (refs().length >= 13 || refs().some((r) => r.assetId === c.assetId)) {
        note.set("参考图已添加或数量达到上限");
        return;
      }
      refs.set([...refs(), c]);
      confirm.set(null);
    } else if (mode() === "start") edit("start", { id: c.assetId });
    else if (mode() === "replace" && picked()) edit("replace", { id: c.assetId });
    else void run(() => add(c.assetId!));
  }
  function drop(uris: string[], reference: boolean) {
    void run(async () => {
      for (const uri of uris) {
        if (disposed) return;
        const c = await studio.importReference(uri);
        if (!c.assetId) continue;
        if (reference) {
          if (refs().length < 13) refs.set([...refs(), c]);
          confirm.set(null);
        } else await add(c.assetId);
      }
      tab.set("materials");
      offset.set(0);
      await shelf();
    });
  }
  async function poll() {
    try {
      if (!busy() && !draft() && head()) {
        const v = Number(await call("version"));
        if (!disposed && !busy() && !draft() && v > head()!.version) {
          await run(async () => {
            await read();
            note.set("其他端已更新图层，请核对当前选择");
          });
        }
      }
    } catch (e) {
      if (!disposed) note.set(String(e));
    } finally {
      if (!disposed) tick = setTimeout(() => void poll(), 1200);
    }
  }
  cleanup(() => {
    disposed = true;
    clearTimeout(tick);
    props.busy(false);
  });
  void run(async () => {
    await read();
    if (!head()?.layers.length && props.initial) await add(props.initial);
    await shelf();
  }).then(poll);
  const view = () => draft() ?? picked();
  const fit = computed(() =>
    Math.min(stage().width / (head()?.width || 1), stage().height / (head()?.height || 1)),
  );
  function adjust(changes: Partial<Layer>) {
    if (!locked()) draft.set({ ...view()!, ...changes });
  }
  function commit() {
    const l = draft();
    if (!l || locked()) return;
    const { x, y, scale, opacity } = l;
    edit("transform", { x, y, scale, opacity });
  }
  const clamp = (n: number, m: number) => Math.max(-m, Math.min(m, Math.round(n)));
  const pan = PanResponder.create({
    onStartShouldSetPanResponder: () => !locked() && !original(),
    onPanResponderMove: (_, s) => {
      const l = picked(),
        d = head(),
        f = fit();
      if (l && d && f > 0) adjust({ x: clamp(l.x + s.dx / f, d.width), y: clamp(l.y + s.dy / f, d.height) });
    },
    onPanResponderRelease: commit,
    onPanResponderTerminate: () => draft.set(null),
  });
  function send(action: "split" | "edit") {
    if (locked() || !props.config?.configured) return;
    if (confirm() !== action) {
      const ids = [picked()!.id, ...(action === "split" ? [] : refs().map((c) => c.assetId!))];
      void run(async () => {
        checked = await studio.imageInputVersions(ids);
        confirm.set(action);
      });
      return;
    }
    const cfg = props.config;
    const raw = JSON.stringify({
      ...selected(),
      action,
      hashes: checked,
      prompt: prompt(),
      refs: action === "split" ? [] : refs().map((c) => c.assetId),
      token: props.token(),
      amount: cfg.maxCost,
      relay: cfg.baseUrl || undefined,
    });
    confirm.set(null);
    void run(async () => {
      note.set("正在请求 Banana 3，请勿重复提交…");
      const doc = JSON.parse(await studio.layerGenerate(raw)) as Doc;
      await display(doc);
      await shelf();
      note.set("已保留原图，可撤销本次修改。实际费用待核对。");
    });
  }
  function output(only: boolean) {
    void run(async () => {
      const path = await call("export", { ...selected(), only });
      note.set("已保存到素材库 · " + path);
      tab.set("materials");
      offset.set(0);
      await shelf();
    });
  }
  function canvas() {
    const d = head();
    if (!d?.layers.length)
      return (
        <View style={{ alignItems: "center", gap: 8 }}>
          <Text style={ink}>拖入一张或多张图片</Text>
          <Text style={sm}>第一张作为底图，其余依次叠加</Text>
        </View>
      );
    const f = fit(),
      w = d.width * f,
      h = d.height * f;
    return (
      <View
        testID="layer-canvas"
        {...pan.panHandlers}
        style={{ width: w, height: h, overflow: "hidden", backgroundColor: t.inputBg }}
      >
        {() =>
          original() ? (
            previews()[d.original] ? (
              <Image src={previews()[d.original]} style={{ width: w, height: h, objectFit: "contain" }} />
            ) : null
          ) : (
            d.layers.map((l, i) => {
              const src = previews()[l.id];
              if (!l.visible || !src) return null;
              const v = () => (i === index() ? (view() ?? l) : l);
              return (
                <Image
                  src={src}
                  accessibilityLabel={l.name}
                  style={{
                    position: "absolute",
                    objectFit: "contain",
                    width: (w * v().scale) / 100,
                    height: (h * v().scale) / 100,
                    left: v().x * f + (w * (100 - v().scale)) / 200,
                    top: v().y * f + (h * (100 - v().scale)) / 200,
                    opacity: v().opacity / 100,
                  }}
                />
              );
            })
          )
        }
      </View>
    );
  }
  function sliders() {
    const l = picked();
    if (!l) return null;
    return (
      <View style={{ gap: 7 }}>
        <View style={row}>
          <Input
            accessibilityLabel="图层名称"
            value={rename()}
            onChange={({ value }) => rename.set(value)}
            style={{ flex: 1, fontSize: 12, color: t.ink }}
          />
          <Action
            theme={t}
            compact
            label="改名"
            disabled={locked() || !rename().trim() || rename() === l.name}
            onPress={() => edit("rename", { name: rename() })}
          />
        </View>
        {(["opacity", "scale"] as const).map((k) => (
          <CapsuleSlider
            theme={t}
            label={k === "scale" ? "缩放" : "不透明度"}
            value={view()?.[k] ?? 100}
            valueText={(view()?.[k] ?? 100) + "%"}
            min={k === "scale" ? 10 : 0}
            max={k === "scale" ? 200 : 100}
            step={1}
            disabled={locked()}
            onChange={(n) => adjust({ [k]: n })}
            onChangeEnd={(n) => {
              adjust({ [k]: n });
              commit();
            }}
          />
        ))}
        <View style={{ ...row, justifyContent: "space-between" }}>
          <Text style={sm}>{"X " + (view()?.x ?? 0) + "   Y " + (view()?.y ?? 0)}</Text>
          <Action
            theme={t}
            compact
            bordered
            label="复位"
            disabled={locked()}
            onPress={() => edit("transform", { x: 0, y: 0, scale: 100, opacity: 100 })}
          />
        </View>
      </View>
    );
  }
  return (
    <View style={{ flex: 1, ...row, alignItems: "stretch", gap: 10, padding: 10 }}>
      <View style={{ ...glassIslandStyle(t), width: 196, flexShrink: 1, padding: 10, gap: 9 }}>
        <Segmented
          theme={t}
          value={tab()}
          items={[
            { id: "materials", label: "素材" },
            { id: "outputs", label: "作品" },
            { id: "versions", label: "版本" },
          ]}
          onChange={(v) => {
            tab.set(v);
            offset.set(0);
            void shelf();
          }}
        />
        {() =>
          tab() !== "versions" ? (
            <Segmented
              theme={t}
              value={mode()}
              items={[
                { id: "start", label: "新建" },
                { id: "add", label: "叠加" },
                { id: "replace", label: "替换" },
                { id: "ref", label: "参考" },
              ]}
              onChange={mode.set}
            />
          ) : null
        }
        <Scroll style={{ flex: 1 }} contentStyle={{ gap: 9 }}>
          {() =>
            tab() === "versions" ? (
              versions().length ? (
                versions().map((v) => (
                  <Action
                    theme={t}
                    bordered
                    label={"恢复版本 " + v}
                    disabled={busy()}
                    onPress={() => edit("restore", { version: v })}
                  />
                ))
              ) : (
                <Text style={sm}>存为版本后，可在此恢复。</Text>
              )
            ) : cards().length ? (
              cards().map((c) => (
                <Button
                  accessibilityLabel={c.title}
                  onPress={() => use(c)}
                  disabled={busy()}
                  style={{ gap: 4, padding: 4, borderRadius: 10, backgroundColor: t.cardBg }}
                >
                  {c.thumbnail ? (
                    <Image src={c.thumbnail} style={{ height: 86, width: "100%", objectFit: "contain" }} />
                  ) : null}
                  <Text style={sm}>{c.title.slice(0, 22)}</Text>
                </Button>
              ))
            ) : (
              <Text style={sm}>拖入图片到画布，或切换图库。</Text>
            )
          }
        </Scroll>
        {() =>
          tab() !== "versions" ? (
            <View style={row}>
              <Action
                theme={t}
                compact
                label="上一页"
                disabled={!offset()}
                onPress={() => {
                  offset.set(Math.max(0, offset() - 12));
                  void shelf();
                }}
              />
              <Action
                theme={t}
                compact
                label="下一页"
                disabled={!more()}
                onPress={() => {
                  offset.set(offset() + 12);
                  void shelf();
                }}
              />
            </View>
          ) : null
        }
      </View>
      <View style={{ flex: 1, minWidth: 0, gap: 9 }}>
        <View style={{ ...row, flexWrap: "wrap", gap: 5 }}>
          <Action theme={t} compact bordered label="返回插画" disabled={busy()} onPress={props.back} />
          <Action
            theme={t}
            compact
            label={original() ? "返回合成" : "对比原图"}
            selected={original()}
            disabled={!picked()}
            onPress={() => original.update((v) => !v)}
          />
          <Action
            theme={t}
            compact
            label="撤销"
            disabled={busy() || head()?.parent == null}
            onPress={() => edit("undo")}
          />
          <Action
            theme={t}
            compact
            label="重做"
            disabled={busy() || !head()?.redo.length}
            onPress={() => edit("redo")}
          />
          <Action
            theme={t}
            compact
            bordered
            label="存为版本"
            disabled={!picked() || busy()}
            onPress={() => edit("save")}
          />
          <Action
            theme={t}
            compact
            primary
            label="导出 PNG"
            disabled={!picked() || busy() || original()}
            onPress={() => output(false)}
          />
        </View>
        <View
          testID="layer-drop"
          onFileDrop={({ uris }) => drop(uris, false)}
          onLayout={({ bounds }) => stage.set(bounds.size)}
          style={{
            flex: 1,
            minHeight: 0,
            alignItems: "center",
            justifyContent: "center",
            overflow: "hidden",
          }}
        >
          {() => canvas()}
        </View>
        <View
          style={{ ...glassIslandStyle(t), padding: 12, gap: 7 }}
          onFileDrop={({ uris }) => drop(uris, true)}
        >
          <View style={{ ...row, flexWrap: "wrap" }}>
            <Text style={ink}>{"Banana 3 · " + (picked()?.name ?? "未选择图层")}</Text>
            <Text style={sm}>拖入编辑参考图</Text>
            {() =>
              refs().map((c, i) => (
                <Button
                  accessibilityLabel={"移除参考图" + (i + 1)}
                  onPress={() => {
                    refs.set(refs().filter((r) => r !== c));
                    confirm.set(null);
                  }}
                  style={row}
                >
                  {c.thumbnail ? (
                    <Image src={c.thumbnail} style={{ width: 34, height: 27, objectFit: "contain" }} />
                  ) : null}
                  <Text style={sm}>{"图" + (i + 1) + " ×"}</Text>
                </Button>
              ))
            }
          </View>
          <Input
            testID="layer-prompt"
            accessibilityLabel="图层指令"
            multiline
            value={prompt()}
            readonly={busy()}
            onChange={({ value }) => {
              prompt.set(value);
              confirm.set(null);
            }}
            placeholder="输入拆层要求，或描述要对当前层做的修改…"
            style={{
              minHeight: 46,
              maxHeight: 88,
              padding: 7,
              fontSize: 13,
              color: t.ink,
              backgroundColor: t.inputBg,
            }}
          />
          {() =>
            confirm() ? (
              <Text style={sm}>
                {props.config?.label +
                  " · " +
                  (confirm() === "split"
                    ? "仅发送当前层原图"
                    : "发送当前层原图和 " + refs().length + " 张参考图") +
                  " · 预留 " +
                  props.config?.maxCost +
                  " " +
                  props.config?.unit}
              </Text>
            ) : null
          }
          <View style={{ ...row, flexWrap: "wrap", justifyContent: "space-between" }}>
            {() =>
              props.config?.configured ? (
                <Text style={sm}>{"1K · " + (busy() ? "处理中" : "本地自动保存")}</Text>
              ) : (
                <Action theme={t} compact label="配置 Gemini" disabled={busy()} onPress={props.settings} />
              )
            }
            {() =>
              confirm() ? <Action theme={t} compact label="取消" onPress={() => confirm.set(null)} /> : null
            }
            <Action
              theme={t}
              compact
              bordered
              label={confirm() === "split" ? "确认拆层" : "自动拆层"}
              disabled={locked() || !props.config?.configured}
              onPress={() => send("split")}
            />
            <Action
              theme={t}
              primary
              label={confirm() === "edit" ? "确认编辑" : "编辑选中层"}
              disabled={locked() || !prompt().trim() || !props.config?.configured}
              onPress={() => send("edit")}
            />
          </View>
          {() => (note() ? <Text style={{ ...sm, userSelect: "text" }}>{note()}</Text> : null)}
        </View>
      </View>
      <Scroll
        style={{ ...glassIslandStyle(t), width: 248, flexShrink: 1 }}
        contentStyle={{ padding: 12, gap: 9 }}
      >
        <View style={{ ...row, justifyContent: "space-between" }}>
          <Text style={ink}>{"图层 · " + (head()?.layers.length ?? 0)}</Text>
          <Action
            theme={t}
            compact
            bordered
            label="＋ 文字"
            disabled={!picked() || busy()}
            onPress={() => {
              if (!prompt().trim()) {
                note.set("先在下方指令框输入标题，再点「＋ 文字」");
                return;
              }
              edit("title", { text: prompt(), replace: false });
            }}
          />
        </View>
        {() =>
          head()
            ?.layers.map((l, i) => (
              <View
                style={{
                  ...row,
                  padding: 4,
                  gap: 3,
                  borderRadius: 8,
                  backgroundColor: index() === i ? t.tint : t.cardBg,
                }}
              >
                <Button
                  disabled={busy()}
                  accessibilityLabel={"选择图层" + (i + 1)}
                  onPress={() => choose(i)}
                  style={{ ...row, flex: 1, gap: 4 }}
                >
                  {previews()[l.id] ? (
                    <Image src={previews()[l.id]} style={{ height: 38, width: 44, objectFit: "contain" }} />
                  ) : null}
                  <Text style={{ fontSize: 12, color: t.ink, flex: 1 }}>{l.name}</Text>
                </Button>
                <Action
                  theme={t}
                  compact
                  label={l.visible ? "隐藏" : "显示"}
                  disabled={busy()}
                  onPress={() => {
                    choose(i);
                    edit("toggle");
                  }}
                />
                <Action
                  theme={t}
                  compact
                  label={l.locked ? "解锁" : "锁定"}
                  disabled={busy()}
                  onPress={() => {
                    choose(i);
                    edit("lock");
                  }}
                />
              </View>
            ))
            .reverse()
        }
        <View style={{ ...row, flexWrap: "wrap", gap: 4 }}>
          <Action
            theme={t}
            compact
            bordered
            label="上移"
            disabled={locked() || index() + 1 >= (head()?.layers.length ?? 0)}
            onPress={() => edit("move", { to: index() + 1 })}
          />
          <Action
            theme={t}
            compact
            bordered
            label="下移"
            disabled={locked() || index() === 0}
            onPress={() => edit("move", { to: index() - 1 })}
          />
          <Action
            theme={t}
            compact
            bordered
            label="复制"
            disabled={busy() || !picked()}
            onPress={() => edit("copy")}
          />
          <Action
            theme={t}
            compact
            bordered
            label="移除"
            disabled={locked() || (head()?.layers.length ?? 0) < 2}
            onPress={() => edit("remove")}
          />
        </View>
        {() => sliders()}
        {() =>
          prompt().trim() && prompt().length <= 40 ? (
            <Action
              theme={t}
              compact
              bordered
              label="用输入文字替换此层"
              disabled={locked()}
              onPress={() => edit("title", { text: prompt(), replace: true })}
            />
          ) : null
        }
        <Action
          theme={t}
          bordered
          label="导出单层 PNG"
          disabled={!picked() || busy()}
          onPress={() => output(true)}
        />
        <Text style={sm}>
          在画布上拖动所选图层。导出图片保存到本地素材库。自动拆层和编辑使用所选图层的源图，保留本地变换。
        </Text>
      </Scroll>
    </View>
  );
}
