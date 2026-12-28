import React from "react";
import ReactDOM from "react-dom/client";
import { App } from "./App";
import { carryOverSettings } from "./oldName";
import "@fontsource-variable/atkinson-hyperlegible-next/wght.css";
import "@fontsource-variable/atkinson-hyperlegible-mono/wght.css";
import "./motion/motion.css";
import "./styles.css";

carryOverSettings(localStorage);

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
