<script setup lang="ts">
import { computed, onMounted, onUnmounted, watchEffect } from "vue";
import { useRoute } from "vue-router";
import { storeToRefs } from "pinia";
import DesktopShell from "@/components/shell/DesktopShell.vue";
import MobileShell from "@/components/shell/MobileShell.vue";
import LinkPopup from "@/components/common/LinkPopup.vue";
import ToastContainer from "@/components/common/ToastContainer.vue";
import PassphraseDialog from "@/components/pgp/PassphraseDialog.vue";
import PinDialog from "@/components/pgp/PinDialog.vue";
import { useAccountsStore } from "@/stores/accounts";
import { DEFAULT_ZOOM_PERCENT, useUiStore, ZOOM_PERCENT_STEP } from "@/stores/ui";
import { usePlatformStore } from "@/stores/platform";
import { usePgpPromptsStore } from "@/stores/pgp-prompts";

const accountsStore = useAccountsStore();
const uiStore = useUiStore();
const platformStore = usePlatformStore();
const pgpPrompts = usePgpPromptsStore();

const { currentPrompt } = storeToRefs(pgpPrompts);
const route = useRoute();

const layout = computed(() => {
  // Tiling a file picker can resize its parent. Keep the live editor mounted.
  if (route.name === "compose" || route.name === "reader") return "standalone";
  return platformStore.isMobile ? "mobile" : "desktop";
});

watchEffect(() => {
  const zoom = layout.value === "mobile" ? 1 : uiStore.zoomPercent / 100;
  document.documentElement.style.setProperty("--app-zoom", String(zoom));
});

function handleZoomShortcut(event: KeyboardEvent) {
  if (layout.value === "mobile" || !(event.ctrlKey || event.metaKey)) return;

  let nextZoomPercent: number;
  switch (event.key) {
    case "=":
    case "+":
      nextZoomPercent = uiStore.zoomPercent + ZOOM_PERCENT_STEP;
      break;
    case "-":
      nextZoomPercent = uiStore.zoomPercent - ZOOM_PERCENT_STEP;
      break;
    case "0":
      nextZoomPercent = DEFAULT_ZOOM_PERCENT;
      break;
    default:
      return;
  }

  event.preventDefault();
  uiStore.setZoomPercent(nextZoomPercent);
}

onMounted(async () => {
  uiStore.initTheme();
  uiStore.initDecorations();

  window.addEventListener("keydown", handleZoomShortcut);

  await uiStore.initTimezone();
  await accountsStore.fetchAccounts();
  await pgpPrompts.start();
});

onUnmounted(() => {
  window.removeEventListener("keydown", handleZoomShortcut);
  document.documentElement.style.removeProperty("--app-zoom");
  pgpPrompts.stop();
});
</script>

<template>
  <div v-if="route.matched.length" :data-layout="layout" class="chrome-root">
    <router-view v-if="layout === 'standalone'" />
    <DesktopShell v-else-if="layout === 'desktop'" />
    <MobileShell v-else />
  </div>
  <LinkPopup />
  <ToastContainer />
  <PassphraseDialog
    v-if="currentPrompt?.kind === 'passphrase'"
    :prompt="currentPrompt"
  />
  <PinDialog v-if="currentPrompt?.kind === 'pin'" :prompt="currentPrompt" />
</template>

<style scoped>
:global(html) {
  zoom: var(--app-zoom, 1);
}

.chrome-root {
  height: calc(100vh / var(--app-zoom, 1));
  width: calc(100vw / var(--app-zoom, 1));
  overflow: hidden;
}

.chrome-root[data-layout="standalone"] {
  overflow: auto;
  scrollbar-color: var(--color-text-muted) var(--color-bg-tertiary);
}
</style>
