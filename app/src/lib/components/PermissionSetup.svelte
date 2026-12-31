<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { i18n } from "../i18n";
  import {
    captureReady, configurePermission, permissions, permissionStatus, type Permissions,
  } from "../permissions";
  import Button from "./ui/Button.svelte";
  import Pill from "./ui/Pill.svelte";

  const labels = $derived($i18n.permissions);
  let collapsed = $state(false);
  let busy = $state(false);
  let error = $state("");
  let checking = false;

  async function refresh() {
    if (checking) return;
    checking = true;
    try {
      const status = await permissionStatus();
      if (status.microphone && status.accessibility) {
        collapsed = false;
        error = "";
      }
      permissions.set(status);
    } catch (e) {
      permissions.set(null);
      error = String(e);
    } finally {
      checking = false;
    }
  }

  onMount(() => {
    void refresh();
    const blocked = listen<Permissions>("permissions://blocked", ({ payload }) => {
      permissions.set(payload);
      collapsed = false;
      void refresh();
    });
    const timer = setInterval(() => {
      if (!document.hidden) void refresh();
    }, 1500);
    return () => {
      clearInterval(timer);
      void blocked.then((off) => off());
    };
  });

  async function configure(key: keyof Permissions) {
    busy = true;
    error = "";
    try {
      await configurePermission(key, labels.guideTitle, labels.guideHelp);
      await refresh();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<svelte:window onfocus={refresh} />
<svelte:document onvisibilitychange={refresh} />

{#snippet row(key: keyof Permissions, index: number, title: string, help: string, action: string)}
  {@const granted = $permissions?.[key]}
  <div class="flex items-center gap-3 px-5 py-3">
    <span class="grid h-8 w-8 shrink-0 place-items-center rounded-full border-2 border-charcoal font-bold {granted ? 'bg-spring' : 'bg-canvas'}">
      {granted ? "✓" : index}
    </span>
    <div class="min-w-0 flex-1">
      <p class="text-body-lg font-bold">{title}</p>
      <p class="text-body text-ink-soft">{help}</p>
    </div>
    {#if granted}
      <Pill tone="success">✓ {labels.granted}</Pill>
    {:else}
      <Button size="sm" disabled={busy} onclick={() => configure(key)}>{action}</Button>
    {/if}
  </div>
{/snippet}

{#if !$captureReady}
  <section class="max-h-[52vh] shrink-0 overflow-y-auto border-b-2 border-charcoal bg-canvas-deep px-6 py-3 font-body text-charcoal" aria-label={labels.title}>
    <div class="mx-auto max-w-[820px]">
      <div class="flex flex-wrap items-center gap-3">
        <h2 class="mr-auto font-display text-title">{labels.title}</h2>
        <span role="status"><Pill tone="accent">{labels.blocked}</Pill></span>
        <Button size="sm" variant="secondary" onclick={() => (collapsed = !collapsed)}>
          {collapsed ? labels.configure : $i18n.generic.close}
        </Button>
      </div>
      {#if !collapsed}
        <div class="mt-2 divide-y divide-charcoal/20 rounded-card border-2 border-charcoal bg-surface">
          {@render row("microphone", 1, labels.mic, labels.micHelp, labels.allow)}
          {@render row("accessibility", 2, labels.access, labels.accessHelp, labels.configure)}
        </div>
        {#if error}<p class="mt-2 text-danger" role="alert">{error}</p>{/if}
      {/if}
    </div>
  </section>
{/if}
