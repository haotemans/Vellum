import { mount } from "nsh";
import { Studio } from "huige-native";
import { Workbench } from "../src/Workbench";

// Exercise the normal inspector with an isolated store that forbids generation.
const studio = Studio.scratch();
mount(() => <Workbench studio={studio} />);
