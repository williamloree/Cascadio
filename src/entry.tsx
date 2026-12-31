import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { Main } from "./Main";
import { Mini } from "./Mini";
import "./index.css";

const mini = new URLSearchParams(location.search).has("mini");
// A file dropped beside its place would open instead of the application.
for (const type of ["dragover", "drop"]) window.addEventListener(type, (e) => e.preventDefault());

createRoot(document.getElementById("root")!).render(<StrictMode>{mini ? <Mini /> : <Main />}</StrictMode>);
