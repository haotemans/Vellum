import { cleanup, computed, Scroll, signal, Text, View } from "nsh";
import type { JSX } from "nsh/jsx-runtime";
import { Button, Input } from "nsh/base";
import {
  type ApiSettingsSnapshot,
  type ChatApiView,
  type ImageApiView,
  type Studio,
} from "huige-native";
import { serviceNames, type Service } from "./liveGeneration";
import { Action, glassIslandStyle, panelStyle, row, type ThemePalette } from "./ui";

export type SettingsSection = Service | "chat" | "compat";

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

  function selectSection(next: SettingsSection) {
    if (next === active() || busy()) return;
    keyDraft.set("");
    showKey.set(false);
    expanded.set(false);
    feedback.set(null);
    active.set(next);
  }

  async function update(
    id: Service | "chat",
    request: () => Promise<ApiSettingsSnapshot>,
    message: string,
  ) {
    if (busy() || active() !== id || !props.snapshot || props.readError) return;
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
      } else {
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
    height: 36,
    paddingHorizontal: 10,
    borderRadius: 9,
    borderWidth: 1,
    borderColor: t.edge,
    backgroundColor: t.inputBg,
    fontSize: 12.5,
    color: t.ink,
  };

  function statusPill(configured: boolean) {
    return (
      <View
        style={{
          paddingHorizontal: 9,
          paddingVertical: 3,
          borderRadius: 999,
          backgroundColor: configured ? t.okBg : t.alertBg,
          borderWidth: 1,
          borderColor: configured ? "rgba(30, 122, 80, 0.22)" : t.alertEdge,
        }}
      >
        <Text style={{ fontSize: 11, fontWeight: 600, color: configured ? t.ok : t.alert }}>
          {configured ? "已配置" : "待配置"}
        </Text>
      </View>
    );
  }

  function navItem(
    id: SettingsSection,
    label: string,
    accessibilityLabel: string,
    configured?: boolean,
  ) {
    const selected = computed(() => active() === id);
    return (
      <Button
        accessibilityLabel={accessibilityLabel}
        selected={selected()}
        disabled={busy()}
        onPress={() => selectSection(id)}
        style={{
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          paddingHorizontal: 10,
          paddingVertical: 8,
          borderRadius: 10,
          borderWidth: 1,
          borderColor: selected() ? t.purple : "transparent",
          backgroundColor: selected() ? t.tint : "transparent",
          gap: 8,
        }}
      >
        <Text
          style={{
            fontSize: 12.5,
            fontWeight: selected() ? 600 : 500,
            color: selected() ? t.purple : t.ink,
          }}
        >
          {label}
        </Text>
        {configured !== undefined ? (
          <View
            style={{
              width: 7,
              height: 7,
              borderRadius: 99,
              backgroundColor: configured ? t.ok : t.muted,
              opacity: configured ? 1 : 0.45,
            }}
          />
        ) : null}
      </Button>
    );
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
              onChange={({value})=>{drafts[id].base.set(value); keyDraft.set(""); showKey.set(false);}}/>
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
              onChange={({ value }) => keyDraft.set(value)}
              style={inputStyle}
            />
            <Text style={{ fontSize: 11, color: t.muted }}>
              切换服务时会清空未保存的密钥。已保存的密钥不会回填。
            </Text>
          </View>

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
              onChange={({ value }) => chatBase.set(value)}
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
              onChange={({ value }) => keyDraft.set(value)}
              style={inputStyle}
            />
          </View>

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
        marginTop: 10,
        marginHorizontal: 12,
        marginBottom: 12,
        gap: 12,
      }}
    >
      {/* Left Navigation Column */}
      <View
        style={{
          ...glassIslandStyle(t, 18, true),
          width: 200,
          overflow: "hidden",
        }}
      >
        <View style={{ padding: 14, borderBottomWidth: 1, borderColor: t.edge, gap: 4 }}>
          <Text style={{ fontSize: 14.5, fontWeight: 600, color: t.ink }}>配置设置</Text>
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
          ...glassIslandStyle(t, 18, true),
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
            if (sec === "chat") return renderChatForm(props.snapshot?.chat ?? null);
            return renderImageForm(sec as Service);
          }}
        </Scroll>
      </View>
    </View>
  );
}
