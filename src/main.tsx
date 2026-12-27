import React from "react";
import ReactDOM from "react-dom/client";
import "./styles.css";
import { Overlay } from "./Overlay";
import { Settings } from "./Settings";

const isOverlay = window.location.hash === "#overlay";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>{isOverlay ? <Overlay /> : <Settings />}</React.StrictMode>,
);
