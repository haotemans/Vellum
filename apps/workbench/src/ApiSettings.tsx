import { cleanup, computed, Scroll, signal, Text, View } from "nsh";
import type { JSX } from "nsh/jsx-runtime";
import { Input } from "nsh/base";
import {
  type ApiSettingsSnapshot,
  type ChatApiView,
  type ImageApiView,
  type Studio,
} from "huige-native";
import { liveModels, serviceNames, type Service } from "./liveGeneration";
import { clearStyleCache } from "./Shelf";
import { IosSwitch, Action, glassIslandStyle, inputFieldStyle, LAYOUT, ListItem, pageTitleStyle, panelStyle, row, StatusBadge, type ThemePalette } from "./ui";

export type SettingsSection = Service | "chat" | "compat" | "storage";

const IMAGE_SERVICES: {
  id: Service;
  name: string;
  host: string;
  prefix: string;
  unit: string;
}[] = [
  { id: "novelai", name: "NovelAI 官方", host: "image.novelai.net", prefix: "HUIGE_NOVELAI_IMAGE", unit: "积分" },
  { id: "gpt_image", name: "GPT Image 官方", host: "api.openai.com", prefix: "HUIGE_GPT_IMAGE", unit: "微美元" },
  { id: "gemini", name: "Nano Banana 官方", host: "generativelanguage.googleapis.com", prefix: "HUIGE_GEMINI_IMAGE", unit: "微美元" },
];

const KEY_SOURCE_LABELS: Record<string, string> = {
  dpapi: "已本机加密保存（DPAPI）",
  session: "已暂存当前会话内存",
  env: "来自本机环境变量",
  none: "尚未配置密钥",
};

function findImage(snap: ApiSettingsSnapshot | null, id: Service): ImageApiView | null {
  return snap?.image.find(item => item.provider === id) ?? null;
}

