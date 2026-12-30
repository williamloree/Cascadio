import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { Main } from "./Main";
import { Mini } from "./Mini";
import "./index.css";

const mini = new URLSearchParams(location.search).has("mini");
createRoot(document.getElementById("root")!).render(<StrictMode>{mini ? <Mini /> : <Main />}</StrictMode>);
