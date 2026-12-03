import "@fontsource-variable/newsreader/opsz-italic.css";
import "./app.css";
import { mount } from "svelte";
import App from "./App.svelte";

async function start() {
  // In a browser, `?mock` stands in for the app (dev server only: not in the built app).
  if (import.meta.env.DEV && new URLSearchParams(location.search).has("mock")) {
    const { install } = await import("./lib/mock");
    await install();
  }
  mount(App, { target: document.getElementById("app")! });
}

void start();
