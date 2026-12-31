<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { i18n } from "../i18n";
  import { formatAccelerator, getHotkey, type HotkeyConfig } from "../hotkey";
  import {
    captureReady, configurePermission, permissions, permissionStatus, type Permissions,
  } from "../permissions";
  import Button from "./ui/Button.svelte";

  const labels = $derived($i18n.permissions);
  let dialog: HTMLDialogElement;
  let shortcut = $state<HotkeyConfig | null>(null);
  let busy = $state(false);
  let error = $state("");
  let checking = false;
  let lastReady: boolean | undefined;

  function showSetup() {
    shortcut = null;
    if (!dialog.open) dialog.showModal();
  }

  async function refresh() {
    if (checking) return;
    checking = true;
    try {
      const status = await permissionStatus();
      const ready = status.microphone && status.accessibility;
      permissions.set(status);
      if (!ready && lastReady !== false) showSetup();
      if (ready) error = "";
      lastReady = ready;
    } catch (e) {
      permissions.set(null);
      lastReady = undefined;
      shortcut = null;
      error = String(e);
    } finally {
      checking = false;
    }
  }

  onMount(() => {
    void refresh();
    const blocked = listen<Permissions>("permissions://blocked", ({ payload }) => {
      permissions.set(payload);
      showSetup();
      void refresh();
    });
    const timer = setInterval(() => {
      if (!document.hidden) void refresh();
    }, 800);
    return () => {
      clearInterval(timer);
      void blocked.then((off) => off());
    };
  });

  async function configure(key: keyof Permissions) {
    busy = true;
    error = "";
    try {
      const help = key === "accessibility" ? labels.guideHelp : labels.micGuide;
      await configurePermission(key, $i18n.generic.back, help);
      await refresh();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function recap() {
    try {
      const current = await getHotkey();
      if ($captureReady) shortcut = current;
    } catch {
      dialog.close();
    }
  }
</script>

<svelte:window onfocus={refresh} />
<svelte:document onvisibilitychange={refresh} />

{#if !$captureReady && (error || $permissions)}
  <section class="flex shrink-0 items-center justify-center gap-4 border-b-2 border-charcoal bg-canvas-deep px-6 py-3 font-body text-charcoal">
    <strong role="status">{labels.blocked}</strong>
    <Button size="sm" variant="secondary" onclick={showSetup}>{labels.configure}</Button>
  </section>
{/if}

{#snippet row(key: keyof Permissions, title: string, help: string)}
  {@const granted = $permissions?.[key]}
  {@const locked = key === "microphone" && !$permissions?.accessibility}
  <div class="permission" class:locked={locked && !granted}>
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
      {#if key === "microphone"}
        <rect x="9" y="2" width="6" height="13" rx="3"/><path d="M5 11a7 7 0 0 0 14 0M12 18v4M9 22h6"/>
      {:else}
        <circle cx="12" cy="5" r="2"/><path d="M3 9l9 1 9-1M12 10v4m-5 7 5-7 5 7"/>
      {/if}
    </svg>
    <div><strong>{title}</strong><p>{help}</p></div>
    {#if granted}
      <span role="status">{labels.granted} ✓</span>
    {:else}
      <button disabled={busy || locked || !$permissions} aria-label={labels.allow + " " + title} onclick={() => configure(key)}>{labels.allow}</button>
    {/if}
  </div>
{/snippet}

<dialog bind:this={dialog} aria-labelledby="permission-heading">
  <button class="close" aria-label={$i18n.generic.close} onclick={() => dialog.close()}></button>
  {#if shortcut && $captureReady}
    <div class="keyboard" aria-hidden="true">
      <div>
        {#each [14,14,13,12,8] as count}
          <div class="keys">
            {#each Array(count) as _, i}<i class:space={count === 8 && i === 3}></i>{/each}
          </div>
        {/each}
      </div>
    </div>
    <h2 id="permission-heading">{formatAccelerator(shortcut.accelerator)}</h2>
    <p>{$i18n.dictation[shortcut.mode]}</p>
    <footer>
      <button class="back" aria-label={$i18n.generic.back} onclick={() => shortcut = null}>‹</button>
      <button onclick={() => dialog.close()}>{$i18n.generic.finish}</button>
    </footer>
  {:else}
    <div class="gear" aria-hidden="true">⚙︎</div>
    <h2 id="permission-heading">{labels.title}</h2>
    <p>{labels.intro}</p>
    <div class="rows">
      {@render row("accessibility", labels.access, labels.accessHelp)}
      {@render row("microphone", labels.mic, labels.micHelp)}
    </div>
    <p class="note">{$i18n.hub.localBadge}</p>
    {#if error}<p role="alert">{error}</p>{/if}
    <footer>
      <button class="back" aria-label={$i18n.generic.back} onclick={() => dialog.close()}>‹</button>
      <button disabled={!$captureReady} onclick={recap}>{$i18n.generic.next}</button>
    </footer>
  {/if}
</dialog>

<style>
  dialog {
    margin:auto; width:min(600px,94vw); max-height:94vh; overflow:auto;
    padding:0; border:1px solid #ffffff17; border-radius:22px; background:#252526;
    color:#fafafa; text-align:center; font:14px/1.35 -apple-system,system-ui,sans-serif;
    box-shadow:0 18px 68px #0006;
  }
  dialog::backdrop { background:#12121991; backdrop-filter:blur(6px) }
  button { border:0; border-radius:30px; background:#116ee6; color:white; padding:5px 14px; cursor:pointer; font-size:13px }
  button:hover:enabled { filter:brightness(1.18) }
  button:disabled { background:#ffffff10; color:#ffffff59; cursor:default }
  .close { position:absolute; left:14px; top:14px; width:13px; height:13px; padding:0; background:#ff605b }
  .close:hover::after { content:"×"; display:block; color:#611; line-height:12px }
  .gear { margin:42px auto 0; font-size:46px; line-height:56px; width:56px; border-radius:14px; background:#686970 }
  h2 { margin:12px auto 4px; font-size:23px; font-weight:650 }
  .rows { margin:32px 8%; display:grid; gap:14px }
  .permission { display:flex; align-items:center; gap:16px; padding:19px; border-radius:16px; background:#ffffff0b; text-align:left }
  .permission svg { width:39px; padding:7px; background:#1670df; border-radius:10px; flex:none }
  .permission:last-child svg { background:#5d5d64 }
  .permission div { flex:1 }
  .permission strong { font-size:16px }
  .permission p,.note { color:#bebec4; font-size:13px }
  .permission span { font-size:13px }
  .locked { opacity:.6 }
  .note { margin:40px auto }
  footer { display:flex; align-items:center; justify-content:space-between; padding:22px 18px 16px }
  .back { padding:0; background:#ffffff10; width:30px; height:30px; font:23px/26px system-ui }
  .keyboard { padding:15% 8%; margin-bottom:44px; background:linear-gradient(#090f30,#464886 65%,#e3bbae) }
  .keyboard>div { background:#bcc0ce; padding:6px; border-radius:13px; box-shadow:0 6px 18px #1114 }
  .keys { display:flex; gap:3px; margin:3px }
  i { flex:1; height:25px; background:#f7f8fc; border-radius:4px; box-shadow:0 2px 1px #565964 }
  .space { flex:5 }
  @media(max-height:610px) { .gear,.note,.rows { margin-block:16px } }
</style>
