import { createRoot } from "react-dom/client";
import "@excalidraw/excalidraw/index.css";
import "./style.css";
import Editor from "./Editor.jsx";
import Home from "./Home.jsx";

// /?file=PATH opens that drawing; / lists them.
const file = new URLSearchParams(location.search).get("file");
createRoot(document.getElementById("root")).render(file ? <Editor path={file} /> : <Home />);
