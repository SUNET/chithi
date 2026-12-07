<script setup lang="ts">
import { onMounted, onUnmounted, watchEffect } from "vue";
import { storeToRefs } from "pinia";
import DesktopShell from "@/components/shell/DesktopShell.vue";
import MobileShell from "@/components/shell/MobileShell.vue";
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

const { isMobile } = storeToRefs(platformStore);
const { currentPrompt } = storeToRefs(pgpPrompts);

watchEffect(() => {
  const zoom = isMobile.value ? 1 : uiStore.zoomPercent / 100;
  document.documentElement.style.setProperty("--app-zoom", String(zoom));
});

function handleZoomShortcut(event: KeyboardEvent) {
  if (isMobile.value || !(event.ctrlKey || event.metaKey)) return;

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
  <div :data-layout="isMobile ? 'mobile' : 'desktop'" class="chrome-root">
    <DesktopShell v-if="!isMobile" />
    <MobileShell v-else />
  </div>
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
</style>
