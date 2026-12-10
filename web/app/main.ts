import { mount } from "svelte";
import "@fontsource-variable/open-sans/wght.css";
import "@fontsource-variable/open-sans/wght-italic.css";
import "./app.css";
import "./features/settings/themes.css";
import App from "./workspace/App.svelte";

const target = document.getElementById("app");
if (!target) throw new Error("index.html has no #app element");

mount(App, { target });
