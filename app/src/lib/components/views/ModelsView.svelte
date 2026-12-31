<script lang="ts">
  import { isDevBundle } from "../../app";
  import Toggle from "../ui/Toggle.svelte";
  import { Channel } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import {
    cancelWhisperModelDownload,
    deleteWhisperModel,
    downloadCohereGpuEngine,
    downloadGpuEngine,
    downloadWhisperModel,
    gpuEngineStatus,
    listWhisperModels,
    warmStatus,
    type DownloadProgress,
    type GpuStatus,
    type SttEngine,
    type WarmStatus,
    type WhisperModel,
  } from "../../stt";
  import { dictationLanguage, languageReady, languageSupported, refreshActiveModel } from "../../activeModel";
  import { dictationLanguageOptions, i18n, isMac } from "../../i18n";
  import { getSettings, updateSettings, type ModelSettings } from "../../settings";
  import ErrorBanner from "../ui/ErrorBanner.svelte";
  import Button from "../ui/Button.svelte";
  import Card from "../ui/Card.svelte";
  import ConfirmDialog from "../ui/ConfirmDialog.svelte";
  import Field from "../ui/Field.svelte";
  import ModelDetails from "../ModelDetails.svelte";
  import PageHeader from "../ui/PageHeader.svelte";
  import Pill from "../ui/Pill.svelte";
  import Select from "../ui/Select.svelte";
  import {
    formatScore,
    formatSizeMb,
    modelScores,
    scoreBand,
    type ModelScores,
    type Score,
    type ScoreBand,
  } from "../../modelScores";

  // The model + engine view — download Whisper, Cohere and TinyASR models on demand (the
  // one network call MIA makes, ADR-007) and the optional GPU engines (CUDA for Whisper,
  // CrispASR for Cohere; TinyASR is CPU only). Presentation only.
  let models = $state<WhisperModel[]>([]);
  let modelSettings = $state<ModelSettings | null>(null);
  let dev = $state(false);
  let savingComparison = $state(false);
  const extras = $derived(modelSettings?.comparisonModels ?? []);
  const compareLabels = $derived($i18n.models.comparison);
  let activeModel = $state("");
  let warm = $state<WarmStatus | null>(null);
  let gpu = $state<GpuStatus | null>(null);
  let downloading = $state<string | null>(null);
  let cancellingDownload = $state<string | null>(null);
  let deletingModel = $state<string | null>(null);
  let progress = $state(0);
  let gpuDownloading = $state(false);
  let gpuProgress = $state(0);
  let cohereGpuDownloading = $state(false);
  let cohereGpuProgress = $state(0);
  let error = $state<string | null>(null);
  let warmPoll: ReturnType<typeof setTimeout> | null = null;
  let confirmDeleteModel = $state<WhisperModel | null>(null);

  // Score colour bands — the same four fills the legend under the list explains.
  const BAND_FILL: Record<ScoreBand, string> = {
    high: "bg-spring",
    good: "bg-seafoam",
    fair: "bg-lemon",
    low: "bg-pumpkin",
  };
  const BANDS: ScoreBand[] = ["high", "good", "fair", "low"];
  const ENGINE_NAMES: Record<SttEngine, string> = {
    whisper: "Whisper",
    cohere: "Cohere",
    tinyAsr: "TinyASR",
  };

  // Speed is scored for the build the model runs on right now: the GPU build once its
  // engine is installed (both sidecar engines always run on Metal on macOS), otherwise the
  // CPU build. TinyASR has no GPU build.
  function runsOnGpu(model: WhisperModel): boolean {
    if (model.engine === "tinyAsr") return false;
    if (isMac) return true;
    if (model.engine === "cohere") return gpu?.cohereDownloaded ?? false;
    return gpu?.downloaded ?? false;
  }

  function scoreText(score: Score | null): string {
    if (!score) return "—";
    return `${score.measured ? "" : "≈"}${formatScore(score.value, $i18n.dateLocale)}`;
  }

  function scoreTitle(label: string, score: Score | null): string {
    if (!score) return `${label} · ${filterLabel} · ${missingScore}`;
    const value = formatScore(score.value, $i18n.dateLocale);
    return $i18n.models.scores.title(label, value, !score.measured);
  }

  // "Whisper · 466 MB · 100 idiomas · dicionário ✓" — the facts the scores do not carry.
  function metaLine(model: WhisperModel): string {
    const engine = ENGINE_NAMES[model.engine];
    const languages = $i18n.models.languagesPill(model.languages.length);
    const dictionary = model.supportsBias
      ? $i18n.models.dictionaryBias
      : $i18n.models.dictionaryAfter;
    return [engine, formatSizeMb(model.sizeMb, $i18n.dateLocale), languages, dictionary].join(" · ");
  }

  const activeInfo = $derived(models.find((m) => m.id === activeModel) ?? null);
  // The pinned dictation language that the selected model cannot transcribe, if any.
  const blockedLanguage = $derived(
    activeInfo && !languageSupported(activeInfo, $dictationLanguage)
      ? (dictationLanguageOptions($i18n).find((o) => o.value === $dictationLanguage)?.label ??
          $dictationLanguage)
      : null,
  );
  const hasCohereDownloaded = $derived(models.some((m) => m.engine === "cohere" && m.downloaded));

  // The list filter follows the dictation language until the user picks another one here;
  // it only changes what is shown, never the dictation language itself.
  let languageFilter = $state("auto");
  $effect(() => {
    languageFilter = $dictationLanguage;
  });
  const filterOptions = $derived(
    dictationLanguageOptions($i18n).map((o) =>
      o.value === "auto" ? { ...o, label: $i18n.models.allLanguages } : o,
    ),
  );
  const filterLabel = $derived(filterOptions.find((o) => o.value === languageFilter)?.label ?? "");
  const missingScore = $derived(languageFilter === "auto" ? $i18n.models.scores.chooseLanguage : $i18n.models.scores.unmeasured);
  // The selected model and a running download stay listed: hiding them would hide the
  // reason dictation fails, or the cancel button.
  const visibleModels = $derived(
    models.filter(
      (m) =>
        languageSupported(m, languageFilter) || m.id === activeModel || m.id === downloading,
    ),
  );
  const hiddenCount = $derived(models.length - visibleModels.length);
  let expandedModel = $state<string | null>(null);

  function toggleDetails(id: string) {
    expandedModel = expandedModel === id ? null : id;
  }

  function scoreLines(model: WhisperModel, scores: ModelScores | null): string[] {
    if (!scores) return [];
    const labels = $i18n.models.scores;
    return [
      scoreTitle(labels.precision, scores.precision),
      scoreTitle(runsOnGpu(model) ? labels.speedGpu : labels.speedCpu, scores.speed),
      scoreTitle(labels.lightness, scores.lightness),
      scoreTitle(labels.overall, scores.overall),
    ];
  }

  function activeModelLabel() {
    return models.find((model) => model.id === activeModel)?.label ?? activeModel;
  }

  function warmLabel() {
    if (warm?.warming) return $i18n.overview.warmWarming(warm.targetModel ?? activeModel);
    return warm?.loaded ? $i18n.overview.warmLoaded(warm.model ?? "Whisper") : $i18n.overview.warmCold;
  }

  function fail(e: unknown) {
    error = String(e);
  }

  function clearWarmPoll() {
    if (warmPoll !== null) {
      clearTimeout(warmPoll);
      warmPoll = null;
    }
  }

  async function refreshWarmStatus() {
    clearWarmPoll();
    const next = await warmStatus();
    warm = next;
    if (next.warming) {
      warmPoll = setTimeout(() => {
        warmPoll = null;
        refreshWarmStatus().catch(fail);
      }, 1000);
    }
    return next;
  }

  async function loadModels() {
    models = await listWhisperModels();
  }

  onMount(() => {
    isDevBundle().then((enabled) => (dev = enabled)).catch(fail);
    loadModels().catch(fail);
    getSettings()
      .then((s) => {
        modelSettings = s.model;
        activeModel = s.model.model;
      })
      .catch(fail);
    refreshActiveModel().catch(fail);
    refreshWarmStatus().catch(fail);
    gpuEngineStatus().then((g) => (gpu = g)).catch(fail);
    return clearWarmPoll;
  });

  async function saveComparison(ids: string[]) {
    if (!dev || !modelSettings || savingComparison) return;
    error = null;
    savingComparison = true;
    try {
      const next = await updateSettings({ model: { ...modelSettings, comparisonModels: ids } });
      modelSettings = next.model;
    } catch (e) {
      fail(e);
    } finally {
      savingComparison = false;
    }
  }

  async function selectModel(id: string) {
    error = null;
    try {
      const base = modelSettings ?? (await getSettings()).model;
      const s = await updateSettings({ model: { ...base, model: id } });
      modelSettings = s.model;
      activeModel = s.model.model;
      await refreshWarmStatus();
      await refreshActiveModel();
    } catch (e) {
      fail(e);
    }
  }

  async function download(id: string) {
    downloading = id;
    progress = 0;
    error = null;
    try {
      const channel = new Channel<DownloadProgress>();
      channel.onmessage = (p) => (progress = Math.round(p.percent));
      await downloadWhisperModel(id, channel, languageFilter);
      await loadModels();
      await refreshWarmStatus();
      await refreshActiveModel();
    } catch (e) {
      if (!String(e).toLowerCase().includes("cancelled")) fail(e);
    } finally {
      downloading = null;
      cancellingDownload = null;
      await loadModels();
    }
  }

  async function cancelDownload(id: string) {
    cancellingDownload = id;
    try {
      await cancelWhisperModelDownload(id);
    } catch (e) {
      fail(e);
      cancellingDownload = null;
    }
  }

  async function confirmDelete() {
    const model = confirmDeleteModel;
    confirmDeleteModel = null;
    if (!model) return;

    deletingModel = model.id;
    error = null;
    try {
      await deleteWhisperModel(model.id);
      await loadModels();
      await refreshWarmStatus();
      await refreshActiveModel();
    } catch (e) {
      fail(e);
    } finally {
      deletingModel = null;
    }
  }

  // Download the optional NVIDIA CUDA whisper engine (~435 MB) into app-data; once
  // present, the warm engine spawns the GPU build instead of CPU (~7-10x faster).
  async function downloadGpu() {
    gpuDownloading = true;
    gpuProgress = 0;
    error = null;
    try {
      const channel = new Channel<DownloadProgress>();
      channel.onmessage = (p) => (gpuProgress = Math.round(p.percent));
      await downloadGpuEngine(channel);
      gpu = await gpuEngineStatus();
      await refreshWarmStatus();
    } catch (e) {
      fail(e);
    } finally {
      gpuDownloading = false;
    }
  }

  // Download the optional NVIDIA build of the Cohere engine (CrispASR, ~800 MB); once
  // present, Cohere models warm on the GPU build instead of CPU.
  async function downloadCohereGpu() {
    cohereGpuDownloading = true;
    cohereGpuProgress = 0;
    error = null;
    try {
      const channel = new Channel<DownloadProgress>();
      channel.onmessage = (p) => (cohereGpuProgress = Math.round(p.percent));
      await downloadCohereGpuEngine(channel);
      gpu = await gpuEngineStatus();
      await refreshWarmStatus();
    } catch (e) {
      fail(e);
    } finally {
      cohereGpuDownloading = false;
    }
  }
