import { mount } from "svelte";
import "@fontsource-variable/onest";
import "@xterm/xterm/css/xterm.css";
import "./fonts/fonts.css";
import "./app.css";
import App from "./App.svelte";
import { app } from "./lib/state.svelte.ts";

// Settings first, so the page never shows in the wrong theme.
app.loadSettings().then(() => mount(App, { target: document.getElementById("app")! }));
