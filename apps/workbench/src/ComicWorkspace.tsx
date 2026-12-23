import { cleanup, effect, keymap, Scroll, signal, Text, View } from "nsh";
import type { ComicMutation, ComicShot, ComicState, Studio } from "huige-native";
import { Action, glassIslandStyle, LAYOUT, ListItem, row, sectionTitleStyle, TextField, type ThemePalette } from "./ui";

/** An empty project starts empty. Drafts never adopt a new revision silently. */
export function ComicWorkspace(props: {
  hideInspector?: boolean; studio: Studio; theme: ThemePalette; onDirty?: (dirty: boolean) => void;
}) {
  const t = props.theme;
  const head = signal<ComicState | null>(null);
  const incoming = signal<ComicState | null>(null);
  const note = signal(""), bubbleText = signal("");
  const composing = signal(false), busy = signal(false), error = signal("");
  const undo = signal<string | null>(null), bubble = signal(0);
  let disposed = false, generation = 0, timer = 0;
  const dirty = () => note() !== (head()?.note ?? "") || !!bubbleText() || composing();
  const shot = () => head()?.shots.find(p => p.id === head()?.activeId);
  const clean = () => !!head() && !dirty() && !busy() && !incoming();
  function show(s: ComicState) {
    const changed = head()?.activeId !== s.activeId;
    undo.set(s.undoVersion ?? null); head.set(s); note.set(s.note); bubbleText.set(""); incoming.set(null);
    if (changed || bubble() >= s.bubbles.length) bubble.set(0);
  }
  effect(() => props.onDirty?.(dirty() || busy()));
  async function poll() {
    const epoch = generation;
    try {
      if (busy()) return;
      const since = incoming()?.version ?? head()?.version;
      const next = since ? await props.studio.comicChanges(since) : await props.studio.comicSnapshot();
      if (disposed || epoch !== generation || !next) return;
      if (dirty()) incoming.set(next); else show(next);
    } catch (e) {
      if (!disposed && epoch === generation) error.set(String(e));
    } finally {
      if (!disposed) timer = setTimeout(() => void poll(), 900);
    }
  }
  void poll();
  cleanup(() => { disposed = true; clearTimeout(timer); props.onDirty?.(false); });
  function discard() {
    const s = incoming() ?? head();
    if (s && !busy() && !composing()) { show(s); error.set(""); }
  }
  async function change(m: Omit<ComicMutation, "expected">) {
    const seen = head();
    if (!seen || busy() || composing() || incoming()) return;
    if ((m.action === "save_note" && bubbleText()) || (m.action === "add_bubble" && note() !== seen.note)) return;
    if (!["save_note", "add_bubble"].includes(m.action) && dirty()) return;
    const epoch = ++generation;
    busy.set(true); error.set("");
    try {
      const next = await props.studio.comicEdit({ ...m, expected: seen.version });
      if (disposed || generation !== epoch) return;

      show(next);
    } catch (e) {
      if (!disposed) error.set(String(e));
    } finally {
      if (!disposed && generation === epoch) busy.set(false);
    }
  }
  const select = (s: ComicShot) => void change({action: "select", shot: s});
  const goScene = (delta: number) => {
    const scenes = head()?.scenes;
    const n = head()?.shots[0]?.scene ?? 1;
    const dest = scenes?.[n - 1 + delta];
    if (dest) select(dest);
  };
  // Native keyboard actions, scoped to this workspace and blocked during IME.
  const unbindNew = keymap.bind("mod+shift+n", () => { if (clean()) void change({action:"add_panel"}); });
  const unbindSave = keymap.bind("mod+s", () => {
    if (!shot() || busy() || composing() || incoming()) return;
    if (bubbleText().trim()) void change({action:"add_bubble",shot:shot(),text:bubbleText()});
    else if (note()!==head()?.note) void change({action:"save_note",shot:shot(),text:note()});
  });
  cleanup(() => { unbindNew(); unbindSave(); });
  const target = () => head()?.bubbles[bubble()];
  return (
    <View testID="comic-workspace" style={{ flex: 1, minWidth: 0, flexDirection: "row", paddingTop: LAYOUT.topGap, paddingHorizontal: LAYOUT.pageMargin, paddingBottom: LAYOUT.pageMargin, gap: LAYOUT.islandGap }}>
      <View style={{ ...glassIslandStyle(t), width: 168, minWidth: 100, flexShrink: 1, padding: 10, gap: 8 }}>
        <Text style={sectionTitleStyle(t)}>分镜</Text>
        <Action theme={t} compact primary pill label="+ 分镜" disabled={!clean()} onPress={() => void change({action:"add_panel"})}/>
        <View style={{...row,flexWrap:"wrap"}}>
          <Action theme={t} compact bordered label="上一幕" disabled={!clean() || (head()?.shots[0]?.scene ?? 1) < 2} onPress={() => goScene(-1)}/>
          <Action theme={t} compact bordered label="下一幕" disabled={!clean() || (head()?.shots[0]?.scene ?? 1) >= (head()?.scenes.length ?? 0)} onPress={() => goScene(1)}/>
        </View>
        <Scroll style={{flex:1}} contentStyle={{gap:4}}>
          {() => (head()?.shots ?? []).map(s => <ListItem theme={t}
            label={`第 ${s.scene} 幕 · 分镜 ${s.panel}`} selected={head()?.activeId === s.id}
            disabled={!clean()} onPress={() => select(s)}/>)}
        </Scroll>
      </View>
      <View testID="comic-center" style={{ ...glassIslandStyle(t, t.islandRadius, true), flex:1,minWidth:120,padding:12,gap:10 }}>
        {() => {
          const active = shot();
          const title = active
            ? `第 ${active.scene} 幕 · 分镜 ${active.panel} · 对白布局`
            : head()?.shots.length ? "请选择分镜"
            : head() ? "尚无分镜，点击「+ 分镜」开始创作" : "正在读取分镜…";
          return <Text testID="comic-canvas-title" style={sectionTitleStyle(t)}>{title}</Text>;
        }}
        <View style={{flex:1,minWidth:0,minHeight:100,backgroundColor:t.paper,borderWidth:1,borderColor:t.edge,borderRadius:t.radius,position:"relative",overflow:"hidden"}}>
          {() => (head()?.bubbles ?? []).map((b,i) => <View style={{position:"absolute",left:`${b.x / 10}%`,top:`${b.y / 10}%`,width:`${b.w / 10}%`,backgroundColor:t.cardBg,borderRadius:t.controlRadius,borderWidth:1,borderColor:bubble()===i?t.purple:t.edge,padding:6}}>
            <Text style={{fontSize:13,color:t.ink}}>{b.text}</Text>
          </View>)}
        </View>
        {() => (error() || incoming()) ? <Text style={{fontSize:12,color:t.alert}}>{incoming() ? "其他端已更新。草稿保留；请先复制需要的内容，再载入新版本。" : error()}</Text> : null}
      </View>
      {!props.hideInspector ? <Scroll testID="comic-inspector" style={{...glassIslandStyle(t),width:264,minWidth:120,flexShrink:1}} contentStyle={{padding:12,gap:9}}>
        <Text style={sectionTitleStyle(t)}>镜头备注</Text>
        <TextField theme={t} testID="comic-note" accessibilityLabel="分镜备注" multiline value={note()}
          disabled={!shot() || busy() || !!bubbleText()} onCompositionChange={({composing:c})=>composing.set(c)}
          onChange={({value})=>note.set(value)} placeholder="镜头、动作、构图…"
          style={{minHeight:102}}/>
        <View style={{...row,flexWrap:"wrap"}}>
          <Action theme={t} compact primary label="保存备注" disabled={!shot() || busy() || composing() || !!incoming() || !!bubbleText() || note()===head()?.note}
            onPress={()=>void change({action:"save_note",shot:shot(),text:note()})}/>
          <Action theme={t} compact bordered label="放弃草稿并载入" disabled={busy() || composing() || (!dirty() && !incoming())} onPress={discard}/>
        </View>
        <Text style={sectionTitleStyle(t)}>对白气泡</Text>
        <TextField theme={t} accessibilityLabel="新气泡对白" value={bubbleText()} disabled={!shot() || busy() || note()!==head()?.note}
          onCompositionChange={({composing:c})=>composing.set(c)} onChange={({value})=>bubbleText.set(value)} placeholder="输入对白，不改动镜头备注"/>
        <Action theme={t} compact bordered label="添加气泡" disabled={!shot() || busy() || composing() || !!incoming() || !bubbleText().trim() || (head()?.bubbles.length ?? 0)>=8}
          onPress={()=>void change({action:"add_bubble",shot:shot(),text:bubbleText()})}/>
        {() => (head()?.bubbles ?? []).map((b,i)=><ListItem theme={t} selected={bubble()===i} label={`${i+1} · ${b.text.slice(0,20)}`}
          onPress={()=>bubble.set(i)}/>)}
        <View style={{...row,flexWrap:"wrap"}}>
          <Action theme={t} compact bordered label="上移" disabled={!clean() || !target() || target()!.y===0} onPress={()=>void change({action:"bubble_up",shot:shot(),bubble:bubble()})}/>
          <Action theme={t} compact bordered label="下移" disabled={!clean() || !target() || target()!.y>=850} onPress={()=>void change({action:"bubble_down",shot:shot(),bubble:bubble()})}/>
        </View>
        <Action theme={t} compact bordered label="撤销这次漫画修改" disabled={!clean() || !undo()} onPress={()=>void change({action:"undo",target:undo()!})}/>
      </Scroll> : null}
    </View>
  );
}
