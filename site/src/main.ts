import "./styles.css";
import { startStory } from "./story/story.ts";
import { systemOf } from "./story/system.ts";

const year = document.getElementById("year");
if (year) year.textContent = String(new Date().getFullYear());

// Before the story measures the page: the visitor's own system comes first, with the dark button.
const own = document.querySelector(`[data-system="${systemOf(navigator.platform)}"]`);
own?.parentElement?.prepend(own);

const root = document.documentElement;
try {
  // The head script gives up waiting after 4 s; past that the plain page is already showing.
  if (root.classList.contains("js")) startStory();
  root.dataset["story"] = "on";
} catch (error) {
  root.classList.remove("js", "motion");
  console.error(error);
}
