import { cleanup, Image, keymap, Scroll, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { Window } from "nsh/desktop";
import type { Card, Studio } from "huige-native";
import compare from "../icons/compare.svg";
import gallery from "../icons/gallery.svg";
import undo from "../icons/undo.svg";
import { Action, panelStyle, row, THEMES, type ThemeId } from "./ui";
import { Catalog, type Section } from "./Shelf";
import { session } from "./session";
import { type Field, fields } from "./editor";
import {
  estimateCostBadge,
  GATEWAY_PROFILES,
  getBackendRules,
  isV5Model,
  MODEL_LABELS,
  parsePromptTokens,
  resolveModelApiId,
  updatePromptTokenWeight,
  type NovelAiEffort,
  type NovelAiGateway,
  type NovelAiModel,
  type NovelAiOperation,
  type RefMode,
} from "./novelai";

const labels = { positive: "正向提示词", negative: "负向提示词" };
type InspectorTab = "params" | "refs" | "payload" | "assistant";

export function Workbench(props: { studio: Studio; sample?: boolean }) {
  const editor = session(props.studio);
  const section = signal<Section>("illustration");
  const themeId = signal<ThemeId>("apple");
  const settingsOpen = signal(false);
  const inspectorOpen = signal(false);
  const inspectorTab = signal<InspectorTab>("params");
  const compareOpen = signal(false);
  const image = signal<Card | null>(null);
  const brief = signal("");
  const drafting = signal(false);
  const writerModel = signal<"novelai" | "anima">("novelai");
  const editorWidth = signal(860);
  const confirmClose = signal(false);

  // NovelAI 3-gateway state (Official / Langbai / YesNovelAI)
  const gateway = signal<NovelAiGateway>("official");
  const naiModel = signal<NovelAiModel>("v5_full");
  const effort = signal<NovelAiEffort>("high");
  const genOp = signal<NovelAiOperation>("t2i");
  const cfg = signal(5.0);
  const steps = signal(28);
  const samples = signal(1);
  const refMode = signal<RefMode>("precise");
  const preciseCount = signal(0);
  const vibeCount = signal(0);
  const activeTokenIdx = signal<number | null>(null);

  const close = () => Window.get("main")?.close();
  const editing = () => editor.composing() !== null || drafting();
  const theme = () => THEMES[themeId()];
  const rules = () => getBackendRules(gateway(), naiModel(), effort(), genOp());

  const running = signal(false);
  const result = signal("");
  const canSample = () => !!props.sample && !running() && !editing() && !confirmClose()
    && section() === "illustration" && !compareOpen() && editor.clean()
    && !!editor.state()?.head.positive.trim();
  let disposed = false;
  cleanup(() => { disposed = true; });

  function selectGateway(next: NovelAiGateway) {
    gateway.set(next);
    const r = getBackendRules(next, naiModel(), effort(), genOp());
    if (!r.allowEdits && genOp() !== "t2i") genOp.set("t2i");
    if (steps() > r.maxSteps) steps.set(r.maxSteps);
    if (samples() > r.maxSamples) samples.set(r.maxSamples);
  }

  async function sampleChart() {
    if (!canSample()) return;
    const revision = editor.state()!.head.version;
    const profile = writerModel();
    const priorImage = image();
    running.set(true);
    result.set("");
    try {
      const card = await props.studio.sampleChart(revision, profile);
      if (disposed) return;
      if (section() === "illustration" && !compareOpen() && !confirmClose()
          && editor.clean() && editor.state()?.head.version === revision
          && !drafting() && writerModel() === profile && image() === priorImage) {
        image.set(card);
        result.set(card.title);
      } else {
        result.set("测试色卡已存入临时图库");
      }
    } catch {
      if (!disposed) result.set("测试图未确认，请核对版本和图库");
    } finally {
      if (!disposed) running.set(false);
    }
  }
  if (props.sample) keymap.bind("mod+shift+g", () => void sampleChart());

  function prompt(field: Field) {
    const t = theme();
    const conflict = () => editor.state()?.conflicts.includes(field);
    const rawText = () => editor.state()?.text[field] ?? "";
    const tokens = () => (field === "positive" ? parsePromptTokens(rawText()) : []);
    const selectedIdx = () => (field === "positive" ? activeTokenIdx() : null);

    return <View testID={field + "-panel"}
      style={{ ...panelStyle(t), flex: field === "positive" ? 3 : 2, minWidth: 0,
        transitionProperty: "colors", transitionDuration: 180,
        backgroundColor: editor.highlight().includes(field) ? t.tint : t.paper }}
      focusWithinStyle={{ borderColor: t.purple }}>
      <View style={row}>
        <Text style={{ fontSize: 14, fontWeight: 600, color: t.ink, flex: 1 }}>{labels[field]}</Text>
        {conflict() ? <Text style={{ fontSize: 12, color: t.alert }}>两边都修改了</Text> : null}
      </View>

      {field === "positive" && tokens().length > 0 ? <View style={{ gap: 6 }}>
        <View style={{ ...row, flexWrap: "wrap" as const }}>
          {tokens().slice(0, 8).map((tk, idx) => (
            <Action theme={t}
              label={Math.abs(tk.weight - 1.0) >= 0.005 ? `${tk.text} ${tk.weight.toFixed(2)}×` : tk.text}
              selected={selectedIdx() === idx}
              onPress={() => activeTokenIdx.set(selectedIdx() === idx ? null : idx)} />
          ))}
        </View>
        {selectedIdx() !== null && tokens()[selectedIdx()!] ? (() => {
          const idx = selectedIdx()!;
          const tk = tokens()[idx];
          const setW = (w: number) => editor.input("positive", updatePromptTokenWeight(rawText(), idx, w));
          return <View style={{ ...row, backgroundColor: t.wash, borderRadius: 8, padding: 6, flexWrap: "wrap" as const }}>
            <Text style={{ fontSize: 12, fontWeight: 600, color: t.purple }}>{`${tk.text} · ${tk.weight.toFixed(2)}×`}</Text>
            <Action theme={t} label="-0.05" onPress={() => setW(tk.weight - 0.05)} />
            <Action theme={t} label="0.70×" selected={Math.abs(tk.weight - 0.7) < 0.01} onPress={() => setW(0.7)} />
            <Action theme={t} label="1.00×" selected={Math.abs(tk.weight - 1.0) < 0.01} onPress={() => setW(1.0)} />
            <Action theme={t} label="1.25×" selected={Math.abs(tk.weight - 1.25) < 0.01} onPress={() => setW(1.25)} />
            <Action theme={t} label="1.50×" selected={Math.abs(tk.weight - 1.5) < 0.01} onPress={() => setW(1.5)} />
            <Action theme={t} label="+0.05" onPress={() => setW(tk.weight + 0.05)} />
            <Action theme={t} label="关闭" onPress={() => activeTokenIdx.set(null)} />
          </View>;
        })() : null}
      </View> : null}

      <Input testID={field} multiline accessibilityLabel={labels[field]}
        readonly={!editor.state()} autoCorrect={false} autoCapitalize="none"
        value={rawText()}
        placeholder={field === "positive" ? "输入画面、角色和风格…" : "排除的内容…"}
        onChange={({ value }) => editor.input(field, value)}
        onCompositionChange={({ composing }) => editor.compose(field, composing)}
        style={{ flex: 1, minHeight: 32, fontSize: 15, color: t.ink, lineHeight: 23 }} />
      {conflict() ? <View style={{ gap: 5, flex: 1 }}>
        <Scroll style={{ flex: 1, backgroundColor: t.wash, borderRadius: 6 }} contentStyle={{ padding: 8 }}>
          <Text style={{ fontSize: 12, color: t.muted, userSelect: "text" }}>{"外部版本：" + (editor.state()!.head[field] || "（空）")}</Text>
        </Scroll>
        <View style={row}>
          <Action theme={t} label="保留我的" disabled={!editor.ready()} onPress={() => editor.choose(field, "mine")} />
          <Action theme={t} label="采用外部版本" disabled={!editor.ready()} onPress={() => editor.choose(field, "theirs")} />
        </View>
      </View> : null}
    </View>;
  }

  function inspectorPanel() {
    const t = theme();
    const r = rules();
    const gp = GATEWAY_PROFILES[gateway()];
    const modelId = resolveModelApiId(gateway(), naiModel(), effort(), genOp());
    const costBadge = estimateCostBadge({
      gateway: gateway(), model: naiModel(), effort: effort(), op: genOp(),
      steps: steps(), samples: samples(), refMode: refMode(),
      preciseCount: preciseCount(), vibeCount: vibeCount(),
    });

    return <View style={{ ...panelStyle(t), width: 292 }}>
      <View style={row}>
        <Action theme={t} label="参数" selected={inspectorTab() === "params"} onPress={() => inspectorTab.set("params")} />
        <Action theme={t} label="角色" selected={inspectorTab() === "refs"} onPress={() => inspectorTab.set("refs")} />
        <Action theme={t} label="发包" selected={inspectorTab() === "payload"} onPress={() => inspectorTab.set("payload")} />
        <Action theme={t} label="助手" selected={inspectorTab() === "assistant"} onPress={() => inspectorTab.set("assistant")} />
      </View>

      {inspectorTab() === "params" ? <Scroll style={{ flex: 1 }} contentStyle={{ gap: 10 }}>
        <View style={{ backgroundColor: t.wash, borderRadius: 8, padding: 8, gap: 6 }}>
          <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>{`接入接口 · ${gp.name}`}</Text>
          <View style={row}>
            <Action theme={t} label="官方" selected={gateway() === "official"} onPress={() => selectGateway("official")} />
            <Action theme={t} label="Langbai" selected={gateway() === "langbai"} onPress={() => selectGateway("langbai")} />
            <Action theme={t} label="YesNAI" selected={gateway() === "yesnai"} onPress={() => selectGateway("yesnai")} />
          </View>
          <Text style={{ fontSize: 11, color: t.muted }}>{gp.desc}</Text>
        </View>

        <View style={{ gap: 4 }}>
          <Text style={{ fontSize: 12, color: t.muted }}>生成模式</Text>
          <View style={row}>
            <Action theme={t} label="文生图" selected={genOp() === "t2i"} onPress={() => genOp.set("t2i")} />
            <Action theme={t} label="图生图" selected={genOp() === "i2i"} disabled={!r.allowEdits} onPress={() => genOp.set("i2i")} />
            <Action theme={t} label="重绘" selected={genOp() === "inpaint"} disabled={!r.allowEdits} onPress={() => genOp.set("inpaint")} />
          </View>
          {r.editsReason ? <Text style={{ fontSize: 11, color: t.alert }}>{r.editsReason}</Text> : null}
        </View>

        <View style={{ gap: 4 }}>
          <Text style={{ fontSize: 12, color: t.muted }}>NovelAI 模型</Text>
          <View style={{ ...row, flexWrap: "wrap" as const }}>
            {(["v5_full", "v5_curated", "v45_full", "v45_curated"] as NovelAiModel[]).map(m => (
              <Action theme={t} label={MODEL_LABELS[m].replace("NovelAI ", "")}
                selected={naiModel() === m} onPress={() => {
                  naiModel.set(m);
                  const nr = getBackendRules(gateway(), m, effort(), genOp());
                  if (!nr.allowEdits && genOp() !== "t2i") genOp.set("t2i");
                  if (steps() > nr.maxSteps) steps.set(nr.maxSteps);
                  if (samples() > nr.maxSamples) samples.set(nr.maxSamples);
                }} />
            ))}
          </View>
        </View>

        {naiModel() === "v5_full" ? <View style={{ gap: 4 }}>
          <Text style={{ fontSize: 12, color: t.muted }}>
            {gateway() === "langbai" ? "Effort（映射为 V5 Medium 独立模型）" : r.allowEffort ? "Effort 档位（V5 Full）" : "Effort（YesNAI 未开放）"}
          </Text>
          <View style={row}>
            <Action theme={t} label="High" selected={effort() === "high"} disabled={!r.allowEffort} onPress={() => effort.set("high")} />
            <Action theme={t} label="Medium (14步)" selected={effort() === "medium"} disabled={!r.allowEffort}
              onPress={() => { effort.set("medium"); steps.set(14); }} />
          </View>
        </View> : null}

        <View style={{ ...row, justifyContent: "space-between" as const }}>
          <Text style={{ fontSize: 12, color: t.ink }}>{`CFG · ${cfg().toFixed(1)}`}</Text>
          <View style={row}>
            <Action theme={t} label="-0.5" onPress={() => cfg.set(Math.max(1.0, Math.round((cfg() - 0.5) * 10) / 10))} />
            <Action theme={t} label="+0.5" onPress={() => cfg.set(Math.min(10.0, Math.round((cfg() + 0.5) * 10) / 10))} />
          </View>
        </View>

        <View style={{ ...row, justifyContent: "space-between" as const }}>
          <Text style={{ fontSize: 12, color: t.ink }}>{`步数 · ${Math.min(steps(), r.maxSteps)} / ${r.maxSteps}`}</Text>
          <View style={row}>
            <Action theme={t} label="-2" onPress={() => steps.set(Math.max(1, steps() - 2))} />
            <Action theme={t} label="+2" onPress={() => steps.set(Math.min(r.maxSteps, steps() + 2))} />
          </View>
        </View>

        <View style={{ ...row, justifyContent: "space-between" as const }}>
          <Text style={{ fontSize: 12, color: t.ink }}>{`数量 · ${Math.min(samples(), r.maxSamples)} 张`}</Text>
          <View style={row}>
            {[1, 2, 4].map(n => (
              <Action theme={t} label={`${n}`} selected={samples() === n}
                disabled={n > r.maxSamples} onPress={() => samples.set(n)} />
            ))}
          </View>
        </View>

        <Text style={{ fontSize: 12, fontWeight: 600, color: t.purple }}>{`预估：${costBadge}`}</Text>
      </Scroll> : inspectorTab() === "refs" ? <Scroll style={{ flex: 1 }} contentStyle={{ gap: 10 }}>
        <View style={row}>
          <Action theme={t} label="精确参考" selected={refMode() === "precise"} onPress={() => refMode.set("precise")} />
          <Action theme={t} label="Vibe Transfer" selected={refMode() === "vibe"} onPress={() => refMode.set("vibe")} />
        </View>
        {refMode() === "precise" && !r.allowPreciseRef ? <View style={{ backgroundColor: t.wash, borderRadius: 8, padding: 8, gap: 6 }}>
          <Text style={{ fontSize: 12, color: t.alert }}>{r.refReason}</Text>
          <Action theme={t} label="一键切至 V4.5 Full" primary onPress={() => naiModel.set("v45_full")} />
        </View> : null}
        {refMode() === "vibe" && !r.allowVibe ? <View style={{ backgroundColor: t.wash, borderRadius: 8, padding: 8, gap: 6 }}>
          <Text style={{ fontSize: 12, color: t.alert }}>{r.vibeReason}</Text>
          <Action theme={t} label="一键切至 V4.5 Full" primary onPress={() => naiModel.set("v45_full")} />
        </View> : null}
        <View style={{ ...row, justifyContent: "space-between" as const }}>
          <Text style={{ fontSize: 12, color: t.ink }}>
            {refMode() === "precise" ? `已启用精确参考：${preciseCount()} 张` : `已启用 Vibe：${vibeCount()} / 16 张`}
          </Text>
          <View style={row}>
            <Action theme={t} label="-" onPress={() => refMode() === "precise"
              ? preciseCount.set(Math.max(0, preciseCount() - 1))
              : vibeCount.set(Math.max(0, vibeCount() - 1))} />
            <Action theme={t} label="+" disabled={refMode() === "precise" ? !r.allowPreciseRef : !r.allowVibe}
              onPress={() => refMode() === "precise"
                ? preciseCount.set(Math.min(4, preciseCount() + 1))
                : vibeCount.set(Math.min(16, vibeCount() + 1))} />
          </View>
        </View>
        <Text style={{ fontSize: 11, color: t.muted }}>
          {isV5Model(naiModel())
            ? "V5 精确参考支持角色/画风/服装与 Prefer same outfit；精确参考与 Vibe 互斥。"
            : "V4.5 精确参考支持保真度 Fidelity 与局部重绘组合；精确参考与 Vibe 互斥。"}
        </Text>
      </Scroll> : inspectorTab() === "payload" ? <Scroll style={{ flex: 1 }} contentStyle={{ gap: 6 }}>
        <Text style={{ fontSize: 13, fontWeight: 600, color: t.ink }}>当前接口发包预览</Text>
        <Text style={{ fontSize: 12, color: t.muted }}>{`站点：${gp.name} (${gp.baseUrl})`}</Text>
        <Text style={{ fontSize: 12, color: t.muted }}>{`鉴权：Authorization: Bearer ${gp.tokenPrefix}`}</Text>
        <Text style={{ fontSize: 12, color: t.muted }}>{`端点：${gp.endpoint}`}</Text>
        <Text style={{ fontSize: 12, color: t.ink }}>{`模型 ID：${modelId}`}</Text>
        <Text style={{ fontSize: 12, color: t.muted }}>{`计费/询价：${gp.quoteEndpoint ?? "本地估算 Anlas"}`}</Text>
        <Text style={{ fontSize: 12, color: t.purple }}>{`预估：${costBadge}`}</Text>
      </Scroll> : <View style={{ flex: 1, gap: 8 }}>
        <Text style={{ fontSize: 14, fontWeight: 600, color: t.ink }}>离线写词</Text>
        <View style={row}>
          <Action theme={t} label="NovelAI" selected={writerModel() === "novelai"} disabled={editor.busy() || running()}
            onPress={() => writerModel.set("novelai")} />
          <Action theme={t} label="Anima" selected={writerModel() === "anima"} disabled={editor.busy() || running()}
            onPress={() => writerModel.set("anima")} />
        </View>
        <Input testID="brief" accessibilityLabel="写词要求" multiline value={brief()}
          autoCorrect={false} autoCapitalize="none"
          placeholder={"质量：masterpiece\n画师：\n角色：\n主体：\n标签：\n负面："}
          onCompositionChange={({ composing }) => drafting.set(composing)}
          onChange={({ value }) => brief.set(value)}
          style={{ flex: 1, fontSize: 14, color: t.ink, backgroundColor: t.wash, padding: 10, borderRadius: 7 }} />
        <Action theme={t} label="填写提示词" primary disabled={!editor.clean() || !brief().trim() || drafting() || running()}
          onPress={() => editor.brief(writerModel(), brief())} />
      </View>}
    </View>;
  }

  function illustration() {
    const t = theme();
    return <View style={{ flex: 1, gap: 10, flexDirection: "row" }}>
      <View style={{ flex: 1, gap: 10, minWidth: 0 }} onLayout={({ bounds }) => editorWidth.set(bounds.size.width)}>
        <View style={{ ...panelStyle(t), flex: image() || compareOpen() ? 5 : 2,
          backgroundColor: t.canvas, justifyContent: "center", alignItems: "center" }}>
          {compareOpen() && editor.state()?.previous ?
            <Scroll style={{ flex: 1, width: "100%" }} contentStyle={{ gap: 10 }}>
              {fields.map(f => <View style={panelStyle(t)}>
                <Text style={{ fontSize: 12, color: t.muted }}>{labels[f]}</Text>
                <Text style={{ fontSize: 12, color: t.muted, userSelect: "text" }}>{"修改前  " + (editor.state()?.previous?.[f] || "（空）")}</Text>
                <Text style={{ fontSize: 14, fontWeight: 600, color: t.ink, userSelect: "text" }}>{"当前  " + (editor.state()?.text[f] || "（空）")}</Text>
              </View>)}
            </Scroll>
          : image()?.thumbnail ? <Image testID="output-preview" src={image()!.thumbnail!} accessibilityLabel={image()!.title}
              style={{ flex: 1, width: "100%", objectFit: "contain" }} />
          : <View style={{ alignItems: "center", gap: 6 }}>
              <Image src={gallery} style={{ width: 32, height: 32 }} />
              <Action theme={t} label="从资产中心选择预览" disabled={editing()} onPress={() => section.set("outputs")} />
            </View>}
        </View>
        <View style={{ ...row, justifyContent: "flex-end" }}>
          <Text style={{ fontSize: 12, color: t.muted, flex: 1 }}>{editor.readError() ? "读取中断，正在重连"
            : editor.writeError() || (editor.pending() ? "尚未保存" : "")}</Text>
          {editor.pending() && !editor.state()?.conflicts.length ?
            <Action theme={t} label="保存" disabled={!editor.ready()} onPress={() => void editor.save()} /> : null}
          <Action theme={t} icon={compare} label="查看前后差异" selected={compareOpen()} disabled={!editor.state()?.previous}
            onPress={() => compareOpen.update(v => !v)} />
          <Action theme={t} icon={undo} label="撤销最近的提示词修改" disabled={!editor.clean() || !editor.state()?.head.undoVersion}
            onPress={editor.undo} />
        </View>
        <View style={{ flex: 5, gap: 10, flexDirection: editorWidth() >= 690 ? "row" : "column" }}>
          {prompt("positive")}
          {prompt("negative")}
        </View>
      </View>
      {inspectorOpen() ? inspectorPanel() : null}
    </View>;
  }

  function body() {
    const t = theme();
    return <View style={{ flex: 1, gap: 10, padding: 12, backgroundColor: t.bg }}>
      <View style={{ ...row, gap: 2 }}>
        <Action theme={t} label="插画" selected={section() === "illustration"} disabled={editing()}
          onPress={() => section.set("illustration")} />
        <Action theme={t} label="漫画" selected={section() === "comic"} disabled={editing()}
          onPress={() => section.set("comic")} />
        <Action theme={t} label="风格实验室" selected={section() === "style"} disabled={editing()}
          onPress={() => section.set("style")} />
        <Action theme={t} label="资产中心" selected={section() === "outputs" || section() === "materials"} disabled={editing()}
          onPress={() => section.set("outputs")} />
        <View style={{ flex: 1 }} />
        <Action theme={t} label="主题" selected={settingsOpen()} disabled={editing()}
          onPress={() => settingsOpen.update(v => !v)} />
        <Action theme={t} label="工作栏" selected={inspectorOpen() && inspectorTab() !== "assistant" && section() === "illustration"} disabled={editing()}
          onPress={() => {
            if (inspectorOpen() && inspectorTab() !== "assistant") inspectorOpen.set(false);
            else { inspectorTab.set("params"); inspectorOpen.set(true); section.set("illustration"); }
          }} />
        <Action theme={t} label="Agent" selected={inspectorOpen() && inspectorTab() === "assistant" && section() === "illustration"} disabled={editing()}
          onPress={() => {
            if (inspectorOpen() && inspectorTab() === "assistant") inspectorOpen.set(false);
            else { inspectorTab.set("assistant"); inspectorOpen.set(true); section.set("illustration"); }
          }} />
      </View>

      {settingsOpen() ? <View style={{ ...panelStyle(t), ...row, flexWrap: "wrap" as const }}>
        <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>外观主题：</Text>
        {(Object.keys(THEMES) as ThemeId[]).map(id => (
          <Action theme={t} label={THEMES[id].name} selected={themeId() === id} onPress={() => themeId.set(id)} />
        ))}
        <View style={{ flex: 1 }} />
        <Action theme={t} label="关闭" onPress={() => settingsOpen.set(false)} />
      </View> : null}

      {confirmClose() ? <View style={{ ...row, ...panelStyle(t) }}>
        <Text style={{ fontSize: 12, color: t.muted, flex: 1 }}>还有未保存的内容</Text>
        <Action theme={t} label="继续编辑" onPress={() => confirmClose.set(false)} />
        <Action theme={t} label="放弃未保存内容并关闭" disabled={editor.busy() || editing() || running()} onPress={close} />
      </View> : null}

      {section() === "illustration" ? illustration() :
        <Catalog studio={props.studio} section={section()} selectSection={section.set}
          preview={item => { image.set(item); result.set(""); compareOpen.set(false); section.set("illustration"); }} />}

      {props.sample ? <View style={{ ...row, paddingHorizontal: 6 }}>
        <Text style={{ fontSize: 12, color: t.purple }}>离线测试 · 退出清空</Text>
        <Text style={{ fontSize: 12, color: t.muted, flex: 1 }}>{running() ? "正在制作测试色卡…" : result()}</Text>
        {section() === "illustration" ?
          <Action theme={t} label="生成测试色卡" primary disabled={!canSample()} onPress={() => void sampleChart()} />
        : null}
      </View> : null}
    </View>;
  }

  return <Window id="main" title={props.sample ? "绘格 · 临时测试项目" : "绘格"} minSize={{ width: 600, height: 560 }} restoreBounds
    backdrop="window" closeOnPress={false} onClosePress={() => {
      if (editing() || editor.busy() || editor.pending() || brief().trim() || running()) confirmClose.set(true);
      else close();
    }}>{body}</Window>;
}
