<script lang="ts">
  import { dictationLanguageOptions, i18n,languageName } from "../i18n";
  import { languageSupported } from "../activeModel";
  import type { WhisperModel } from "../stt";

  // The expanded part of a model card: languages, dictionary behaviour and what each
  // score means. Presentation only — every fact comes from the engine's catalog.
  interface Props {
    id: string;
    model: WhisperModel;
    /** The language the list is filtered by; its chip is highlighted. */
    highlight: string;
    /** "Accuracy: 7 out of 10" lines, already formatted. */
    scoreLines: string[];
  }
  let { id, model, highlight, scoreLines }: Props = $props();

  // `auto` is a mode, not a language.
  const pickable = $derived(
    dictationLanguageOptions($i18n)
      .map((o) => o.value as string)
      .filter((code) => code !== "auto"),
  );
  const languages = $derived(sortByName(model.languages));
  const unsupported = $derived(
    sortByName(pickable.filter((code) => !languageSupported(model, code))),
  );

  function nameOf(code:string) {return languageName($i18n,code);}

  function sortByName(codes: string[]): string[] {
    return [...codes].sort((a, b) => nameOf(a).localeCompare(nameOf(b), $i18n.dateLocale));
  }
</script>

<div {id} class="col-span-full flex flex-col gap-4 border-t-2 border-charcoal/20 pt-4 text-body">
  <section>
    <h3 class="font-bold">{$i18n.models.details.languages}</h3>
    {#if model.engine === "tinyAsr"}
      <p class="mt-2 text-ink-soft">{$i18n.dictation.packHint}</p>
    {/if}
    <ul class="mt-2 flex flex-wrap gap-2">
      {#each languages as code (code)}
        <li
          class="rounded-pill border-2 border-charcoal px-3 py-0.5
                 {code === highlight ? 'bg-spring font-bold' : 'bg-surface'}"
        >
          {nameOf(code)}{#if model.missingPacks[code]} ↓ {model.missingPacks[code]} MB{/if}
        </li>
      {/each}
    </ul>
    {#if unsupported.length > 0}
      <p class="mt-2 text-ink-soft">
        {$i18n.models.details.unsupported(unsupported.map(nameOf).join(", "))}
      </p>
    {/if}
  </section>
  <section>
    <h3 class="font-bold">{$i18n.models.details.dictionary}</h3>
    <p class="mt-1 text-ink-soft">
      {model.supportsBias
        ? $i18n.models.details.dictionaryBias
        : $i18n.models.details.dictionaryAfter}
    </p>
  </section>
  {#if scoreLines.length > 0}
    <section>
      <h3 class="font-bold">{$i18n.models.details.scores}</h3>
      <ul class="mt-1 text-ink-soft">
        {#each scoreLines as line (line)}
          <li>{line}</li>
        {/each}
      </ul>
    </section>
  {/if}
</div>
