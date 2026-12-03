import "@fontsource-variable/newsreader/opsz-italic.css";
import { mount } from "svelte";
import Palette from "./Palette.svelte";

const palette = mount(Palette, { target: document.getElementById("palette")! });

export default palette;
