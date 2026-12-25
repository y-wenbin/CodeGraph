import { writeFileSync } from "node:fs";
import { motionCss } from "./css.ts";

writeFileSync(new URL("./motion.css", import.meta.url), motionCss());
