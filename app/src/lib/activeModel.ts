import { writable } from "svelte/store";
import { getSettings } from "./settings";
import { type WhisperModel, listWhisperModels } from "./stt";

/**
 * The selected speech model with its capabilities (engine, languages, dictionary
 * bias). Hub views stay mounted, so the views that adapt to the model (dictation
 * language, per-app rules, dictionary) read this store, and the views that change
 * the model call `refreshActiveModel()` afterwards. Presentation state only.
 */
export const activeModel = writable<WhisperModel | null>(null);

/**
 * The pinned dictation language (`general.defaultLanguage`), shared so the Models
 * view's warning follows a change made in the Dictation view.
 */
export const dictationLanguage = writable<string>("auto");

/** Re-read the selected model + catalog from the engine and publish it. */
export async function refreshActiveModel(): Promise<WhisperModel | null> {
  const [settings, models] = await Promise.all([getSettings(), listWhisperModels()]);
  const model = models.find((m) => m.id === settings.model.model) ?? null;
  dictationLanguage.set(settings.general.defaultLanguage);
  activeModel.set(model);
  return model;
}

/** Whether a dictation-language value works with the model (`auto` / `inherit` always do). */
export function languageSupported(model: WhisperModel | null, value: string): boolean {
  if (value === "auto" || value === "inherit") return true;
  return !model || model.languages.includes(value);
}

/** The catalog includes optional packs. Only installed languages may be pinned. */
export function languageReady(model: WhisperModel | null, value: string): boolean {
  return languageSupported(model, value) && !model?.missingPacks[value];
}
