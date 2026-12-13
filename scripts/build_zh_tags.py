"""Regenerate the offline Danbooru glossary. Python 3.11+, no external packages."""
import csv
import io
import re
from pathlib import Path
from urllib.request import urlopen

REVISION = "0f871f5dfb03ee1585cb733f011041fb3bfea77d"
BASE = f"https://raw.githubusercontent.com/amenorira/danbooru-tags-data-zh/{REVISION}/tags/"
DEST = Path(__file__).resolve().parents[1] / "crates/huige-core/data"

# Preferred display name first, followed by search synonyms. Distinguish
# camera position, framing and where a character is actually looking.
TERMS = {
    "1girl": "一名女性|一个女孩|一位女生",
    "1boy": "一名男性|一个男孩|一位男生",
    "lens_eye": "镜头状眼睛|相机眼",
    "pantyshot": "内裤走光",
    "fisheye": "鱼眼镜头|鱼眼",
    "photorealistic": "照片级写实|照相写实|超写实",
    "cityscape": "城市风光|城市景观|城市风景",
    "overcast": "阴天|阴沉天空",
    "cloudy_sky": "多云天空|云层",
    "rain": "下雨|雨天|雨",
    "sunset": "日落|夕阳|落日",
    "golden_hour": "黄金时刻|日出日落时分",
    "soft_focus": "柔焦",
    "chiaroscuro": "明暗对照法|明暗对比",
    "silhouette": "剪影|人物剪影",
    "pointing_at_viewer": "指向镜头|指向观者",
    "floating_hair": "飘起的头发|发丝飘动",
    "glowing_eyes": "双眼发光|发光的眼睛",
    "multiple_views": "多视图|多角度展示",
    "dynamic_pose": "动态姿势|动感姿势",
    "medium_hair": "中长发|中发",
    "solo": "单人|单人画面",
    "cowboy_shot": "大腿以上取景|牛仔镜头|牛仔构图|美式中景",
    "dutch_angle": "倾斜构图|荷兰角|倾斜镜头|斜构图",
    "from_below": "仰拍|低机位|仰视角度",
    "from_above": "俯拍|高机位|俯视角度",
    "from_behind": "背面视角|背影|从背后拍摄",
    "from_side": "侧面视角|侧拍",
    "straight-on": "正面视角|正面取景",
    "profile": "正侧脸|侧脸",
    "upper_body": "上半身|半身像|半身",
    "full_body": "全身|全身像|全身照",
    "lower_body": "下半身取景|下半身",
    "head_out_of_frame": "头部在画面外|头部出框",
    "wide_shot": "远景|全景镜头",
    "very_wide_shot": "大远景|极远景",
    "close-up": "特写|近距离特写",
    "looking_at_viewer": "看向镜头|直视镜头|看向观者|看向观众",
    "facing_viewer": "面向镜头|正对镜头",
    "eye_contact": "角色对视|对视|四目相对",
    "looking_up": "抬眼向上看|向上看|仰望",
    "looking_down": "向下看|垂眸",
    "looking_back": "回头看|回眸",
    "looking_to_the_side": "看向一侧|侧目",
    "one_eye_closed": "单眼闭合|眨一只眼|眨眼",
    "perspective": "透视构图|透视",
    "foreshortening": "透视缩短|透视收缩",
    "pov": "第一人称视角|主观视角",
    "backlighting": "逆光|背光",
    "blurry_background": "背景虚化|背景模糊|虚化背景",
    "blurry_foreground": "前景虚化|前景模糊|虚化前景",
    "bokeh": "焦外光斑|散景|焦外散景",
    "dappled_sunlight": "斑驳日光|树影光斑|林间光斑|斑驳阳光",
    "sunbeam": "云隙光|耶稣光|薄明光线",
    "light_rays": "光束|光线",
    "light_particles": "漂浮光点|光粒子",
    "lens_flare": "镜头光晕|镜头眩光",
    "motion_blur": "运动模糊|动态模糊",
    "chromatic_aberration": "色差|色散|彩边",
    "flat_color": "平涂|平涂上色",
    "limited_palette": "限定配色|有限色板",
    "colorful": "色彩鲜艳|五彩缤纷",
    "greyscale": "灰度图|灰阶",
    "monochrome": "单色画面|单色",
    "lineart": "线稿|线描",
    "hair_between_eyes": "眉间碎发|两眼之间的发束",
    "hair_intakes": "两侧拱起的刘海|进气口刘海",
    "two_side_up": "半扎双马尾|两侧束发",
    "hime_cut": "公主切|姬发式",
    "jitome": "半睁冷眼|死鱼眼",
    "sidelocks": "脸侧发束|鬓发",
    "hair_over_one_eye": "头发遮住一只眼|单眼遮发",
    "multicolored_hair": "多色头发|多色发",
    "gradient_hair": "渐变发色|渐变发",
    "twintails": "双马尾|双马尾辫",
    "shirt": "衬衫",
    "parted_lips": "双唇微启",
    "open_clothes": "衣襟敞开",
    "hair_bow": "蝴蝶结发饰",
    "very_long_hair": "超长发|超长头发",
    "short_hair": "短发|短头发",
    "long_hair": "长发|长头发",
    "speech_bubble": "对话气泡|对白框|对话框",
    "closed_mouth": "双唇闭合|闭嘴",
    "male_focus": "男性主体|以男性为主",
    "simple_background": "简洁背景|简单背景",
}
for color, zh in zip("blue red green purple brown yellow black pink grey orange white".split(),
                     "蓝红绿紫棕黄黑粉灰橙白", strict=True):
    TERMS[color + "_eyes"] = f"{zh}瞳|{zh}眼|{zh}色眼睛|{zh}色瞳孔"

