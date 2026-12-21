"""Linux-only real App.tsx headless smoke. Uses a fresh, disposable profile."""
from pathlib import Path
import os
import sqlite3
import subprocess
import sys
import tempfile


def main():
    if sys.platform != "linux":
        raise SystemExit("Requires Linux XDG isolation; do not run on a personal profile.")
    app = Path(__file__).resolve().parents[1]
    with tempfile.TemporaryDirectory(prefix="huige-test-entry-") as tmp:
        data = Path(tmp) / "data"
        env = dict(os.environ, XDG_DATA_HOME=str(data))
        env.pop("HUIGE_OFFLINE_SAMPLE", None)
        # This is a production-entry offline test, never inherit a real provider credential.
        env = {k: v for k, v in env.items() if not k.startswith(("HUIGE_GPT_IMAGE_", "HUIGE_NOVELAI_IMAGE_", "HUIGE_GEMINI_IMAGE_"))}
        target = Path(env.get("CARGO_TARGET_DIR") or (Path(tmp) / "target"))
        if not target.is_absolute() or (target / "debug/portable.flag").exists():
            raise SystemExit("Use an absolute, non-portable isolated test target.")
        env["CARGO_TARGET_DIR"] = str(target)

        def steps(script, *, sample=False):
            subprocess.run(
                ["nsh", "test", "App.tsx"],
                cwd=app,
                env={**env, "HUIGE_OFFLINE_SAMPLE": "1"} if sample else env,
                input='await app.waitUntil(() => app.enabled("positive"));\n' + script,
                text=True,
                check=True,
            )

        steps("""
if (!app.shows("text:离线测试 · 退出清空")) throw Error("missing sample label");
await app.type("positive", "山");
await app.waitUntil(() => app.enabled("label:生成测试色卡"));
await app.keyboard.press("mod+shift+g");
await app.waitFor("label:离线测试色卡 · v1");
if (!app.shows("output-preview")) throw Error("missing sample chart");
""", sample=True)
        if (data / "Huige").exists():
            raise RuntimeError("sample touched the normal profile")

        steps("""
if (app.shows("text:离线测试 · 退出清空") || app.shows("label:生成测试色卡"))
  throw Error("sample controls enabled in normal mode");
if (app.shows("label:twilight_station_01.png")) throw Error("diagnostic assets leaked into normal workspace");
if (app.enabled("label:生成图像") || !app.shows("text:NovelAI 官方 · 未配置这个图像服务的独立 API Key"))
  throw Error("unconfigured official service must not appear available");
await app.type("label:搜索标签", "landscape");
if (app.value("label:搜索标签") !== "landscape") throw Error("tag input remounted during typing");
await app.clear("positive");
await app.type("positive", "雪山，暮色");
await app.waitUntil(() => app.enabled("label:撤销最近的提示词修改"));
await app.keyboard.press("mod+shift+g");
await app.wait(250);
if (app.shows("output-preview")) throw Error("sample command leaked");
await app.press("label:GPT Image");
await app.waitFor("model-draft-positive");
if (app.value("model-draft-positive") !== "") throw Error("switch copied prior prompt across services");
await app.type("model-draft-positive","小船");
await app.press("label:Nano Banana");
await app.waitFor("model-draft-positive");
if (app.value("model-draft-positive") !== "") throw Error("Gemini inherited another draft");
await app.press("label:GPT Image");
await app.waitUntil(() => app.value("model-draft-positive") === "小船");
await app.press("label:NovelAI");
await app.waitUntil(() => app.value("positive") === "雪山，暮色");
await app.press("label:漫画");
await app.waitUntil(() => app.enabled("label:+ 分镜"));
await app.keyboard.press("mod+shift+n");
await app.waitFor("text:第 1 幕 · 分镜 1 · 对白布局");
await app.type("comic-note","独立验收");
if (app.enabled("label:插画")) throw Error("comic draft was not protected");
await app.keyboard.press("mod+s");
await app.waitUntil(() => app.enabled("label:+ 分镜"));
""")
        steps("""
if (app.value("positive") !== "雪山，暮色") throw Error("prompt lost on process restart");
await app.press("label:漫画");
await app.waitUntil(() => app.value("comic-note") === "独立验收");
await app.waitFor("text:第 1 幕 · 分镜 1 · 对白布局");
""")
        db = data / "Huige/projects/storyboard.sqlite"
        conn = sqlite3.connect(db.as_uri() + "?mode=ro", uri=True)
        try:
            n = conn.execute("SELECT count(*) FROM generation_events").fetchone()[0]
        finally:
            conn.close()
        if n or (data / "Huige/assets/gallery/outputs").exists():
            raise RuntimeError("normal mode produced image work")
        print("PASS: explicit sample isolated; normal prompt, comic panel and note survive restart; zero jobs.")


if __name__ == "__main__":
    main()
