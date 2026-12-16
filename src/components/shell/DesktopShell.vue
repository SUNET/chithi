<script setup lang="ts">
import Sidebar from "@/components/common/Sidebar.vue";
import MenuBar from "@/components/common/MenuBar.vue";
import StatusBar from "@/components/common/StatusBar.vue";
import OperationsPanel from "@/components/common/OperationsPanel.vue";
</script>

<template>
  <div class="app-shell">
    <Sidebar class="app-sidebar" />
    <div class="app-workspace">
      <div class="app-main">
        <MenuBar />
        <main class="app-content">
          <router-view v-slot="{ Component }">
            <!-- Only CalendarView is kept alive — its WeekView subtree is
                 the heavy one (see #72) and cold-mount is ~400ms. Other
                 views (ContactsView, FiltersView, SettingsView, MailView)
                 rely on onMounted/onUnmounted for listener and interval
                 cleanup, so caching them would leak background work. -->
            <KeepAlive include="CalendarView">
              <component :is="Component" />
            </KeepAlive>
          </router-view>
        </main>
        <OperationsPanel />
      </div>
    </div>
    <StatusBar />
  </div>
</template>

<style scoped>
.app-shell {
  --status-bar-height: 32px;
  display: grid;
  grid-template-columns: var(--sidebar-width) minmax(0, 1fr);
  grid-template-rows: minmax(0, 1fr) var(--status-bar-height);
  height: 100%;
  overflow: hidden;
}

.app-sidebar {
  grid-row: 1 / -1;
  overflow: auto;
}

.app-workspace {
  overflow: auto;
  scrollbar-color: var(--color-text-muted) var(--color-bg-tertiary);
}

.app-main {
  /* Keep the pre-zoom workspace size so narrow windows can scroll to every pane. */
  min-width: calc(100vw - var(--sidebar-width));
  min-height: calc(100vh - var(--status-bar-height));
  height: 100%;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.app-content {
  flex: 1;
  overflow: hidden;
}
</style>
