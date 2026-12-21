// Native calls use the real adapter and a disposable SQLite database.
import { mount } from "nsh";
import { Studio } from "huige-native";
import { ComicWorkspace } from "../src/ComicWorkspace";
import { THEMES } from "../src/ui";
const studio = Studio.scratch();
mount(() => <ComicWorkspace studio={studio} theme={THEMES.apple} />);