export function ApiSettings(props: {
  studio: Studio;
  theme: ThemePalette;
  initial: SettingsSection;
  sample?: boolean;
  snapshot: ApiSettingsSnapshot | null;
  onSnapshot: (snap: ApiSettingsSnapshot) => void;
  onBack: () => void;
  onBusy: (busy: boolean) => void;
  readError: boolean;
  onRetry: () => void;
  onNotify?: (msg: string) => void;
  renderCompatRules?: () => JSX.Element;
}) {
  const t = props.theme;
  const active = signal<SettingsSection>(props.initial);
  const busy = signal(false);
  const showKey = signal(false);
  const feedback = signal<{ text: string; ok: boolean } | null>(null);

  // Keep only edited fields as page-local overrides. An async refresh may
  // fill untouched fields without resetting the user's input or caret.
  function draftField(read: () => string | undefined) {
    const override = signal<string | null>(null);
    return { value: () => override() ?? read() ?? "", set: override.set, reset: () => override.set(null) };
  }
  function imageFields(id: Service) {
    const view = () => findImage(props.snapshot, id);
    return {
      base: draftField(() => view()?.baseUrl),
      account: draftField(() => view()?.accountId),
      maxCost: draftField(() => view()?.maxCost),
      budget: draftField(() => view()?.budget),
    };
  }
  const drafts = {
    novelai: imageFields("novelai"),
    gpt_image: imageFields("gpt_image"),
    gemini: imageFields("gemini"),
  };
  const chatBase = draftField(() => props.snapshot?.chat.baseUrl);
  const chatModel = draftField(() => props.snapshot?.chat.model);
  const keyDraft = signal("");
  const expanded = signal(false);
  let disposed = false;
  cleanup(() => { disposed = true; });

  type ProbeService = Service | "chat";
  const checking = signal<"test" | "models" | null>(null);
  const probe = signal<{ note: string; failed: boolean; ids: string[] } | null>(null);
  const filter = signal("");
  const page = signal(0);
  const matching = computed(() => {
    const query = filter().trim().toLowerCase();
    return (probe()?.ids ?? []).filter(id => id.toLowerCase().includes(query));
  });
  let revision = 0;
  function resetProbe() {
    revision++;
    checking.set(null);
    probe.set(null);
    filter.set("");
    page.set(0);
  }

  async function check(id: ProbeService, list: boolean) {
    if (busy() || checking() || active() !== id) return;
    resetProbe();
    const ticket = revision;
    const base = (id === "chat" ? chatBase : drafts[id].base).value().trim();
    checking.set(list ? "models" : "test");
    try {
      const result = await props.studio.probeApi(id, base, keyDraft().trim(), list);
      if (disposed || ticket !== revision) return;
      const ids = [...result.models];
      if (id !== "chat") {
        const pinned = new Set<string>(liveModels[id]);
        ids.sort((a,b) => Number(pinned.has(b)) - Number(pinned.has(a)));
      }
      probe.set({ note: result.message + " · " + result.elapsedMs + " ms", failed: false, ids });
    } catch (err) {
      if (!disposed && ticket === revision)
        probe.set({ note: err instanceof Error ? err.message : String(err), failed: true, ids: [] });
    } finally {
      if (!disposed && ticket === revision) checking.set(null);
    }
  }

  function probeControls(id: ProbeService) {
    const locked = busy() || !!checking() || !props.snapshot || props.readError;
    const result = probe();
    return <View style={{ gap: 6 }}>
      <View style={{ ...row, flexWrap: "wrap", gap: 6 }}>
        <Action theme={t} compact bordered label={checking() === "test" ? "连接中…" : "测试连接"}
          disabled={locked} onPress={() => void check(id, false)} />
        {id === "novelai" ? null :
          <Action theme={t} compact bordered label={checking() === "models" ? "获取中…" : "获取模型"}
            disabled={locked} onPress={() => void check(id, true)} />}
        <Text style={{ fontSize: 11, color: t.muted }}>
          {id === "novelai" ? "仅检查地址可达性，不发送密钥。模型使用内置列表。" : "只读模型目录，不生成内容，不保存配置。"}
        </Text>
      </View>
      {result ? <Text style={{ color: result.failed ? t.alert : t.ink, fontSize: 12 }}>{result.note}</Text> : null}
      {result?.ids.length ? <>
        <View style={{ ...row, gap: 6, flexWrap: "wrap" }}>
          <Input testID="api-model-filter" accessibilityLabel="筛选模型" placeholder="筛选模型 ID"
            value={filter()} onChange={({value}) => { filter.set(value); page.set(0); }}
            style={{ ...inputFieldStyle(t), width: 180 }} />
          <Text style={{ fontSize: 11, color: t.muted }}>
            {id === "chat" ? "点击模型填入，保存后生效" : "优先列出内置模型，目录不代表生图权限"}
          </Text>
        </View>
        {() => <View style={{ gap: 4 }}>
          {matching().slice(page()*6, page()*6+6).map(model =>
            id === "chat" ? <Action theme={t} compact bordered label={model}
              selected={chatModel.value() === model} onPress={() => chatModel.set(model)} /> :
              <View style={{ ...row, gap: 6 }}>
                {liveModels[id].some(v => v === model) ? <StatusBadge theme={t} label="内置" tone="accent" /> : null}
                <Text style={{ fontSize: 12, color: t.ink, userSelect: "text", flex: 1 }}>{model}</Text>
              </View>)}
          {!matching().length ? <Text style={{ fontSize: 11, color: t.muted }}>没有匹配的模型</Text> : null}
          {matching().length > 6 ? <View style={{ ...row, gap: 6 }}>
            <Action theme={t} compact bordered label="上一页" disabled={!page()} onPress={() => page.update(n => n-1)} />
            <Text style={{ fontSize: 11, color: t.muted }}>{(page()+1) + " / " + Math.ceil(matching().length/6)}</Text>
            <Action theme={t} compact bordered label="下一页" disabled={(page()+1)*6 >= matching().length}
              onPress={() => page.update(n => n+1)} />
          </View> : null}
        </View>}
      </> : null}
    </View>;
  }

  function selectSection(next: SettingsSection) {
    if (next === active() || busy()) return;
    keyDraft.set("");
    showKey.set(false);
    expanded.set(false);
    feedback.set(null);
    resetProbe();
    active.set(next);
  }

  async function update(
    id: Service | "chat" | "storage",
    request: () => Promise<ApiSettingsSnapshot>,
    message: string,
  ) {
    if (busy() || active() !== id || !props.snapshot || props.readError) return;
    resetProbe();
    busy.set(true);
    props.onBusy(true);
    feedback.set(null);
    try {
      const snap = await request();
      props.onSnapshot(snap);
      if (disposed) return;
      keyDraft.set("");
      showKey.set(false);
      if (id === "chat") {
        chatBase.reset();
        chatModel.reset();
      } else if (id !== "storage") {
        const fields = drafts[id];
        fields.base.reset();
        fields.account.reset();
        fields.maxCost.reset();
        fields.budget.reset();
      }
      feedback.set({text: message, ok: true});
      props.onNotify?.(message);
    } catch (e) {
      if (!disposed) feedback.set({text: e instanceof Error ? e.message : String(e), ok: false});
    } finally {
      if (!disposed) busy.set(false);
      props.onBusy(false);
    }
  }

  function saveImage(id: Service, clearKey = false) {
    const fields = drafts[id];
    return update(id, () => props.studio.saveImageApi({
      provider: id,
      baseUrl: fields.base.value().trim() || undefined,
      apiKey: clearKey ? undefined : keyDraft().trim() || undefined,
      clearKey,
      accountId: id === "novelai" ? fields.account.value().trim() : undefined,
      maxCost: fields.maxCost.value().trim(),
      budget: fields.budget.value().trim(),
    }), clearKey ? `已清除 ${serviceNames[id]} 已保存密钥` : `已保存 ${serviceNames[id]} 配置（即时生效）`);
  }

  function clearImage(id: Service) {
    return update(id, () => props.studio.clearImageApi(id), `已清除 ${serviceNames[id]} 本机保存的配置与密钥`);
  }

  function saveChat(clearKey = false) {
    return update("chat", () => props.studio.saveChatApi({
      baseUrl: chatBase.value().trim(),
      model: chatModel.value().trim(),
      apiKey: clearKey ? undefined : keyDraft().trim() || undefined,
      clearKey,
    }), clearKey ? "已清除对话模型已保存密钥" : "已保存对话模型配置（不会自动联网）");
  }

  function clearChat() {
    return update("chat", () => props.studio.clearChatApi(), "已清除对话模型本机保存的配置与密钥");
  }

  const inputStyle = {
    ...inputFieldStyle(t),
    height: 34,
  };

  function statusPill(configured: boolean) {
    return <StatusBadge theme={t} label={configured ? "已配置" : "待配置"} tone={configured ? "ok" : "alert"} dot />;
  }

  function navItem(
    id: SettingsSection,
    label: string,
    accessibilityLabel: string,
    configured?: boolean,
  ) {
    const selected = computed(() => active() === id);
    return (
      <ListItem
        theme={t}
        label={label}
        accessibilityLabel={accessibilityLabel}
        selected={selected()}
        disabled={busy()}
        dotColor={configured !== undefined ? (configured ? t.ok : t.muted) : undefined}
        dotOpacity={configured ? 1 : 0.45}
        onPress={() => selectSection(id)}
      />
    );
  }

  const destination = signal("");
  async function folder(pick:boolean) {
    if (busy()) return;
    busy.set(true); props.onBusy(true);
    try {
      if (pick) {
        const path=await props.studio.chooseDirectory();
        if (path && !disposed) destination.set(path);
      } else await props.studio.openData();
    } catch {feedback.set({text:"无法打开目录，请检查权限或手动填写路径",ok:false});}
    finally {busy.set(false);props.onBusy(false);}
  }

  function storage(s:ApiSettingsSnapshot) {
    return <View style={{gap:12}}>
      <Text style={{fontSize:16,fontWeight:600,color:t.ink}}>生成与存储</Text>
      <View style={{...panelStyle(t),gap:6}}>
        <View style={{...row,justifyContent:"space-between"}}>
          <Text style={{fontSize:13,color:t.ink,fontWeight:600}}>生成前确认</Text>
          <IosSwitch theme={t} label="生成前确认" disabled={busy()} checked={s.confirmGeneration} onChange={value=>
            void update("storage",()=>props.studio.confirmGeneration(value),value?"已开启生成前确认":"已开启一键生成")}/>
        </View>
        <Text style={{fontSize:12,color:t.muted}}>关闭后点击生成即发送提示词和已选参考图，仍检查预算。助手权限不变。</Text>
      </View>
      <View style={{...panelStyle(t),gap:9}}>
        <View style={{...row,justifyContent:"space-between"}}>
          <Text style={{fontSize:13,color:t.ink,fontWeight:600}}>数据目录</Text>
          <Action compact bordered theme={t} label="打开目录" disabled={busy()} onPress={()=>void folder(false)}/>
        </View>
        <Text style={{fontSize:12,color:t.ink,userSelect:"text"}}>{s.dataRoot}</Text>
        <Text style={{fontSize:12,color:t.muted}}>项目、图库、数据库与本机加密配置将一起复制。请退出所有素笺窗口再启动，迁移成功后启用新目录，原件保留。</Text>
        {s.pendingRoot ? <View style={{gap:8}}>
          <Text style={{fontSize:12,color:t.ink,userSelect:"text"}}>{"重启后迁移到 "+s.pendingRoot}</Text>
          <Action theme={t} bordered label="取消迁移" disabled={busy()} onPress={()=>void update("storage",()=>props.studio.moveData(""),"迁移已取消")}/>
        </View>:<View style={{gap:8}}>
          {s.moveMessage?<Text style={{fontSize:12,color:t.ink}}>{s.moveMessage}</Text>:null}
          <Input testID="data-destination" accessibilityLabel="新数据目录" value={destination()} placeholder="选择本地空文件夹或输入新目录的完整路径"
            onChange={({value})=>destination.set(value)} style={inputStyle}/>
          <View style={{...row,gap:8}}>
            <Action theme={t} bordered label="选择文件夹" disabled={busy()} onPress={()=>void folder(true)}/>
            <Action theme={t} primary label="重启后迁移" disabled={busy() || !destination().trim()}
              onPress={()=>void update("storage",()=>props.studio.moveData(destination().trim()),"已安排下次启动时迁移")}/>
          </View>
        </View>}
      </View>
      <Action theme={t} bordered label="清理风格缓存" onPress={()=>{clearStyleCache();feedback.set({text:"风格缓存已清理",ok:true});}}/>
      {feedback()?<Text style={{fontSize:12,color:feedback()!.ok?t.ok:t.alert}}>{feedback()!.text}</Text>:null}
    </View>;
  }

  function renderImageForm(id: Service) {
    const meta = IMAGE_SERVICES.find(item => item.id === id)!;
    const view = findImage(props.snapshot, id);
    const configured = view?.configured ?? false;
    const keyConfigured = view?.keyConfigured ?? false;
    const keySource = view?.keySource ?? "none";
    const canClearSavedKey = keyConfigured && (keySource === "dpapi" || keySource === "session");

    return (
      <View style={{ gap: 12 }}>
        <View style={{ ...row, justifyContent: "space-between", alignItems: "flex-start", flexWrap: "wrap", gap: 10 }}>
          <View style={{ gap: 3 }}>
            <Text style={{ fontSize: 16, fontWeight: 600, color: t.ink }}>{serviceNames[id]}</Text>
            <Text style={{ fontSize: 12, color: t.muted, userSelect: "text" }}>{view?.baseUrl || meta.host}</Text>
          </View>
          <View style={{ ...row, gap: 8 }}>
            {statusPill(configured)}
          </View>
        </View>

        <View style={{ ...panelStyle(t), gap: 6 }}>
          <View style={{ ...row, justifyContent: "space-between", flexWrap: "wrap", gap: 5 }}>
            <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>当前状态</Text>
            <Text style={{ fontSize: 11, color: t.muted }}>
              {KEY_SOURCE_LABELS[keySource] ?? keySource}
            </Text>
          </View>
          <Text style={{ fontSize: 12, color: configured ? t.ok : t.inkSoft, lineHeight: 18 }}>
            {view?.message ?? "正在读取本机配置…"}
          </Text>
        </View>

        <View style={{ ...panelStyle(t), gap: 12 }}>
          <View style={{ gap: 5 }}>
            <Text style={{fontSize:12,fontWeight:600,color:t.ink}}>第三方中转 · Base URL</Text>
            <Input testID="image-base-url" accessibilityLabel="中转地址" autoCorrect={false} autoCapitalize="none"
              value={drafts[id].base.value()} placeholder={"留空使用官方 · "+meta.host}
              style={inputStyle}
              onChange={({value})=>{resetProbe(); drafts[id].base.set(value); keyDraft.set(""); showKey.set(false);}}/>
            <Text style={{fontSize:11,color:t.muted}}>仅支持兼容官方协议的 HTTPS 地址。中转使用独立密钥，清空地址并保存可切回官方。</Text>
          </View>
          <View style={{ gap: 5 }}>
            <View style={{ ...row, justifyContent: "space-between", flexWrap: "wrap", gap: 5 }}>
              <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>API Key</Text>
              <View style={{ ...row, gap: 6 }}>
                <Action
                  theme={t}
                  compact
                  bordered
                  label={showKey() ? "隐藏" : "显示"}
                  onPress={() => showKey.update(v => !v)}
                />
                {canClearSavedKey ? (
                  <Action
                    theme={t}
                    compact
                    bordered
                    label="清除密钥"
                    disabled={busy() || drafts[id].base.value().trim() !== (view?.baseUrl ?? "")}
                    onPress={() => void saveImage(id, true)}
                  />
                ) : null}
              </View>
            </View>
            <Input
              readonly={busy()}
              testID="api-key-input"
              accessibilityLabel={`${serviceNames[id]} API Key`}
              masked={!showKey()}
              autoCorrect={false}
              autoCapitalize="none"
              autoComplete="off"
              value={keyDraft()}
              placeholder={
                drafts[id].base.value().trim() !== (view?.baseUrl ?? "") ? "请输入新地址的独立密钥" : keyConfigured
                  ? "已保存密钥（留空保持不变，输入则覆盖）"
                  : `请输入 ${serviceNames[id]} API Key`
              }
              onChange={({ value }) => { resetProbe(); keyDraft.set(value); }}
              style={inputStyle}
            />
            <Text style={{ fontSize: 11, color: t.muted }}>
              切换服务时会清空未保存的密钥。已保存的密钥不会回填。
            </Text>
          </View>

          {() => probeControls(id)}
          {id === "novelai" ? (
            <View style={{ gap: 5 }}>
              <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>本地账户代号</Text>
              <Input
                readonly={busy()}
                testID="api-account-input"
                accessibilityLabel="NovelAI 本地账户代号"
                autoCorrect={false}
                autoCapitalize="none"
                value={drafts[id].account.value()}
                placeholder="例如 main-account（仅字母、数字、- 或 _，切勿填密钥）"
                onChange={({ value }) => drafts[id].account.set(value)}
                style={inputStyle}
              />
              <Text style={{ fontSize: 11, color: t.muted }}>
                用于区分不同 NovelAI 账户的本地积分账本，最多 64 位，不得包含 API Key。
              </Text>
            </View>
          ) : null}

          <View style={{ display: "grid", gridTemplateColumns: "repeat(2, minmax(0, 1fr))", gap: 10 }}>
            <View style={{ gap: 5 }}>
              <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>{`单次费用上限（${meta.unit}）`}</Text>
              <Input
                readonly={busy()}
                testID="api-max-cost-input"
                accessibilityLabel="单次费用上限"
                autoCorrect={false}
                autoCapitalize="none"
                value={drafts[id].maxCost.value()}
                placeholder={id === "novelai" ? "例如 20" : "例如 100000"}
                onChange={({ value }) => drafts[id].maxCost.set(value)}
                style={inputStyle}
              />
            </View>
            <View style={{ gap: 5 }}>
              <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>{`累计总预算（${meta.unit}）`}</Text>
              <Input
                readonly={busy()}
                testID="api-budget-input"
                accessibilityLabel="累计总预算"
                autoCorrect={false}
                autoCapitalize="none"
                value={drafts[id].budget.value()}
                placeholder={id === "novelai" ? "例如 500" : "例如 5000000"}
                onChange={({ value }) => drafts[id].budget.set(value)}
                style={inputStyle}
              />
            </View>
          </View>

          <Text style={{ fontSize: 11, color: t.muted, lineHeight: 16 }}>
            {id === "novelai"
              ? "单次上限与总预算均填正整数，且单次上限不能超过总预算。实际费用以服务回执为准。"
              : "1 美元 = 1,000,000 微美元；单次上限与总预算填正整数。GPT Image 与 Nano Banana 共用本地美元账本。"}
          </Text>

          {feedback() ? (
            <View
              style={{
                paddingHorizontal: 10,
                paddingVertical: 7,
                borderRadius: 9,
                backgroundColor: feedback()!.ok ? t.okBg : t.alertBg,
                borderWidth: 1,
                borderColor: feedback()!.ok ? "rgba(30, 122, 80, 0.22)" : t.alertEdge,
              }}
            >
              <Text style={{ fontSize: 11.5, color: feedback()!.ok ? t.ok : t.alert }}>
                {feedback()!.text}
              </Text>
            </View>
          ) : null}

          <View style={{ ...row, gap: 8 }}>
            <Action
              theme={t}
              primary
              pill
              label={busy() ? "正在保存…" : "保存配置"}
              disabled={busy()}
              onPress={() => void saveImage(id, false)}
            />
            <Action
              theme={t}
              bordered
              label="清除本机保存"
              disabled={busy()}
              onPress={() => void clearImage(id)}
            />
          </View>
        </View>

        <View style={{ ...panelStyle(t), gap: 6 }}>
          <Action theme={t} compact bordered label={expanded() ? "收起环境变量" : "查看环境变量（可选）"}
            onPress={() => expanded.update(v => !v)} />
          {expanded() ? <>
          <Text style={{ fontSize: 11, color: t.muted, lineHeight: 16 }}>
            上方保存后即时生效，无需重启。若未在本页保存某字段，将继续回退读取以下本机环境变量：
          </Text>
          {[
            ["API Key", "KEY"],
            ...(id === "novelai" ? [["账户代号", "ACCOUNT"]] : []),
            [`单次上限（${meta.unit}）`, "MAX_COST"],
            [`总预算（${meta.unit}）`, "BUDGET"],
          ].map(([label, suffix]) => (
            <View style={{ ...row, justifyContent: "space-between", flexWrap: "wrap", gap: 5 }}>
              <Text style={{ fontSize: 11.5, color: t.muted }}>{label}</Text>
              <Text style={{ fontSize: 11.5, color: t.ink, userSelect: "text" }}>{`${meta.prefix}_${suffix}`}</Text>
            </View>
          ))}
          </> : null}
        </View>
      </View>
    );
  }

  function renderChatForm(view: ChatApiView | null) {
    const configured = view?.configured ?? false;
    const keyConfigured = view?.keyConfigured ?? false;
    const keySource = view?.keySource ?? "none";
    const canClearSavedKey = keyConfigured && (keySource === "dpapi" || keySource === "session");

    return (
      <View style={{ gap: 12 }}>
        <View style={{ ...row, justifyContent: "space-between", alignItems: "flex-start", flexWrap: "wrap", gap: 10 }}>
          <View style={{ gap: 3 }}>
            <Text style={{ fontSize: 16, fontWeight: 600, color: t.ink }}>对话模型 API</Text>
            <Text style={{ fontSize: 12, color: t.muted }}>OpenAI 兼容 HTTPS Chat Completions 接口</Text>
          </View>
          <View style={{ ...row, gap: 8 }}>
            {statusPill(configured)}
          </View>
        </View>

        <View style={{ ...panelStyle(t), gap: 6 }}>
          <View style={{ ...row, justifyContent: "space-between", flexWrap: "wrap", gap: 5 }}>
            <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>当前状态</Text>
            <Text style={{ fontSize: 11, color: t.muted }}>
              {KEY_SOURCE_LABELS[keySource] ?? keySource}
            </Text>
          </View>
          <Text style={{ fontSize: 12, color: configured ? t.ok : t.inkSoft, lineHeight: 18 }}>
            {view?.message ?? "填写 HTTPS 接口地址、对话模型 ID 与 API Key 后保存"}
          </Text>
        </View>

        <View style={{ ...panelStyle(t), gap: 12 }}>
          <View style={{ gap: 5 }}>
            <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>HTTPS 接口地址</Text>
            <Input
              readonly={busy()}
              testID="chat-base-url-input"
              accessibilityLabel="对话模型 HTTPS 地址"
              autoCorrect={false}
              autoCapitalize="none"
              value={chatBase.value()}
              placeholder="例如 https://api.openai.com/v1"
              onChange={({ value }) => { resetProbe(); chatBase.set(value); keyDraft.set(""); showKey.set(false); }}
              style={inputStyle}
            />
          </View>

          <View style={{ gap: 5 }}>
            <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>对话模型 ID</Text>
            <Input
              readonly={busy()}
              testID="chat-model-input"
              accessibilityLabel="对话模型 ID"
              autoCorrect={false}
              autoCapitalize="none"
              value={chatModel.value()}
              placeholder="例如 gpt-4.1-mini"
              onChange={({ value }) => chatModel.set(value)}
              style={inputStyle}
            />
          </View>

          <View style={{ gap: 5 }}>
            <View style={{ ...row, justifyContent: "space-between", flexWrap: "wrap", gap: 5 }}>
              <Text style={{ fontSize: 12, fontWeight: 600, color: t.ink }}>API Key</Text>
              <View style={{ ...row, gap: 6 }}>
                <Action
                  theme={t}
                  compact
                  bordered
                  label={showKey() ? "隐藏" : "显示"}
                  onPress={() => showKey.update(v => !v)}
                />
                {canClearSavedKey ? (
                  <Action
                    theme={t}
                    compact
                    bordered
                    label="清除密钥"
                    disabled={busy()}
                    onPress={() => void saveChat(true)}
                  />
                ) : null}
              </View>
            </View>
            <Input
              readonly={busy()}
              testID="chat-key-input"
              accessibilityLabel="对话模型 API Key"
              masked={!showKey()}
              autoCorrect={false}
              autoCapitalize="none"
              autoComplete="off"
              value={keyDraft()}
              placeholder={keyConfigured ? "已保存密钥（留空保持不变，输入则覆盖）" : "请输入对话服务 API Key"}
              onChange={({ value }) => { resetProbe(); keyDraft.set(value); }}
              style={inputStyle}
            />
          </View>

          {() => probeControls("chat")}
          <Text style={{ fontSize: 11, color: t.muted, lineHeight: 16 }}>
            仅允许 HTTPS 地址且不得内嵌用户名、密码、查询参数或片段。保存后只进行本地校验与加密存储，不会自动联网或授予生图权限。
          </Text>

          {feedback() ? (
            <View
              style={{
                paddingHorizontal: 10,
                paddingVertical: 7,
                borderRadius: 9,
                backgroundColor: feedback()!.ok ? t.okBg : t.alertBg,
                borderWidth: 1,
                borderColor: feedback()!.ok ? "rgba(30, 122, 80, 0.22)" : t.alertEdge,
              }}
            >
              <Text style={{ fontSize: 11.5, color: feedback()!.ok ? t.ok : t.alert }}>
                {feedback()!.text}
              </Text>
            </View>
          ) : null}

          <View style={{ ...row, gap: 8 }}>
            <Action
              theme={t}
              primary
              pill
              label={busy() ? "正在保存…" : "保存配置"}
              disabled={busy()}
              onPress={() => void saveChat(false)}
            />
            <Action
              theme={t}
              bordered
              label="清除本机保存"
              disabled={busy()}
              onPress={() => void clearChat()}
            />
          </View>
        </View>
      </View>
    );
  }

  return (
    <View
      style={{
        flex: 1,
        minHeight: 0,
        flexDirection: "row",
        marginTop: LAYOUT.topGap,
        marginHorizontal: LAYOUT.pageMargin,
        marginBottom: LAYOUT.pageMargin,
        gap: LAYOUT.islandGap,
      }}
    >
      {/* Left Navigation Column */}
      <View
        style={{
          ...glassIslandStyle(t, t.islandRadius, true),
          width: 200,
          overflow: "hidden",
        }}
      >
        <View style={{ padding: LAYOUT.pagePad, borderBottomWidth: 1, borderColor: t.edge, gap: 4 }}>
          <Text style={pageTitleStyle(t)}>配置设置</Text>
          <Text style={{ fontSize: 11, color: t.muted }}>
            {props.snapshot?.storageLabel ?? "读取本机配置中…"}
          </Text>
        </View>

        <Scroll style={{ flex: 1 }} contentStyle={{ padding: 10, gap: 14 }}>
          <View style={{ gap: 4 }}>
            <Text style={{ fontSize: 10.5, fontWeight: 600, color: t.muted, paddingHorizontal: 8 }}>
              图像生成 API
            </Text>
            {IMAGE_SERVICES.map(item =>
              navItem(
                item.id,
                serviceNames[item.id],
                `配置 ${serviceNames[item.id]}`,
                findImage(props.snapshot, item.id)?.configured ?? false,
              ),
            )}
          </View>

          <View style={{ gap: 4 }}>
            <Text style={{ fontSize: 10.5, fontWeight: 600, color: t.muted, paddingHorizontal: 8 }}>
              对话与助手 API
            </Text>
            {navItem("chat", "对话模型 API", "配置对话模型 API", props.snapshot?.chat.configured ?? false)}
          </View>

          {navItem("storage","生成与存储","生成与存储")}
          {props.sample && props.renderCompatRules ? (
            <View style={{ gap: 4 }}>
              <Text style={{ fontSize: 10.5, fontWeight: 600, color: t.muted, paddingHorizontal: 8 }}>
                离线演示
              </Text>
              {navItem("compat", "NovelAI 离线兼容规则", "配置离线兼容规则")}
            </View>
          ) : null}
        </Scroll>

        <View style={{ padding: 10, borderTopWidth: 1, borderColor: t.edge }}>
          <Action theme={t} bordered label="返回工作台" disabled={busy()} onPress={props.onBack} />
        </View>
      </View>

      {/* Right Settings Form Column */}
      <View
        style={{
          ...glassIslandStyle(t, t.islandRadius, true),
          flex: 1,
          minWidth: 0,
          overflow: "hidden",
        }}
      >
        <Scroll style={{ flex: 1 }} contentStyle={{ padding: 18, gap: 14 }}>
          {() => {
            const sec = active();
            if (sec === "compat" && props.renderCompatRules) {
              return (
                <View style={{ gap: 12 }}>
                  <View style={{ ...row, justifyContent: "space-between", flexWrap: "wrap", gap: 5 }}>
                    <Text style={{ fontSize: 16, fontWeight: 600, color: t.ink }}>NovelAI 离线兼容规则</Text>
                  </View>
                  {props.renderCompatRules()}
                </View>
              );
            }
            if (props.readError) return <View style={{gap:10}}>
              <Text style={{color:t.alert}}>无法读取本机 API 配置，请重试。</Text>
              <Action theme={t} label="重新读取" bordered onPress={props.onRetry} />
            </View>;
            if (!props.snapshot) return <Text style={{color:t.muted}}>正在读取本机配置…</Text>;
            if (sec === "storage") return storage(props.snapshot);
            if (sec === "chat") return renderChatForm(props.snapshot?.chat ?? null);
            return renderImageForm(sec as Service);
          }}
        </Scroll>
      </View>
    </View>
  );
}
