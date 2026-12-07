<script setup lang="ts">
import { computed, nextTick, ref, useId, watch } from "vue";
import { useRoute } from "vue-router";
import { useAccountsStore } from "@/stores/accounts";
import { useCalendarStore } from "@/stores/calendar";

defineProps<{ mobile?: boolean }>();

const route = useRoute();
const calendarStore = useCalendarStore();
const accountsStore = useAccountsStore();
const panelId = useId();
const trigger = ref<HTMLButtonElement | null>(null);
const closeButton = ref<HTMLButtonElement | null>(null);
const showDetails = ref(false);

const issues = computed(() => [
  ...accountsStore.accounts.flatMap((account) => {
    if (!account.enabled) return [];
    const errors = [
      calendarStore.syncSignInRequired.get(account.id)?.error,
      calendarStore.syncErrors[account.id],
    ];
    return errors.filter(Boolean).map((error) => `${account.display_name}: ${error}`);
  }),
  ...calendarStore.displayErrors,
]);
const expiredAccounts = computed(() => accountsStore.accounts.filter((account) =>
  account.enabled && calendarStore.syncSignInRequired.has(account.id),
));
const hasSignInNotice = computed(() => expiredAccounts.value.some((account) =>
  !calendarStore.syncSignInRequired.get(account.id)?.dismissed,
));
const showIndicator = computed(() =>
  route.name === "calendar" && (issues.value.length > 0 || expiredAccounts.value.length > 0),
);
const showPanel = computed(() => showIndicator.value && (showDetails.value || hasSignInNotice.value));

watch(showIndicator, (visible) => {
  if (!visible) showDetails.value = false;
});

function dismiss() {
  for (const account of expiredAccounts.value) {
    const notice = calendarStore.syncSignInRequired.get(account.id);
    if (notice) notice.dismissed = true;
  }
  showDetails.value = false;
}

function closePanel() {
  dismiss();
  trigger.value?.focus();
}

async function toggleDetails() {
  if (showDetails.value) {
    closePanel();
  } else {
    showDetails.value = true;
    await nextTick();
    closeButton.value?.focus();
  }
}
</script>

<template>
  <button
    v-if="showIndicator"
    ref="trigger"
    type="button"
    class="issues-trigger"
    :class="{ mobile, expired: expiredAccounts.length }"
    :aria-expanded="showPanel"
    :aria-controls="showPanel ? panelId : undefined"
    :aria-label="expiredAccounts.length ? 'Calendar issues: sign-in expired' : 'Calendar issues'"
    @click="toggleDetails"
  >
    <span v-if="mobile" class="issue-badge" aria-hidden="true">!</span>
    <template v-else>{{ expiredAccounts.length ? "Calendar sign-in expired" : "Calendar issues" }}</template>
  </button>

  <Teleport to="body">
    <section
      v-if="showPanel"
      :id="panelId"
      class="issues-panel"
      :class="{ mobile, expired: expiredAccounts.length }"
      :aria-labelledby="`${panelId}-title`"
      @keydown.escape.stop="closePanel"
    >
      <header :role="hasSignInNotice ? 'alert' : undefined">
        <h2 :id="`${panelId}-title`">{{ expiredAccounts.length ? "Calendar sign-in expired" : "Calendar issues" }}</h2>
        <p v-if="expiredAccounts.length">
          Sign in again to resume syncing {{ expiredAccounts.map((account) => account.display_name).join(", ") }}.
        </p>
        <p v-else>Some calendar events may be missing or out of date.</p>
      </header>
      <ul v-if="showDetails && issues.length" class="issue-list" tabindex="0" aria-label="Issue details">
        <li v-for="(issue, index) in issues" :key="index">{{ issue }}</li>
      </ul>
      <footer>
        <button ref="closeButton" type="button" class="panel-action" @click="closePanel">
          {{ expiredAccounts.length && !showDetails ? "Dismiss" : "Close" }}
        </button>
        <RouterLink v-if="expiredAccounts.length" :to="{ name: 'settings' }" class="panel-action settings-link" @click="dismiss">
          Open Settings
        </RouterLink>
      </footer>
    </section>
  </Teleport>
</template>

<style scoped>
.issues-trigger {
  color: var(--color-warning-text);
  border-radius: var(--radius);
  padding: 3px 6px;
  white-space: nowrap;
  font-weight: 600;
}

.issues-trigger:hover,
.issues-trigger[aria-expanded="true"] {
  background: var(--color-bg-hover);
}

.issues-trigger.mobile {
  position: absolute;
  inset: 0 0 auto auto;
  min-width: 24px;
  min-height: 28px;
  padding: 0;
  z-index: 2;
}

.issue-badge {
  display: inline-grid;
  place-items: center;
  width: 15px;
  height: 15px;
  border-radius: 50%;
  background: var(--color-bg);
  border: 1px solid currentColor;
  font-size: 11px;
}

.issues-trigger.expired {
  color: var(--color-danger-text);
}

.issues-panel {
  position: fixed;
  z-index: 900;
  right: 12px;
  bottom: 40px;
  width: min(390px, calc(100vw - 24px));
  max-height: 60vh;
  overflow: auto;
  padding: 14px;
  border: 1px solid var(--color-border);
  border-top: 3px solid var(--color-warning);
  border-radius: var(--radius);
  background: var(--color-bg);
  box-shadow: var(--shadow-mdl);
  color: var(--color-text);
  font-size: 13px;
  overflow-wrap: anywhere;
}

.issues-panel.expired {
  border-top-color: var(--color-danger);
}

.issues-panel.mobile {
  bottom: calc(var(--mobile-tab-bar-h) + 8px);
}

:global([data-platform="android"]) .issues-panel.mobile {
  bottom: calc(var(--mobile-tab-bar-h-android) + 8px);
}

h2 {
  font-size: 14px;
  margin: 0 0 4px;
}

p {
  margin: 0;
  color: var(--color-text-secondary);
}

.issue-list {
  margin: 12px 0 0;
  padding-inline-start: 20px;
}

li + li {
  margin-top: 6px;
}

footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 12px;
}

.panel-action {
  padding: 6px 10px;
  border: 1px solid var(--color-border);
  border-radius: var(--radius);
}

.panel-action:hover {
  background: var(--color-bg-hover);
}

.settings-link {
  color: var(--color-accent);
  font-weight: 600;
  text-decoration: none;
}
</style>
