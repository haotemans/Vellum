import { mount, signal } from "nsh";
import { Studio, type ApiSettingsSnapshot } from "huige-native";
import { ApiSettings } from "../src/ApiSettings";
import { THEMES } from "../src/ui";

// Offline fixture. Only the probe method is exercised, no transport or real credentials.
const snapshot = signal<ApiSettingsSnapshot | null>(null);
const studio = {
  async probeApi(provider: string, _base: string, _draft: string, list: boolean) {
    return { message: list ? "目录已读取" : "连接成功", elapsedMs: 24,
      models: !list ? [] : provider === "chat" ? ["demo-chat"] :
        ["gpt-image-2.6-flare", "b", "c", "d", "e", "f", "last-model"] };
  },
} as Studio;
mount(() => {
  void Studio.scratch().apiSettings().then(s => snapshot.set(s));
  return <ApiSettings studio={studio} snapshot={snapshot()} initial="gpt_image" theme={THEMES.apple}
    onSnapshot={snapshot.set} onBack={() => {}} onBusy={() => {}} readError={false} onRetry={() => {}} />;
});
