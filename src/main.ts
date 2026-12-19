import { mount } from "svelte";
import "@fontsource-variable/onest";
import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/700.css";
import "@xterm/xterm/css/xterm.css";
import "./app.css";
import App from "./App.svelte";

mount(App, { target: document.getElementById("app")! });
