import "./compat";
import { mount } from "svelte";
import "../styles/tokens.css";
import "../styles/fonts.css";
import "../styles/base.css";
import "../styles/themes.css";
import "../styles/tools.css";
import "./phone.css";
import "./saver.css";
import PhoneApp from "./PhoneApp.svelte";

export default mount(PhoneApp, { target: document.getElementById("app")! });
