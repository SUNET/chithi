<script setup lang="ts">
import { onMounted, onUnmounted, onUpdated, ref } from "vue";

const props = defineProps<{ position?: { x: number; y: number } }>();
const menu = ref<HTMLElement | null>(null);

function placeMenu() {
  const el = menu.value;
  if (!el) return;
  const { width, height } = el.getBoundingClientRect();
  let point = props.position;
  if (!point) {
    const row = el.parentElement!.getBoundingClientRect();
    const spaceRight = window.innerWidth - row.right;
    point = {
      x: spaceRight < width && row.left > spaceRight ? row.left - width : row.right,
      y: row.top,
    };
  }
  // Clamp in viewport coordinates, then convert to the zoomed page's CSS pixels.
  const left = Math.max(4, Math.min(point.x, window.innerWidth - width - 4));
  const top = Math.max(4, Math.min(point.y, window.innerHeight - height - 4));
  el.style.left = `calc(${left}px / var(--app-zoom, 1))`;
  el.style.top = `calc(${top}px / var(--app-zoom, 1))`;
}

const observer = new ResizeObserver(placeMenu);
onMounted(() => {
  placeMenu();
  observer.observe(document.documentElement);
  observer.observe(menu.value!);
});
onUpdated(placeMenu);
onUnmounted(() => observer.disconnect());
</script>

<template>
  <div ref="menu" class="context-menu" @contextmenu.prevent>
    <slot />
  </div>
</template>

<style scoped>
.context-menu {
  position: fixed;
  z-index: 9999;
  width: max-content;
  max-width: calc((100vw - 8px) / var(--app-zoom, 1));
  max-height: calc((100vh - 8px) / var(--app-zoom, 1));
  overflow: auto;
  overflow-wrap: anywhere;
}
</style>
