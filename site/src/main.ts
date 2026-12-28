import "./styles.css";
import { startStory } from "./story/story.ts";

const year = document.getElementById("year");
if (year) year.textContent = String(new Date().getFullYear());

const root = document.documentElement;
try {
  // The head script gives up waiting after 4 s; past that the plain page is already showing.
  if (root.classList.contains("js")) startStory();
  root.dataset["story"] = "on";
} catch (error) {
  root.classList.remove("js", "motion");
  console.error(error);
}