def build():
    lines = []
    seen = set()
    for category in ("general", "character", "artist"):
        with urlopen(BASE + category + ".csv", timeout=60) as response:
            rows = csv.DictReader(io.TextIOWrapper(response, encoding="utf-8-sig"))
            for row in rows:
                name = row["tag"]
                count = int(row["count"])
                if count <= 0:
                    continue
                original = row["zh"].strip()
                labels = row["aliases"].split("|")
                if category == "general" and name in TERMS:
                    seen.add(name)
                    preferred, *synonyms = TERMS[name].split("|")
                    labels = synonyms + labels
                    if name in {"hair_intakes", "pantyshot", "photorealistic", "perspective"}:
                        original = ""
                    if name == "hair_intakes":
                        labels = [word for word in labels if word != "排气孔"]
                else:
                    preferred = original
                # Keep pen names searchable. Only display confirmed artist names.
                if category == "artist" and name not in {"yoneyama_mai", "takeuchi_takashi", "yamamoto_souichirou"}:
                    preferred = ""
                # Untranslated handles and kana are searchable, never presented as Chinese.
                if preferred == name or not re.search(r"[一-鿿]", preferred) or re.search(r"[ぁ-ヿ]", preferred):
                    preferred = ""
                if category == "general" and re.fullmatch("[黑白红橙粉棕灰金绿蓝紫]发", preferred):
                    labels += [preferred[0] + "色头发", preferred[0] + "色发丝", preferred[0] + "头发"]
                fields = [category, name, preferred, str(count)]
                keys = {name.lower(), preferred.lower(), ""}
                for label in [original, *labels]:
                    label = label.strip()
                    if label.lower() not in keys:
                        fields.append(label)
                        keys.add(label.lower())
                if any(any(c in field for c in "\r\n\t") for field in fields):
                    raise ValueError(name)
                lines.append("\t".join(fields))
    if missing := TERMS.keys() - seen:
        raise ValueError(missing)
    (DEST / "tags-zh.tsv").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")

if __name__ == "__main__":
    build()