</script>

{#snippet scoreTile(short: string, full: string, score: Score | null)}
  <span
    class="inline-flex h-[46px] w-[72px] flex-col items-center justify-center rounded-card border-2 border-charcoal leading-tight {score ? BAND_FILL[scoreBand(score.value)] : "bg-white"}"
    role="img"
    title={scoreTitle(full, score)}
    aria-label={scoreTitle(full, score)}
  >
    <span class="text-[15px] font-extrabold">{scoreText(score)}</span>
    <span class="text-[11px] font-bold">{short}</span>
  </span>
{/snippet}

<PageHeader title={$i18n.models.title} subtitle={$i18n.models.subtitle} />

<ErrorBanner message={error} />

<div class="flex flex-col gap-6">
  {#if dev && modelSettings}
    <Card>
      <div class="flex flex-wrap items-center justify-between gap-2">
        <h2 class="font-display text-title">{compareLabels.title}</h2>
        {#if extras.length}
          <Button size="sm" variant="secondary" disabled={savingComparison} onclick={() => saveComparison([])}>
            {compareLabels.reset}
          </Button>
        {/if}
      </div>
      <p class="mt-2 text-body text-ink-soft">{compareLabels.help}</p>
      <div class="mt-3 flex items-center gap-3">
        <Pill tone="success">{compareLabels.primary}</Pill>
        <strong>{activeModelLabel()}</strong>
      </div>
      {#each models.filter((m) => m.id !== activeModel) as m (m.id)}
        {@const selected = extras.includes(m.id)}
        <div class="mt-2 flex flex-wrap items-center gap-3">
          <Toggle
            checked={selected}
            label={m.label}
            disabled={savingComparison || !!deletingModel || (!selected && (!m.downloaded || !languageReady(m, $dictationLanguage)))}
            onchange={(on) => saveComparison(on ? [...extras, m.id] : extras.filter((id) => id !== m.id))}
          />
          {#if !m.downloaded}
            <span class="text-caption text-ink-soft">↓ {formatSizeMb(m.sizeMb, $i18n.dateLocale)}</span>
          {:else if !languageReady(m, $dictationLanguage)}
            <span class="text-caption text-danger">{$i18n.models.languageWarning($dictationLanguage)}</span>
          {:else if selected}
            <Pill tone="info">{extras.indexOf(m.id) + 2}</Pill>
          {/if}
        </div>
      {/each}
    </Card>
  {/if}
  <Card>
    <h2 class="font-display text-title">{$i18n.models.whisperTitle}</h2>
    <p class="mt-1 text-body text-ink-soft">
      {$i18n.models.whisperSubtitle}
    </p>
    <p class="mt-2 text-body text-ink-soft">
      {$i18n.models.activeModel(activeModelLabel())}
    </p>
    {#if models.some((m) => m.missingPacks[$dictationLanguage])}
      <p class="mt-2 text-body text-ink-soft">{$i18n.dictation.packHint}</p>
    {/if}
    {#if blockedLanguage}
      <p class="mt-2 text-body text-danger">⚠ {$i18n.models.languageWarning(blockedLanguage)}</p>
    {/if}
    <Field label={$i18n.models.filterLabel} class="mt-4 max-w-xs">
      <Select
        options={filterOptions}
        value={languageFilter}
        onchange={(value) => (languageFilter = value)}
      />
    </Field>
    {#if hiddenCount > 0}
      <p class="mt-2 text-body text-ink-soft">
        {$i18n.models.hiddenByFilter(hiddenCount, filterLabel)}
      </p>
    {/if}
    <ul class="mt-4 flex flex-col gap-3">
      {#each visibleModels as model (model.id)}
        {@const expanded = expandedModel === model.id}
        {@const active = activeModel === model.id}
        {@const scores = modelScores(model, runsOnGpu(model), languageFilter)}
        <li
          class="group relative grid grid-cols-[minmax(0,1fr)_auto_auto] items-center gap-4 rounded-card border-2 px-4 py-3
                 {active ? 'border-spring-mid bg-spring-light' : 'border-charcoal bg-canvas'}"
        >
          <div class="flex min-w-0 flex-col gap-1">
            <!-- The button's ::after covers the whole card, so a click anywhere opens the
                 details; the card's own actions sit above it (z-10). -->
            <button
              type="button"
              class="flex items-center gap-2 text-left text-body-lg font-bold outline-none
                     after:absolute after:inset-0 after:cursor-pointer after:rounded-card
                     focus-visible:after:ring-4 focus-visible:after:ring-pumpkin/45
                     {active ? 'text-success' : ''}"
              aria-expanded={expanded}
              aria-controls={expanded ? `model-details-${model.id}` : undefined}
              onclick={() => toggleDetails(model.id)}
            >
              {active ? $i18n.models.selectedPrefix : ""}{model.label}
              <svg
                class="shrink-0 transition-transform {expanded ? 'rotate-180' : ''}"
                width="14"
                height="14"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="3"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true"
              >
                <polyline points="6 9 12 15 18 9" />
              </svg>
            </button>
            <span class="text-body text-ink-soft">{metaLine(model)}</span>
            {#if scores?.evidence}
              <span class="text-caption text-ink-soft">{filterLabel} · {scores.evidence.corpus} · {scores.evidence.metric} {scores.evidence.rate.toLocaleString($i18n.dateLocale)}%</span>
            {:else if languageSupported(model, languageFilter)}
              <span class="text-caption text-ink-soft">{missingScore}</span>
            {:else}
              <span class="text-caption text-danger">{$i18n.models.details.unsupported(filterLabel)}</span>
            {/if}
            <div class="relative z-10 mt-1 flex w-fit flex-wrap items-center gap-2">
              {#if model.downloaded && downloading !== model.id && !model.missingPacks[languageFilter]}
                {#if active}
                  <Pill tone="success">{$i18n.generic.selected}</Pill>
                {:else}
                  <Button
                    variant="secondary"
                    size="sm"
                    disabled={savingComparison || downloading !== null || deletingModel !== null || !!model.missingPacks[$dictationLanguage]}
                    onclick={() => selectModel(model.id)}
                  >
                    {$i18n.generic.select}
                  </Button>
                {/if}
                <div class="opacity-0 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100">
                  <Button
                    variant="danger"
                    size="sm"
                    disabled={savingComparison || downloading !== null || deletingModel !== null || (dev && extras.includes(model.id))}
                    onclick={() => (confirmDeleteModel = model)}
                  >
                    {deletingModel === model.id ? $i18n.generic.deleting : $i18n.generic.delete}
                  </Button>
                </div>
              {:else if downloading === model.id}
                <Pill tone="accent">{$i18n.models.downloadingModel(progress)}</Pill>
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={cancellingDownload === model.id}
                  onclick={() => cancelDownload(model.id)}
                >
                  {cancellingDownload === model.id ? $i18n.generic.canceling : $i18n.generic.cancel}
                </Button>
              {:else}
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={downloading !== null}
                  onclick={() => download(model.id)}
                >
                  {$i18n.generic.download}{#if model.missingPacks[languageFilter]} · {filterLabel} (+{model.missingPacks[languageFilter]} MB){/if}
                </Button>
              {/if}
            </div>
          </div>
          {#if scores}
            <div class="flex gap-2">
              {@render scoreTile(
                $i18n.models.scores.precisionShort,
                $i18n.models.scores.precision,
                scores.precision,
              )}
              {@render scoreTile(
                $i18n.models.scores.speedShort,
                runsOnGpu(model) ? $i18n.models.scores.speedGpu : $i18n.models.scores.speedCpu,
                scores.speed,
              )}
              {@render scoreTile(
                $i18n.models.scores.lightnessShort,
                $i18n.models.scores.lightness,
                scores.lightness,
              )}
            </div>
            <span
              class="flex h-16 w-16 items-center justify-center rounded-full border-2 border-charcoal font-display text-[19px] {scores.overall ? BAND_FILL[scoreBand(scores.overall.value)] : "bg-white"}"
              role="img"
              title={scoreTitle($i18n.models.scores.overall, scores.overall)}
              aria-label={scoreTitle($i18n.models.scores.overall, scores.overall)}
            >
              {scoreText(scores.overall)}
            </span>
          {/if}
          {#if expanded}
            <ModelDetails
              id={`model-details-${model.id}`}
              {model}
              highlight={languageFilter}
              scoreLines={scoreLines(model, scores)}
            />
          {/if}
        </li>
      {/each}
    </ul>
    <div class="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 text-caption text-ink-soft">
      {#each BANDS as band, i (band)}
        <span class="inline-flex items-center gap-1.5">
          <span class="inline-block h-2.5 w-2.5 rounded-[3px] border-[1.5px] border-charcoal {BAND_FILL[band]}"
          ></span>
          {$i18n.models.scores.bands[i]}
        </span>
      {/each}
      <span>{$i18n.models.scores.legendOverall}</span>
      <span>{$i18n.models.scores.legendEstimated}</span>
    </div>
    {#if models.some((m) => m.engine === "cohere")}
      <p class="mt-4 text-body text-ink-soft">{$i18n.models.cohereNote(isMac ? 20 : 10)}</p>
    {/if}
  </Card>

  <Card>
    <h2 class="font-display text-title">{$i18n.models.accelerationTitle}</h2>
    <div class="mt-3 flex flex-wrap gap-3">
      <Pill tone={warm?.warming ? "accent" : warm?.loaded ? "success" : "neutral"}>
        {warmLabel()}
      </Pill>
      <Pill tone={warm?.gpu ? "success" : "neutral"}>{$i18n.overview.engineMode(warm?.gpu ? "GPU" : "CPU")}</Pill>
      {#if gpu?.gpuPresent}
        <Pill tone={gpu.downloaded ? "success" : "accent"}>
          {gpu.downloaded ? $i18n.overview.gpuReady : $i18n.overview.gpuMissingEngine}
        </Pill>
      {:else if !isMac}
        <Pill tone="neutral">{$i18n.overview.cpuOnly}</Pill>
      {/if}
    </div>
    {#if gpu?.gpuPresent && !gpu.downloaded}
      <div class="mt-4 flex flex-wrap items-center gap-3">
        {#if gpuDownloading}
          <Pill tone="accent">{$i18n.models.downloadingEngine(gpuProgress)}</Pill>
        {:else}
          <Button variant="secondary" disabled={cohereGpuDownloading} onclick={downloadGpu}>{$i18n.models.downloadGpu}</Button>
        {/if}
        <span class="text-body text-ink-soft">{$i18n.models.gpuHint}</span>
      </div>
    {/if}
    {#if gpu?.gpuPresent && hasCohereDownloaded}
      <div class="mt-4 flex flex-wrap items-center gap-3">
        <Pill tone={gpu.cohereDownloaded ? "success" : "accent"}>
          {gpu.cohereDownloaded ? $i18n.models.cohereGpuReady : $i18n.models.cohereGpuMissing}
        </Pill>
        {#if !gpu.cohereDownloaded}
          {#if cohereGpuDownloading}
            <Pill tone="accent">{$i18n.models.downloadingEngine(cohereGpuProgress)}</Pill>
          {:else}
            <Button variant="secondary" disabled={gpuDownloading} onclick={downloadCohereGpu}>
              {$i18n.models.downloadCohereGpu}
            </Button>
          {/if}
          <span class="text-body text-ink-soft">{$i18n.models.cohereGpuHint}</span>
        {/if}
      </div>
    {/if}
  </Card>
</div>

<ConfirmDialog
  open={confirmDeleteModel !== null}
  title={$i18n.models.deleteTitle}
  message={$i18n.models.deleteMessage(confirmDeleteModel?.label ?? "")}
  confirmLabel={$i18n.generic.delete}
  confirmVariant="danger"
  onconfirm={confirmDelete}
  oncancel={() => (confirmDeleteModel = null)}
/>
